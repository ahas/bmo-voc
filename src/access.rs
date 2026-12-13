//! Who calls and what they reach (`docs/api.md`, 「Who calls」; `docs/design.md`, 「Who reads」): the console for a
//! signed-in person, the service token alone, a reader of everything that writes nothing, and a unit's own key,
//! judged before its route on the relations the account service holds for the unit (`admit`). What a person
//! reaches is the account service's relations alone: the maker is whoever holds `admin` on `platform:root`, and a
//! report is read by the maker and by the user who owns it; no header the caller sets decides either.

use std::sync::Arc;
use std::time::Duration;

use axum::extract::{Request, State};
use axum::http::request::Parts;
use axum::http::{HeaderMap, Method, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

use crate::app::App;
use crate::error::ApiError;
use crate::peers::{self, CallFault, Relation};
use crate::store;
use crate::wire::Side;

type Answer<T> = Result<T, ApiError>;

/// The longest `Owner-Key` that names a user id.
const LONGEST_KEY: usize = 200;
/// The object the platform administrators hold `admin` on.
pub const PLATFORM: &str = "platform:root";
/// The relation that makes the maker on [`PLATFORM`].
pub const MAKER: &str = "admin";
/// The relation a report's sender holds on it.
pub const OWNER: &str = "owner";
/// The platform's own subject, which the console's read of the events stands as.
pub const ROOT: &str = "system:root";
/// The relation the platform's read of the events needs on [`STREAM`].
pub const VIEWER: &str = "viewer";
/// The event stream as a relation's object.
pub const STREAM: &str = "voc/stream:events";
/// The relation a unit's key needs for a call that changes something.
const EDITOR: &str = "editor";
/// Every route of the screens, for a person.
pub const SCREENS: &str = "voc/screen:*";
/// Every report, read for no person; no unit's design holds it.
pub const REPORTS: &str = "voc/report:*";
/// The health route.
pub const HEALTH: &str = "voc/health:root";
/// The console's own standing: the key holding it is the console's, whose routes the face guards.
pub const CONSOLE: &str = "voc/console:root";
/// How long the stream's owner waits to be written again after the account service did not take it.
const REWRITE: Duration = Duration::from_secs(5);

/// The account service's failure as the request that needed it is answered.
pub fn upstream(fault: CallFault) -> ApiError {
  ApiError::upstream_failed(fault.to_string())
}

/// A user as a relation's subject.
pub fn user_subject(user: &str) -> String {
  format!("user:{user}")
}

/// A report as a relation's object.
pub fn report_object(report: &str) -> String {
  format!("voc/report:{report}")
}

/// The relation that makes `user` the owner of `report`.
pub fn ownership(user: &str, report: &str) -> Relation {
  Relation {
    subject: user_subject(user),
    relation: OWNER,
    object: report_object(report),
  }
}

/// The owner relation written for every report kept before its sender's relation was, so it is reached as one
/// sent now, each marked once written and never written again; a relation that stands already changes nothing.
/// Run as the service starts, in the background, each relation it cannot write said on the log and tried at the
/// next start.
pub async fn own_every_report(app: Arc<App>) {
  let reports = match app.store.read(store::unowned) {
    Ok(reports) => reports,
    Err(why) => {
      eprintln!("bmo-voc: the reports' owners were not written: {}", why.error);
      return;
    }
  };
  if reports.is_empty() {
    return;
  }
  let reach = match peers::accounts(&app.settings) {
    Ok(reach) => reach,
    Err(fault) => {
      eprintln!("bmo-voc: the reports' owners were not written: {fault}");
      return;
    }
  };
  let http = match peers::http(&reach.address) {
    Ok(http) => http,
    Err(fault) => {
      eprintln!("bmo-voc: the reports' owners were not written: {fault}");
      return;
    }
  };
  for (report, sender) in reports {
    if let Err(fault) = peers::write(&http, &reach, &ownership(&sender, &report)).await {
      eprintln!("bmo-voc: the owner of report {report} was not written: {fault}");
      continue;
    }
    if let Err(why) = app.store.transact(|transaction| store::owner_written(transaction, &report)) {
      eprintln!("bmo-voc: the owner of report {report} was written and not marked: {}", why.error);
    }
  }
}

/// The relation that makes the platform the owner of the event stream, which holds its viewer.
pub fn stream_ownership() -> Relation {
  Relation {
    subject: ROOT.to_owned(),
    relation: OWNER,
    object: STREAM.to_owned(),
  }
}

/// The relation the console's own read of the events needs: the platform a viewer of the stream.
fn stream_reading() -> Relation {
  Relation {
    subject: ROOT.to_owned(),
    relation: VIEWER,
    object: STREAM.to_owned(),
  }
}

/// The stream's owner relation written as the service starts, in the background, tried again until the account
/// service takes it; one that stands already changes nothing. Only a missing setting of the account service, or a
/// client for its address that cannot be built, ends it
/// unwritten, said on the log.
pub async fn own_the_stream(app: Arc<App>) {
  let reach = match peers::accounts(&app.settings) {
    Ok(reach) => reach,
    Err(fault) => {
      eprintln!("bmo-voc: the event stream's owner was not written: {fault}");
      return;
    }
  };
  let http = match peers::http(&reach.address) {
    Ok(http) => http,
    Err(fault) => {
      eprintln!("bmo-voc: the event stream's owner was not written: {fault}");
      return;
    }
  };
  while let Err(fault) = peers::write(&http, &reach, &stream_ownership()).await {
    eprintln!("bmo-voc: the event stream's owner was not written, to be tried again: {fault}");
    tokio::time::sleep(REWRITE).await;
  }
}

/// One caller.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Caller {
  /// The person it acts for, the account service's user id; none for a reader of everything.
  pub user: Option<String>,
  pub side: Side,
}

