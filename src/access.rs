//! Who calls and what they reach (`docs/api.md`, 「Who calls」; `docs/design.md`, 「Who reads」): the console for a
//! signed-in person, and the service token alone, a reader of everything that writes nothing. What a person
//! reaches is the account service's relations alone: the maker is whoever holds `admin` on `platform:root`, and a
//! report is read by the maker and by the user who owns it; no header the caller sets decides either.

use axum::http::{HeaderMap, header};

use std::sync::Arc;
use std::time::Duration;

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

/// Whether the credential is the service's (true), the console's (false), or neither (401).
pub fn credential(app: &App, headers: &HeaderMap) -> Answer<bool> {
  let given = bearer(headers).ok_or_else(ApiError::unauthorized)?;
  let server = &app.settings.server.token;
  let console = &app.settings.console.token;
  if !server.is_empty() && given == server {
    Ok(true)
  } else if !console.is_empty() && given == console {
    Ok(false)
  } else {
    Err(ApiError::unauthorized())
  }
}

/// Who reads the event stream: as `caller`, but the console's credential carrying no `Owner-Key` header at all is
/// the console service's own read, which reads every event to ring each by the field it names and writes nothing,
/// and is let only where the account service holds the platform a viewer of the stream, the relation this service
/// writes as it starts, and refused 403 where it does not, does not answer or is not named; a person's read still
/// carries their key and is judged on the relations alone, never on a role header: the maker where they hold `admin` on the platform, a sender where they hold `owner` on a report
/// they sent, and a person who holds neither is refused.
pub async fn event_reader(app: &App, headers: &HeaderMap) -> Answer<Caller> {
  if !credential(app, headers)? && !headers.contains_key("owner-key") {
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
  if credential(app, headers)? {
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
