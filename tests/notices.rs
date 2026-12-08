//! The notice of a report received: queued with the receiver as a fact, its next step and its reason in the
//! private room of each account holding the maker's relation, the receiver found through the data root's
//! `env/receiver.env`; one notice to a report in each such room, none to an account that is no maker or keeps no
//! room, and a report sent whatever the receiver answers.

use reqwest::Method;
use serde_json::{Value, json};

use crate::support::{
  LONE_SENDER, MAKER, MAKER_ROOM, OTHER_MAKER, OTHER_MAKER_ROOM, RECEIVER_TOKEN, SENDER, Service, report,
  scratch, stand,
};

/// An instruction's body with its room taken out.
fn without_room(body: &Value) -> Value {
  let mut body = body.clone();
  body.as_object_mut().unwrap().remove("room");
  body
}

/// The rooms the instructions were queued in, in order.
fn rooms(taken: &[crate::support::Instruction]) -> Vec<i64> {
  let mut rooms: Vec<i64> =
    taken.iter().map(|instruction| instruction.body["room"].as_i64().unwrap()).collect();
  rooms.sort();
  rooms
}

/// The fact an instruction is said as.
fn fact(instruction: &Value) -> &Value {
  &instruction["said"]["fact"]
}

#[tokio::test]
async fn a_report_received_is_told_in_each_maker_s_private_room_as_a_fact_its_next_step_and_its_reason() {
  let stand = stand().await;
  let folder = scratch();
  std::fs::write(folder.join("settings.toml"), "[console]\naddress = \"https://console.example/base/\"\n")
    .unwrap();
  let service = Service::start(&stand, folder).await;
  let id = service.sent(SENDER, "bug", "Save does nothing").await;

  let taken = stand.instructions(2).await;
  assert_eq!(rooms(&taken), [MAKER_ROOM, OTHER_MAKER_ROOM]);
  assert_eq!(
    without_room(&taken[0].body),
    without_room(&taken[1].body),
    "each maker is told the same"
  );
  assert_eq!(taken[0].authorization.as_deref(), Some(format!("Bearer {RECEIVER_TOKEN}").as_str()));
  let kind = format!("voc:report-received:{id}");
  assert_eq!(
    taken[0].body,
    json!({
      "room": taken[0].body["room"],
      "said": { "fact": {
        "code": "voc:report-received",
        "reportId": id,
        "kind": "bug",
        "title": "Save does nothing",
        "line": "The save button does nothing.",
        "sender": "Test Sender",
        "company": "Company One",
        "open": format!("https://console.example/base/voc/{id}"),
        "next": "Open the report and answer the sender or move its state.",
        "reason": "Nothing else tells the platform's administrators a report arrived.",
      } },
      "sort": "notice",
      "kind": kind,
      "summary": kind,
      "publisher": "voc",
    })
  );
  service.stop().await;
}

#[tokio::test]
async fn each_report_is_told_under_its_own_kind_with_its_screen_path_where_no_console_address_is_given() {
  let stand = stand().await;
  let service = Service::start(&stand, scratch()).await;
  let long = "x".repeat(300);
  let mut written = report("suggestion", "A long one");
  written["body"] = json!(format!("\n  \n{long}\nsecond line"));
  let (status, sent) = service.send(LONE_SENDER, &written, &[]).await;
  assert_eq!(status, 201, "{sent}");
  let first = sent["id"].as_str().unwrap().to_owned();
  let second = service.sent(SENDER, "bug", "Another").await;

  let taken = stand.instructions(4).await;
  let told = |id: &str| {
    taken
      .iter()
      .find(|instruction| fact(&instruction.body)["reportId"] == id)
      .map(|instruction| instruction.body.clone())
      .unwrap()
  };
  let lone = told(&first);
  assert_eq!(lone["kind"], format!("voc:report-received:{first}"));
  assert_eq!(fact(&lone)["company"], Value::Null);
  assert_eq!(fact(&lone)["open"], format!("/voc/{first}"));
  assert_eq!(fact(&lone)["line"], format!("{}…", "x".repeat(199)));
  assert_eq!(told(&second)["kind"], format!("voc:report-received:{second}"));
  service.stop().await;
}

#[tokio::test]
async fn a_receiver_that_refuses_leaves_the_report_sent() {
  let stand = stand().await;
  stand.refuse(true);
  let service = Service::start(&stand, scratch()).await;
  let id = service.sent(SENDER, "bug", "Told nowhere").await;

  assert_eq!(stand.instructions(2).await.len(), 2);
  let (status, read) = service.maker(MAKER, Method::GET, &format!("/reports/{id}"), None).await;
  assert_eq!(status, 200, "{read}");
  assert_eq!(read["title"], "Told nowhere");
  service.stop().await;
}

#[tokio::test]
async fn a_maker_keeping_no_private_room_and_an_account_that_is_no_maker_are_told_nothing() {
  let stand = stand().await;
  stand.forget_room(OTHER_MAKER);
  stand.rooms.lock().unwrap().insert(SENDER.to_owned(), 5151);
  let service = Service::start(&stand, scratch()).await;
  let first = service.sent(SENDER, "bug", "One maker").await;
  let second = service.sent(SENDER, "bug", "Still one").await;

  let taken = stand.instructions(2).await;
  assert_eq!(rooms(&taken), [MAKER_ROOM, MAKER_ROOM]);
  let reports: Vec<&str> = taken
    .iter()
    .map(|instruction| fact(&instruction.body)["reportId"].as_str().unwrap())
    .collect();
  assert!(reports.contains(&first.as_str()) && reports.contains(&second.as_str()));
  let asked = stand.relation_calls_of("subjects", 2).await;
  assert!(
    asked
      .iter()
      .all(|call| call.body == json!({ "relation": "admin", "object": "platform:root" }))
  );
  service.stop().await;
}
