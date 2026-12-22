//! The unit the voc unit calls (`docs/api.md`, 「Calls the voc unit makes」): the account service, read for a
//! writer's name and a sender's company and asked who holds which relation, found afresh for every call from the
//! settings or the data root's `env/web.toml`. A read carries the caller's `Owner-Key` as the console handed it, a
//! relation call none; each carries the service's token and, first, the voc unit's own key beside it (`under_key`),
//! and waits for its answer, and nothing read is kept but what a report keeps of it.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Mutex;

use bmo_chain::CALLER_KEY;
use serde_json::Value;

use crate::declared;
use crate::settings::Settings;
use crate::wire::Company;

/// A peer, the account service or the receiver, as a call reaches it.
#[derive(Clone, Debug)]
pub struct Reach {
  pub address: String,
  pub token: String,
  /// The voc unit's own key, read with the peer; none where no key stands.
  pub key: Option<String>,
  /// The client of the peer's address.
  pub(crate) client: reqwest::Client,
}

/// `keyed`, the request under the unit's key, sent first where there is one, and `plain`, the same request under
/// the token alone, where there is none or the peer at `address` refuses the key.
pub async fn under_key(
  address: &str,
  keyed: Option<reqwest::RequestBuilder>,
  plain: reqwest::RequestBuilder,
) -> reqwest::Result<reqwest::Response> {
  if let Some(keyed) = keyed {
    let response = keyed.send().await?;
    if !matches!(response.status(), reqwest::StatusCode::UNAUTHORIZED | reqwest::StatusCode::FORBIDDEN) {
      return Ok(response);
    }
    say_refused(address);
  }
  plain.send().await
}

/// Says once for each address that it refused the unit's key.
fn say_refused(address: &str) {
  static SAID: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

  if SAID.lock().is_ok_and(|mut said| said.insert(address.to_owned())) {
    eprintln!("bmo-voc: {address} refused the unit's key; asked under the token");
  }
}

/// Why a call came to nothing.
#[derive(Clone, Debug)]
pub enum CallFault {
  /// The account service answered a failure: its status and the body's sentence.
  Answered { status: u16, error: String },
  /// The account service could not be found or its answer not read.
  Broken(String),
}

impl std::fmt::Display for CallFault {
  fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    match self {
      Self::Answered { status, error } => write!(formatter, "the account service: {error} ({status})"),
      Self::Broken(why) => formatter.write_str(why),
    }
  }
}

/// An address under a listen or a setting, `127.0.0.1:13127` read as `http://127.0.0.1:13127`.
pub fn address(listen: &str) -> String {
  let listen = listen.trim().trim_end_matches('/');
  if listen.contains("://") {
    listen.to_owned()
  } else if let Some(port) = listen.strip_prefix("0.0.0.0:") {
    format!("http://127.0.0.1:{port}")
  } else {
    format!("http://{listen}")
  }
}

/// The table a TOML file holds; empty where the file does not stand, a failure naming the file where it stands and
/// cannot be read or parsed.
fn toml_file(path: &Path) -> Result<toml::Table, CallFault> {
  let text = match std::fs::read_to_string(path) {
    Ok(text) => text,
    Err(why) if why.kind() == std::io::ErrorKind::NotFound => return Ok(toml::Table::new()),
    Err(why) => return Err(CallFault::Broken(format!("{} could not be read: {why}", path.display()))),
  };
  text
    .parse()
    .map_err(|why| CallFault::Broken(format!("{} is not TOML: {why}", path.display())))
}

/// The account service: the settings' where they name its address, else `[server] listen` and `token` of the
/// data root's `env/web.toml`, the settings' token standing over the file's where it names one.
pub fn accounts(settings: &Settings) -> Result<Reach, CallFault> {
  let named = &settings.accounts;
  let given = |value: &str| (!value.is_empty()).then(|| value.to_owned());
  let path = settings.data_root().map_err(CallFault::Broken)?.join("env/web.toml");
  let file = if given(&named.address).is_some() && given(&named.token).is_some() {
    toml::Table::new()
  } else {
    toml_file(&path)?
  };
  let server = file.get("server").and_then(|server| server.as_table());
  let text = |key: &str| {
    server
      .and_then(|server| server.get(key))
      .and_then(|value| value.as_str())
      .map(str::to_owned)
  };
  let address = given(&named.address)
    .map(|named| self::address(&named))
    .or_else(|| text("listen").map(|listen| self::address(&listen)));
  let token = given(&named.token).or_else(|| text("token"));
  match (address, token) {
    (Some(address), Some(token)) => Reach::new(address, token, declared::own_key(settings).ok()),
    _ => Err(CallFault::Broken(format!(
      "the account service's address or token is set nowhere: set [accounts] address and token, or [server] listen and token in {}",
      path.display()
    ))),
  }
}

