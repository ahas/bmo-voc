//! A call under a unit's own key (`docs/api.md`, 「Who calls」): the account service's word on the key, the person it
//! acts for and what the voc unit's own design (`relations.toml`) gives it, over the stand-in answering
//! `POST /callers/check` from that design. The tokens stand as they did.

use reqwest::Method;
use serde_json::{Value, json};

use crate::support::{
  Account, CONSOLE, KEY_ACTING, KEY_TESTBED, KEY_WEB, MAKER, SENDER, Service, TOKEN, console, report,
};

const KEY_UNKNOWN: &str = "key-unknown";
/// Account ids, as a unit's key names a person.
const PERSON: &str = "7";
const ADMINISTRATOR: &str = "8";

async fn asked(service: &Service, path: &str, key: &str, headers: &[(&str, &str)]) -> (u16, Value) {
  let mut headers = headers.to_vec();
  headers.push(("accept", "application/json"));
  service.ask(Method::GET, path, Some(key), &headers, None).await
}

#[tokio::test]
async fn the_consoles_key_acts_for_the_person_it_names_on_the_side_the_relations_give() {
  let service = Service::fresh().await;
  service.stand.administer(ADMINISTRATOR, true);

  for (person, side) in [(PERSON, "sender"), (ADMINISTRATOR, "maker")] {
    let (status, me) =
      asked(&service, "/me", KEY_WEB, &[("Owner-Key", person), ("Owner-Role", "member")]).await;
    assert_eq!(
      (status, me["user"].as_str(), me["side"].as_str()),
      (200, Some(person), Some(side)),
      "{me}"
    );
  }
  service.stop().await;
}

#[tokio::test]
async fn the_consoles_key_writes_a_report_as_the_person_it_names() {
  let service = Service::fresh().await;
  let account = Account {
    full_name: "Keyed Sender".to_owned(),
    company: None,
  };
  service.stand.accounts.lock().unwrap().insert(PERSON.to_owned(), account);
  let form = report("bug", "Keyed").to_string();
  let person = console(PERSON, "member");

  let (status, refused) = service.post_form(Some(KEY_ACTING), &person, Some(&form), &[]).await;
  assert_eq!(status, 403, "{refused}");
  let (status, sent) = service.post_form(Some(KEY_WEB), &person, Some(&form), &[]).await;
  assert_eq!((status, sent["sender"]["user"].as_str()), (201, Some(PERSON)), "{sent}");
  service.stop().await;
}

#[tokio::test]
async fn a_key_with_no_line_is_refused_and_a_key_naming_no_person_reads_no_report() {
  let service = Service::fresh().await;
  service.sent(SENDER, "bug", "Own").await;
  let person = [("Owner-Key", PERSON), ("Owner-Role", "member")];

  // Acting for the person is not enough: the unit holds the route's own line, or the call is refused.
  for key in [KEY_ACTING, KEY_TESTBED, KEY_UNKNOWN] {
    assert_eq!(asked(&service, "/reports", key, &person).await.0, 403, "{key}");
  }
  for path in ["/me", "/reports", "/unread", "/companies"] {
    let (status, refused) = asked(&service, path, KEY_WEB, &[]).await;
    assert_eq!((status, refused["code"].as_str()), (403, Some("forbidden")), "{path}: {refused}");
  }
  for owner in ["someone", "0", ""] {
    assert_eq!(asked(&service, "/reports", KEY_WEB, &[("Owner-Key", owner)]).await.0, 403, "{owner:?}");
  }
  let body = json!({ "state": "done" });
  let (status, _) = service.ask(Method::PUT, "/reports/r/state", Some(KEY_WEB), &[], Some(body)).await;
  assert_eq!(status, 403);
  service.stop().await;
}

#[tokio::test]
async fn the_stream_is_read_for_no_person_by_the_key_that_views_it_and_for_a_person_as_theirs() {
  let service = Service::fresh().await;
  service.stand.stream_owned().await;
  service.sent(SENDER, "bug", "Rung").await;
  service.stand.administer(ADMINISTRATOR, true);

  let (status, page) = asked(&service, "/events", KEY_WEB, &[]).await;
  assert_eq!(
    (status, page["items"].as_array().is_some_and(|items| !items.is_empty())),
    (200, true),
    "{page}"
  );
  assert_eq!(asked(&service, "/events", KEY_ACTING, &[]).await.0, 403);
  assert_eq!(asked(&service, "/events", KEY_WEB, &[("Owner-Key", ADMINISTRATOR)]).await.0, 200);
  // A person holding no report reads no event, under a key as under the console.
  assert_eq!(asked(&service, "/events", KEY_WEB, &[("Owner-Key", PERSON)]).await.0, 403);
  assert_eq!(asked(&service, "/events", KEY_ACTING, &[("Owner-Key", ADMINISTRATOR)]).await.0, 403);
  assert_eq!(asked(&service, "/events", CONSOLE, &[("Owner-Key", MAKER)]).await.0, 200);
  service.stop().await;
}

#[tokio::test]
async fn health_opens_to_the_key_holding_it() {
  let service = Service::fresh().await;

  for (bearer, expected) in [(KEY_TESTBED, 200), (KEY_WEB, 403), (TOKEN, 200), (CONSOLE, 200)] {
    assert_eq!(asked(&service, "/health", bearer, &[]).await.0, expected, "{bearer}");
  }
  service.stop().await;
}

#[tokio::test]
async fn a_key_is_refused_where_the_account_service_answers_no_check() {
  let service = Service::fresh().await;
  service.stand.fail_relations(true);

  let (status, refused) = asked(&service, "/me", KEY_WEB, &[("Owner-Key", PERSON)]).await;
  assert_eq!((status, refused["code"].as_str()), (502, Some("upstream-failed")), "{refused}");
  service.stop().await;
}
