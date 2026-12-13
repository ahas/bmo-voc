//! The voc unit's calls of other units under its own key (`docs/api.md`, 「Calls the voc unit makes」): the key
//! beside the token at the account service and as the bearer at the receiver, each call refused with it made once
//! more under the token, and the token alone where the unit has no key.

use std::sync::{Arc, Mutex};

use axum::Router;
use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Json, Response};
use axum::routing::any;
use bmo_voc::peers::{self, Relation};
use serde_json::json;

use crate::support::{PEER_TOKEN, SENDER, Service, keep_key, scratch, settings, stand};

const KEY: &str = "key-voc";

/// How one call was sent: its bearer and its `Caller-Key`.
type Sent = (String, String);

#[derive(Clone, Default)]
struct Stand {
  heard: Arc<Mutex<Vec<Sent>>>,
  refuses_key: Arc<Mutex<bool>>,
}

async fn answered(State(stand): State<Stand>, request: Request) -> Response {
  let header = |name: &str| {
    request
      .headers()
      .get(name)
      .and_then(|value| value.to_str().ok())
      .unwrap_or_default()
      .to_owned()
  };
  let sent = (header("authorization").trim_start_matches("Bearer ").to_owned(), header("caller-key"));
  let keyed = !sent.1.is_empty();
  stand.heard.lock().unwrap().push(sent);
  if keyed && *stand.refuses_key.lock().unwrap() {
    return StatusCode::FORBIDDEN.into_response();
  }
  Json(json!({ "allowed": true })).into_response()
}

#[tokio::test]
async fn an_account_service_call_carries_the_key_first_and_drops_it_where_refused() {
  let heard = Stand::default();
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let address = format!("http://{}", listener.local_addr().unwrap());
  let router = Router::new().route("/{*rest}", any(answered)).with_state(heard.clone());
  tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
  let folder = scratch();
  let mut settings = settings(&stand().await, &folder);
  settings.accounts.address = address;
  let relation = Relation {
    subject: "user:2".into(),
    relation: "owner",
    object: "voc/report:1".into(),
  };
  let call = async || {
    let reach = peers::accounts(&settings).unwrap();
    let http = peers::http(&reach.address).unwrap();
    peers::holds(&http, &reach, &relation).await.unwrap();
    std::mem::take(&mut *heard.heard.lock().unwrap())
  };
  let sent = |key: &str| (PEER_TOKEN.to_owned(), key.to_owned());

  assert_eq!(call().await, [sent("")], "with no key");
  keep_key(&folder, "voc", KEY);
  assert_eq!(call().await, [sent(KEY)]);
  *heard.refuses_key.lock().unwrap() = true;
  assert_eq!(call().await, [sent(KEY), sent("")], "refused");
  let _ = std::fs::remove_dir_all(folder);
}

#[tokio::test]
async fn a_notice_goes_to_the_receiver_under_the_key_first_and_under_the_token_where_it_is_refused() {
  let stand = stand().await;
  let folder = scratch();
  keep_key(&folder, "voc", KEY);
  let service = Service::start(&stand, folder).await;
  service.sent(SENDER, "bug", "Keyed").await;

  // The stand-in's private-room route takes the receiver's token alone, so reaching a room shows the retry.
  let told = service.stand.instructions(2).await;
  for instruction in told {
    assert_eq!(instruction.authorization.as_deref(), Some("Bearer key-voc"));
  }
  service.stop().await;
}