fn misshapen() -> CallFault {
  CallFault::Broken(
    "the account service answered a body that is not the shape its document states".to_owned(),
  )
}

/// One relation of the account service's store (`docs/design.md`, 「Who reads」): a subject, a relation and an
/// object.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Relation {
  pub subject: String,
  pub relation: &'static str,
  pub object: String,
}

impl Relation {
  fn body(&self) -> Value {
    serde_json::json!({ "subject": self.subject, "relation": self.relation, "object": self.object })
  }
}

/// An id as the account service writes it, a number or a string, as a string.
fn id_text(value: &Value) -> Option<String> {
  match value {
    Value::String(text) if !text.is_empty() => Some(text.clone()),
    Value::Number(number) => Some(number.to_string()),
    _ => None,
  }
}

impl Reach {
  /// The peer at `address`, with its client: its calls never through a proxy and never cut by a clock, on the road
  /// the base's transport gives that address: the peer's socket where one answers beside its port on this machine,
  /// the address itself everywhere else. Built where the peer is found afresh, so a peer standing again under a new
  /// socket is reached by it on the next call.
  pub(crate) fn new(address: String, token: String, key: Option<String>) -> Result<Self, CallFault> {
    let client = bmo_app_transport::apply(reqwest::Client::builder().no_proxy(), &address)
      .build()
      .map_err(|why| CallFault::Broken(format!("the client for {address} could not be built: {why}")))?;
    Ok(Self {
      address,
      token,
      key,
      client,
    })
  }

  /// The peer's address with path segments each encoded as one segment; where the address does not parse, the
  /// sentence says `unread` after it.
  pub(crate) fn url(&self, segments: &[&str], unread: &str) -> Result<reqwest::Url, String> {
    let mut url =
      reqwest::Url::parse(&self.address).map_err(|why| format!("{}{unread}: {why}", self.address))?;
    url
      .path_segments_mut()
      .map_err(|()| format!("{} takes no path", self.address))?
      .pop_if_empty()
      .extend(segments);
    Ok(url)
  }