impl Caller {
  /// The person a write is made as; a reader of everything is refused, since it writes nothing.
  pub fn writer(&self) -> Answer<&str> {
    self
      .user
      .as_deref()
      .ok_or_else(|| ApiError::forbidden("A reader of everything writes nothing."))
  }

  /// Whether the caller reads every report: the maker and a reader of everything.
  pub fn reads_all(&self) -> bool {
    self.side != Side::Sender
  }
}

/// Of `reports`, whether the caller reads each, in order: every one for a reader of every report, else each
/// where the caller owns it. An unanswered check refuses the request.
pub async fn reads(app: &App, caller: &Caller, reports: &[String]) -> Answer<Vec<bool>> {
  let Some(user) = caller.user.as_deref().filter(|_| !caller.reads_all()) else {
    return Ok(vec![true; reports.len()]);
  };
  let reach = peers::accounts(&app.settings).map_err(upstream)?;
  let http = peers::http(&reach.address).map_err(upstream)?;
  let asked: Vec<Relation> = reports.iter().map(|report| ownership(user, report)).collect();
  peers::hold(&http, &reach, &asked).await.map_err(upstream)
}

/// The makers: the users holding the maker's relation on the platform. An unanswered read refuses the request.
pub async fn makers(app: &App) -> Answer<Vec<String>> {
  let reach = peers::accounts(&app.settings).map_err(upstream)?;
  let http = peers::http(&reach.address).map_err(upstream)?;
  peers::holders(&http, &reach, MAKER, PLATFORM).await.map_err(upstream)
}

/// Whether the caller reads one report.
pub async fn reads_one(app: &App, caller: &Caller, report: &str) -> Answer<bool> {
  Ok(reads(app, caller, &[report.to_owned()]).await?.first().copied().unwrap_or(false))
}

fn bearer(headers: &HeaderMap) -> Option<&str> {
  headers
    .get(header::AUTHORIZATION)?
    .to_str()
    .ok()?
    .strip_prefix("Bearer ")
    .map(str::trim)
}

/// A header's text, none where it is absent or blank.
pub fn header_text<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
  headers.get(name)?.to_str().ok().map(str::trim).filter(|value| !value.is_empty())
}

/// The credential a call came in under.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Credential {
  /// The service token.
  Service,
  /// The console's credential.
  Console,
  /// Neither token: a unit's own key, which the account service answers for.
  Key(String),
}

/// The call's credential; 401 where it carries none.
pub fn credential(app: &App, headers: &HeaderMap) -> Answer<Credential> {
  let given = bearer(headers).filter(|given| !given.is_empty()).ok_or_else(ApiError::unauthorized)?;
  let server = &app.settings.server.token;
  let console = &app.settings.console.token;
  Ok(if !server.is_empty() && given == server {
    Credential::Service
  } else if !console.is_empty() && given == console {
    Credential::Console
  } else {
    Credential::Key(given.to_owned())
  })
}

/// Lets a call under a unit's key on to its route where the unit holds what the route asks; a call under a token,
/// and one with no bearer at all, is the route's own to judge.
pub async fn admit(State(app): State<Arc<App>>, request: Request, next: Next) -> Response {
  let (parts, body) = request.into_parts();
  if let Ok(Credential::Key(key)) = credential(&app, &parts.headers)
    && let Err(refused) = judged(&app, &key, &parts).await
  {
    return refused.into_response();
  }

  next.run(Request::from_parts(parts, body)).await
}

