//! The notice of a report received (`docs/design.md`, 「Notices」; `docs/api.md`, 「Calls the voc unit makes」): a
//! fact, its next step and its reason, queued with the receiver as a quiet instruction in the private room of each
//! account the work is for, the accounts holding the maker's relation on the account service, apart from the
//! sender's request. The receiver is found afresh for every notice, its token handed to the requests alone, and a
//! notice that cannot be queued leaves a line on standard error and nothing else.

use std::path::Path;
use std::sync::Arc;

use serde_json::{Value, json};

use crate::app::App;
use crate::declared;
use crate::peers::{Reach, address, http, under_key};
use crate::settings::Settings;
use crate::store::Sent;

/// The code the fact is said under.
pub const CODE: &str = "voc:report-received";
/// The unit the instruction is published by.
const PUBLISHER: &str = "voc";
/// The sort the receiver queues it under.
const SORT: &str = "notice";
/// The receiver's env file under the data root, and the variables naming its address and token there.
const ENV_FILE: &str = "env/receiver.env";
const ADDRESS_VARIABLE: &str = "RECEIVER_ADDRESS";
const TOKEN_VARIABLE: &str = "RECEIVER_TOKEN";
/// How many characters of the body's first line the fact carries.
const LINE_CHARS: usize = 200;
/// What the administrator does next, and why the notice is told.
const NEXT: &str = "Open the report and answer the sender or move its state.";
const REASON: &str = "Nothing else tells the platform's administrators a report arrived.";

/// The receiver as the unit reaches it: the `[receiver]` settings where they name its address and token, else
/// `RECEIVER_ADDRESS` and `RECEIVER_TOKEN` from the data root's `env/receiver.env`, and the unit's own key.
pub fn receiver(settings: &Settings) -> Result<Reach, String> {
  let file = settings.data_root()?.join(ENV_FILE);
  let named = |setting: &str, variable: &str| -> Result<String, String> {
    let set = setting.trim();
    if !set.is_empty() {
      return Ok(set.to_owned());
    }
    assigned(&file, variable)?.ok_or_else(|| {
      format!("the receiver's {variable} is set neither in the settings nor in {}", file.display())
    })
  };
  Ok(Reach {
    address: address(&named(&settings.receiver.address, ADDRESS_VARIABLE)?),
    token: named(&settings.receiver.token, TOKEN_VARIABLE)?,
    key: declared::own_key(settings).ok(),
  })
}

/// The value `variable` is assigned in the env file at `path`: the text after the first `=` of the line whose key
/// before it is the variable, as written; none where the file does not stand or the line does not or its value is
/// blank; an error naming the file where it stands and cannot be read.
fn assigned(path: &Path, variable: &str) -> Result<Option<String>, String> {
  let text = match std::fs::read_to_string(path) {
    Ok(text) => text,
    Err(why) if why.kind() == std::io::ErrorKind::NotFound => return Ok(None),
    Err(why) => return Err(format!("{} could not be read: {why}", path.display())),
  };
  Ok(
    text
      .lines()
      .filter_map(|line| line.split_once('='))
      .find(|(key, _)| key.trim() == variable)
      .map(|(_, value)| value.trim().to_owned())
      .filter(|value| !value.is_empty()),
  )
}

/// The body's first line that is not blank, cut to the most the fact carries.
fn first_line(body: &str) -> String {
  let line = body.lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or_default();
  if line.chars().count() <= LINE_CHARS {
    return line.to_owned();
  }
  let mut cut: String = line.chars().take(LINE_CHARS - 1).collect();
  cut.push('…');
  cut
}

/// Where the report opens: its screen under the console's public address, or the screen's path alone.
fn opened_at(settings: &Settings, report: &str) -> String {
  let console = settings.console.address.trim().trim_end_matches('/');
  format!("{console}/voc/{report}")
}

/// What a maker is told of `sent`.
pub fn fact(settings: &Settings, sent: &Sent) -> Value {
  json!({
    "code": CODE,
    "reportId": sent.id,
    "kind": sent.kind.word(),
    "title": sent.title,
    "line": first_line(&sent.body),
    "sender": sent.sender.name,
    "company": sent.company.as_ref().map(|company| &company.name),
    "open": opened_at(settings, &sent.id),
    "next": NEXT,
    "reason": REASON,
  })
}

