//! The owner's notice of a report received: queued with the receiver in the owner's private room as a fact, its
//! next step and its reason, the receiver found through the data root's `env/receiver.env`; one notice to a report,
//! and a report sent whatever the receiver answers.

use reqwest::Method;
use serde_json::{Value, json};

use crate::support::{
  LONE_SENDER, MAKER, OWNER_ROOM, RECEIVER_TOKEN, SENDER, Service, report, scratch, stand,
};

/// The fact an instruction is said as.
fn fact(instruction: &Value) -> &Value {
  &instruction["said"]["fact"]
}

#[tokio::test]
async fn a_report_received_is_told_to_the_owner_in_his_private_room_as_a_fact_its_next_step_and_its_reason()
{
  let stand = stand().await;
  let folder = scratch();
  std::fs::write(folder.join("settings.toml"), "[console]\naddress = \"https://console.example/base/\"\n")
    .unwrap();
  let service = Service::start(&stand, folder).await;
  let id = service.sent(SENDER, "bug", "Save does nothing").await;

  let taken = stand.instructions(1).await;
  assert_eq!(taken.len(), 1);
  assert_eq!(taken[0].authorization.as_deref(), Some(format!("Bearer {RECEIVER_TOKEN}").as_str()));
  let kind = format!("voc:report-received:{id}");
  assert_eq!(
    taken[0].body,
    json!({
      "room": OWNER_ROOM,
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

  let taken = stand.instructions(2).await;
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

  assert_eq!(stand.instructions(1).await.len(), 1);
  let (status, read) = service.maker(MAKER, Method::GET, &format!("/reports/{id}"), None).await;
  assert_eq!(status, 200, "{read}");
  assert_eq!(read["title"], "Told nowhere");
  service.stop().await;
}
