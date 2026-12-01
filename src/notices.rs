//! The owner's notice of a report received (`docs/design.md`, 「Notices」; `docs/api.md`, 「Calls the voc unit
//! makes」): a fact, its next step and its reason, queued with the receiver as a quiet instruction in the owner's
//! private room, apart from the sender's request. The receiver is found afresh for every notice, its token handed
//! to the requests alone, and a notice that cannot be queued leaves a line on standard error and nothing else.

use std::path::Path;
use std::sync::Arc;

use serde_json::{Value, json};

use crate::app::App;
use crate::peers::{Reach, address, http};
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
/// `RECEIVER_ADDRESS` and `RECEIVER_TOKEN` from the data root's `env/receiver.env`.
pub fn receiver(settings: &Settings) -> Result<Reach, String> {
  let file = settings.data_root().join(ENV_FILE);
  let named = |setting: &str, variable: &str| {
    Some(setting.trim())
      .filter(|value| !value.is_empty())
      .map(str::to_owned)
      .or_else(|| assigned(&file, variable))
      .ok_or_else(|| {
        format!("the receiver's {variable} is set neither in the settings nor in {}", file.display())
      })
  };
  Ok(Reach {
    address: address(&named(&settings.receiver.address, ADDRESS_VARIABLE)?),
    token: named(&settings.receiver.token, TOKEN_VARIABLE)?,
  })
}

/// The value `variable` is assigned in the env file at `path`: the text after the first `=` of the line whose key
/// before it is the variable, as written; none where the file or the line does not stand or the value is blank.
fn assigned(path: &Path, variable: &str) -> Option<String> {
  let text = std::fs::read_to_string(path).ok()?;
  text
    .lines()
    .filter_map(|line| line.split_once('='))
    .find(|(key, _)| key.trim() == variable)
    .map(|(_, value)| value.trim().to_owned())
    .filter(|value| !value.is_empty())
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

/// What the owner is told of `sent`.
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

/// The receiver's answer to one request behind its token, read as JSON; why where it was not reached or refused.
async fn answered(reach: &Reach, request: reqwest::RequestBuilder) -> Result<Value, String> {
  let response = request.bearer_auth(&reach.token).send().await.map_err(|why| {
    format!("the receiver at {} could not be reached: {}", reach.address, why.without_url())
  })?;
  let status = response.status();
  let text = response
    .text()
    .await
    .map_err(|why| format!("the receiver's answer could not be read: {}", why.without_url()))?;
  if !status.is_success() {
    return Err(format!("the receiver answered {}: {}", status.as_u16(), text.trim()));
  }
  Ok(serde_json::from_str(&text).unwrap_or(Value::Null))
}

/// `sent` told to the owner: the owner's private room read, then the instruction queued in it.
async fn queued(app: &App, sent: &Sent) -> Result<(), String> {
  let reach = receiver(&app.settings)?;
  let http = http(&reach.address);
  let at = |route: &str| format!("{}{route}", reach.address.trim_end_matches('/'));
  let owner = answered(&reach, http.get(at("/owner"))).await?;
  let room = owner
    .get("room")
    .and_then(Value::as_i64)
    .ok_or_else(|| format!("the receiver names no private room for the owner: {owner}"))?;
  let kind = format!("{CODE}:{}", sent.id);
  let instruction = json!({
    "room": room,
    "said": { "fact": fact(&app.settings, sent) },
    "sort": SORT,
    "kind": kind,
    "summary": kind,
    "publisher": PUBLISHER,
  });
  answered(&reach, http.post(at("/instructions")).json(&instruction)).await?;
  Ok(())
}

/// `sent` told to the owner in the background, so the sender's request waits on nothing of it.
pub fn tell_received(app: Arc<App>, sent: Sent) {
  tokio::spawn(async move {
    if let Err(why) = queued(&app, &sent).await {
      eprintln!("bmo-voc: report {} was not told to the owner: {why}", sent.id);
    }
  });
}