/// The receiver's answer to one request under the unit's key, else behind its token, read as JSON; none for a 404,
/// why where it was not reached or refused.
async fn answered(reach: &Reach, request: reqwest::RequestBuilder) -> Result<Option<Value>, String> {
  let keyed = reach
    .key
    .as_deref()
    .and_then(|key| request.try_clone().map(|request| request.bearer_auth(key)));
  let response =
    under_key(&reach.address, keyed, request.bearer_auth(&reach.token))
      .await
      .map_err(|why| {
        format!("the receiver at {} could not be reached: {}", reach.address, why.without_url())
      })?;
  let status = response.status();
  let text = response
    .text()
    .await
    .map_err(|why| format!("the receiver's answer could not be read: {}", why.without_url()))?;
  if status == reqwest::StatusCode::NOT_FOUND {
    return Ok(None);
  }
  if !status.is_success() {
    return Err(format!("the receiver answered {}: {}", status.as_u16(), text.trim()));
  }
  Ok(Some(serde_json::from_str(&text).unwrap_or(Value::Null)))
}

/// An address under the receiver's, each segment encoded as one.
fn under(reach: &Reach, segments: &[&str]) -> Result<reqwest::Url, String> {
  let mut url = reqwest::Url::parse(&reach.address).map_err(|why| format!("{}: {why}", reach.address))?;
  url
    .path_segments_mut()
    .map_err(|()| format!("{} takes no path", reach.address))?
    .pop_if_empty()
    .extend(segments);
  Ok(url)
}

/// The private room of `account`; none where it keeps none.
async fn private_room(reach: &Reach, http: &reqwest::Client, account: &str) -> Result<Option<i64>, String> {
  let Some(found) =
    answered(reach, http.get(under(reach, &["accounts", account, "private-room"])?)).await?
  else {
    return Ok(None);
  };
  found
    .get("room")
    .and_then(Value::as_i64)
    .map(Some)
    .ok_or_else(|| format!("the receiver names no private room for {account}: {found}"))
}

/// `sent` told to each maker in their own private room, each room once; a maker who keeps none, or whose room
/// the receiver does not take it in, is told nowhere and the log says so.
async fn queued(app: &App, sent: &Sent, makers: Vec<String>) -> Result<(), String> {
  let reach = receiver(&app.settings)?;
  let http = http(&reach.address).map_err(|fault| fault.to_string())?;
  let kind = format!("{CODE}:{}", sent.id);
  let mut rooms: Vec<i64> = Vec::new();
  for maker in makers {
    let room = match private_room(&reach, &http, &maker).await {
      Ok(Some(room)) => room,
      Ok(None) => {
        eprintln!("bmo-voc: report {} was not told to {maker}, who keeps no private room", sent.id);
        continue;
      }
      Err(why) => {
        eprintln!("bmo-voc: report {} was not told to {maker}: {why}", sent.id);
        continue;
      }
    };
    if rooms.contains(&room) {
      continue;
    }
    rooms.push(room);
    let instruction = json!({
      "room": room,
      "said": { "fact": fact(&app.settings, sent) },
      "sort": SORT,
      "kind": kind,
      "summary": kind,
      "publisher": PUBLISHER,
    });
    let posted = match under(&reach, &["instructions"]) {
      Ok(url) => match answered(&reach, http.post(url).json(&instruction)).await {
        Ok(Some(_)) => Ok(()),
        Ok(None) => Err("the receiver answered 404".to_owned()),
        Err(why) => Err(why),
      },
      Err(why) => Err(why),
    };
    if let Err(why) = posted {
      eprintln!("bmo-voc: report {} was not told to {maker} in room {room}: {why}", sent.id);
    }
  }
  Ok(())
}

/// `sent` told to `makers`, read in the sender's request, in the background, so the request waits on nothing of it.
pub fn tell_received(app: Arc<App>, sent: Sent, makers: Vec<String>) {
  tokio::spawn(async move {
    if let Err(why) = queued(&app, &sent, makers).await {
      eprintln!("bmo-voc: report {} was not told to the makers: {why}", sent.id);
    }
  });
}