  /// One call of `segments` with `body` where one is given, carrying the account service's token, the unit's key and
  /// the `Owner-Key` of the person it is made for where it names one: the body of a success, null for a success with
  /// none, none for a 404, else the fault it came to.
  async fn call(
    &self,
    method: reqwest::Method,
    owner: Option<&str>,
    segments: &[&str],
    body: Option<&Value>,
  ) -> Result<Option<Value>, CallFault> {
    let url = self.url(segments, " is no address").map_err(CallFault::Broken)?;
    let mut request = self.client.request(method, url);
    if let Some(user) = owner {
      request = request.header("Owner-Key", user);
    }
    if let Some(body) = body {
      request = request.json(body);
    }
    let keyed = self.key.as_deref().and_then(|key| {
      request
        .try_clone()
        .map(|request| request.bearer_auth(&self.token).header(CALLER_KEY, key))
    });
    let response = under_key(&self.address, keyed, request.bearer_auth(&self.token))
      .await
      .map_err(|why| CallFault::Broken(format!("the account service could not be reached: {why}")))?;
    let status = response.status();
    if status.is_success() {
      let text = response
        .text()
        .await
        .map_err(|why| CallFault::Broken(format!("the account service's answer does not read: {why}")))?;
      if text.trim().is_empty() {
        return Ok(Some(Value::Null));
      }
      return serde_json::from_str(&text)
        .map(Some)
        .map_err(|why| CallFault::Broken(format!("the account service's answer does not read: {why}")));
    }
    if status == reqwest::StatusCode::NOT_FOUND {
      return Ok(None);
    }
    let body: Value = response.json().await.unwrap_or(Value::Null);
    Err(CallFault::Answered {
      status: status.as_u16(),
      error: body["error"]
        .as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| format!("it answered {status}")),
    })
  }

  /// A relation route's answer, asked for no person; a 404 is a fault, since every relation route answers.
  async fn relation_call(
    &self,
    method: reqwest::Method,
    segments: &[&str],
    body: &Value,
  ) -> Result<Value, CallFault> {
    self.call(method, None, segments, Some(body)).await?.ok_or_else(|| CallFault::Answered {
      status: 404,
      error: format!("no relation route /{} answers", segments.join("/")),
    })
  }

  /// A read of `segments` made for `user`, carrying their `Owner-Key`.
  async fn read(&self, user: &str, segments: &[&str]) -> Result<Option<Value>, CallFault> {
    self.call(reqwest::Method::GET, Some(user), segments, None).await
  }

  /// Whether each of `relations` holds, in the order asked.
  pub async fn hold(&self, relations: &[Relation]) -> Result<Vec<bool>, CallFault> {
    if relations.is_empty() {
      return Ok(Vec::new());
    }
    let checks: Vec<Value> = relations.iter().map(Relation::body).collect();
    let answer = self
      .relation_call(
        reqwest::Method::POST,
        &["relations", "checks"],
        &serde_json::json!({ "checks": checks }),
      )
      .await?;
    let allowed: Vec<bool> = answer["allowed"]
      .as_array()
      .ok_or_else(misshapen)?
      .iter()
      .map(|allowed| allowed.as_bool().ok_or_else(misshapen))
      .collect::<Result<_, _>>()?;
    if allowed.len() != relations.len() {
      return Err(misshapen());
    }
    Ok(allowed)
  }

  /// Whether one relation holds.
  pub async fn holds(&self, relation: &Relation) -> Result<bool, CallFault> {
    let answer = self
      .relation_call(reqwest::Method::POST, &["relations", "check"], &relation.body())
      .await?;
    answer["allowed"].as_bool().ok_or_else(misshapen)
  }

  /// Whether the unit behind `key` holds `relation` on `object`, or, for a person `user:<id>`, whether it acts for
  /// them and they hold it.
  pub async fn caller_holds(
    &self,
    key: &str,
    relation: &str,
    object: &str,
    acting_for: Option<&str>,
  ) -> Result<bool, CallFault> {
    let mut body = serde_json::json!({ "key": key, "relation": relation, "object": object });
    if let Some(person) = acting_for {
      body["for"] = serde_json::json!(person);
    }
    let answer = self.relation_call(reqwest::Method::POST, &["callers", "check"], &body).await?;
    answer["holds"].as_bool().ok_or_else(misshapen)
  }

  /// The users holding `relation` on `object`, each by the account service's user id; units are passed over.
  pub async fn holders(&self, relation: &str, object: &str) -> Result<Vec<String>, CallFault> {
    let answer = self
      .relation_call(
        reqwest::Method::POST,
        &["relations", "subjects"],
        &serde_json::json!({ "relation": relation, "object": object }),
      )
      .await?;
    Ok(
      answer["subjects"]
        .as_array()
        .ok_or_else(misshapen)?
        .iter()
        .filter_map(Value::as_str)
        .filter_map(|subject| subject.strip_prefix("user:"))
        .map(str::to_owned)
        .collect(),
    )
  }

  /// One relation written, a relation that stands already changing nothing.
  pub async fn write(&self, relation: &Relation) -> Result<(), CallFault> {
    self
      .relation_call(reqwest::Method::PUT, &["relations"], &relation.body())
      .await
      .map(drop)
  }

  /// One relation removed, a relation that does not stand changing nothing.
  pub async fn remove(&self, relation: &Relation) -> Result<(), CallFault> {
    self
      .relation_call(reqwest::Method::DELETE, &["relations"], &relation.body())
      .await
      .map(drop)
  }

  /// What the account service calls `user`: their full name, else their login where no full name stands. A user it
  /// does not hold is a fault like any other failure, since a writer always stands.
  pub async fn name(&self, user: &str) -> Result<String, CallFault> {
    let answer = self.read(user, &["users", user]).await?.ok_or(CallFault::Answered {
      status: 404,
      error: format!("no user {user} stands"),
    })?;
    [&answer["fullName"], &answer["name"]]
      .into_iter()
      .filter_map(Value::as_str)
      .map(str::trim)
      .find(|name| !name.is_empty())
      .map(str::to_owned)
      .ok_or_else(misshapen)
  }

  /// The company the account service places `user` in; none where it answers 404 or places them in none.
  pub async fn company(&self, user: &str) -> Result<Option<Company>, CallFault> {
    let Some(answer) = self.read(user, &["users", user, "unit"]).await? else {
      return Ok(None);
    };
    let company = &answer["company"];
    if company.is_null() {
      return Ok(None);
    }
    let id = id_text(&company["id"]).ok_or_else(misshapen)?;
    let name = company["name"].as_str().ok_or_else(misshapen)?.to_owned();
    Ok(Some(Company { id, name }))
  }
}