/// A key naming a person is judged on the screens; one naming none reads the event stream or every report, each
/// only where its unit holds that object itself.
async fn judged(app: &App, key: &str, request: &Parts) -> Answer<()> {
  let path = request.uri.path();
  let changing = if matches!(request.method, Method::GET | Method::HEAD) { VIEWER } else { EDITOR };
  let named = header_text(&request.headers, "owner-key");
  let (relation, object, person) = match named {
    _ if path == "/health" => (VIEWER, HEALTH, None),
    Some(person) if person.len() <= LONGEST_KEY && person.parse::<i64>().is_ok_and(|id| id > 0) => {
      (changing, SCREENS, Some(person))
    }
    Some(_) => return Err(not_held("a route of a person whose Owner-Key is no account's id")),
    None if path == "/events" => (VIEWER, STREAM, None),
    None => (changing, REPORTS, None),
  };

  if key_holds(app, key, relation, object, person).await? {
    Ok(())
  } else {
    Err(not_held(&format!("{relation} on {object}")))
  }
}

fn not_held(what: &str) -> ApiError {
  ApiError::forbidden(format!("The call's key does not hold {what}."))
}

/// Whether the unit behind `key` holds `relation` on `object`; where a person is named, the unit holds it of its
/// own, acts for them, and they hold it. A service that does not answer is the request's fault, and never a yes.
pub async fn key_holds(
  app: &App,
  key: &str,
  relation: &str,
  object: &str,
  person: Option<&str>,
) -> Answer<bool> {
  let reach = peers::accounts(&app.settings).map_err(upstream)?;
  let http = peers::http(&reach.address).map_err(upstream)?;
  let asked = |person| peers::caller_holds(&http, &reach, key, relation, object, person);
  let held = match person.map(user_subject) {
    None => asked(None).await,
    // The person's own check never reads the unit's line, so the unit's is asked beside it.
    Some(person) => {
      let (own, theirs) = tokio::join!(asked(None), asked(Some(&person)));

      own.and_then(|own| Ok(theirs? && own))
    }
  };

  held.map_err(upstream)
}

/// Who reads the event stream: as `caller`, but the console's credential carrying no `Owner-Key` header at all is
/// the console service's own read, which reads every event to ring each by the field it names and writes nothing,
/// and is let only where the account service holds the platform a viewer of the stream, the relation this service
/// writes as it starts, and refused 403 where it does not, does not answer or is not named; a person's read still
/// carries their key and is judged on the relations alone, never on a role header: the maker where they hold `admin` on the platform, a sender where they hold `owner` on a report
/// they sent, and a person who holds neither is refused.
pub async fn event_reader(app: &App, headers: &HeaderMap) -> Answer<Caller> {
  if credential(app, headers)? == Credential::Console && !headers.contains_key("owner-key") {
    let refused = || ApiError::forbidden("The platform holds no read of this service's events.");
    let reach = peers::accounts(&app.settings).map_err(|_| refused())?;
    let http = peers::http(&reach.address).map_err(|_| refused())?;
    if !peers::holds(&http, &reach, &stream_reading()).await.unwrap_or(false) {
      return Err(refused());
    }
    return Ok(Caller {
      user: None,
      side: Side::Reader,
    });
  }
  let caller = caller(app, headers).await?;
  if let Some(user) = caller.user.as_deref().filter(|_| !caller.reads_all()) {
    let sent = app.store.read(|connection| store::sent_by(connection, user))?;
    if !reads(app, &caller, &sent).await?.contains(&true) {
      return Err(ApiError::forbidden(
        "The caller holds no relation that reads any event of this service.",
      ));
    }
  }
  Ok(caller)
}

/// Who calls: the side of a person read off the account service's relations, the request refused where it does
/// not answer.
pub async fn caller(app: &App, headers: &HeaderMap) -> Answer<Caller> {
  // A unit's key naming no person was let by `admit` only where its unit reads what it asks of itself.
  let everything = match credential(app, headers)? {
    Credential::Service => true,
    Credential::Console => false,
    Credential::Key(_) => header_text(headers, "owner-key").is_none(),
  };
  if everything {
    return Ok(Caller {
      user: None,
      side: Side::Reader,
    });
  }
  let key = header_text(headers, "owner-key")
    .ok_or_else(|| ApiError::forbidden("The call carries no Owner-Key."))?;
  if key.chars().count() > LONGEST_KEY {
    return Err(ApiError::forbidden(format!(
      "The Owner-Key is longer than {LONGEST_KEY} characters, so it names no user."
    )));
  }
  let reach = peers::accounts(&app.settings).map_err(upstream)?;
  let http = peers::http(&reach.address).map_err(upstream)?;
  let platform = Relation {
    subject: user_subject(key),
    relation: MAKER,
    object: PLATFORM.to_owned(),
  };
  let maker = peers::holds(&http, &reach, &platform).await.map_err(upstream)?;
  Ok(Caller {
    user: Some(key.to_owned()),
    side: if maker { Side::Maker } else { Side::Sender },
  })
}
