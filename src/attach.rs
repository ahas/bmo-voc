//! What this unit states of itself as it serves (bmo-app-sdk's `docs/attach.md`): where its screen is served.

use std::collections::BTreeMap;
use std::net::{Ipv4Addr, SocketAddr};
use std::time::Duration;

use bmo_app_attach::{Account, Offer};
use serde_json::Value;

use crate::settings::Settings;
use crate::{declared, peers};

/// The bundle's words by language.
const PACKS: [(&str, &str); 4] = [
  ("en", include_str!("../client/i18n/en.json")),
  ("ja", include_str!("../client/i18n/ja.json")),
  ("ko", include_str!("../client/i18n/ko.json")),
  ("zh-CN", include_str!("../client/i18n/zh-CN.json")),
];

// The screen's title in every language, at `pointer` of the bundle's words.
fn named(pointer: &str) -> Result<BTreeMap<String, String>, String> {
  PACKS
    .iter()
    .map(|(language, pack)| {
      let words: Value =
        serde_json::from_str(pack).map_err(|why| format!("the words in {language} do not read: {why}"))?;
      let word = words
        .pointer(pointer)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("the words in {language} hold nothing at {pointer}"))?;

      Ok(((*language).to_owned(), word.to_owned()))
    })
    .collect()
}

/// The attachment: the screen's title.
pub fn offer() -> Result<Offer, String> {
  Ok(Offer {
    name: named("/voc/title")?,
    icon: "i-material-symbols-campaign-outline".to_owned(),
    links: Vec::new(),
    fills: Vec::new(),
    section: None,
    removal: None,
    words: BTreeMap::new(),
  })
}

/// The address a service listening at `listening` states: one listening everywhere is called on the loopback.
pub fn address_of(mut listening: SocketAddr) -> String {
  if listening.ip().is_unspecified() {
    listening.set_ip(Ipv4Addr::LOCALHOST.into());
  }

  format!("http://{listening}")
}

/// The attachment stated at `address` under the unit's key, asked again after `pause` while the account service
/// does not answer.
pub async fn announce(settings: &Settings, address: &str, pause: Duration) -> Result<(), String> {
  let web = peers::accounts(settings).map_err(|fault| fault.to_string())?;
  let key = declared::own_key(settings)?;

  Account::new(&web.address, &web.token, &key)
    .announce_when_answered(address, &offer()?, pause)
    .await
    .map_err(|why| why.to_string())
}
