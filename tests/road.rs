//! The road a call to the voc service takes, and the road a peer call from it takes (`docs/api.md`,
//! 「Calls the voc unit makes」): the unit's socket where one answers beside the port of its address
//! on this machine, the address itself everywhere else.

use axum::routing::get;
use axum::{Json, Router};
use bmo_voc::peers::http;
use bmo_voc::wire::Health;

/// A stand-in service answering the health route on one road and naming that road by.
fn road(said: &'static str) -> Router {
  Router::new().route(
    "/health",
    get(move || async move {
      Json(Health {
        ready: true,
        reason: None,
        version: said.to_owned(),
      })
    }),
  )
}

async fn answered_by(base: &str) -> String {
  let plain = bmo_app_transport::client(base).expect("a client for the address");
  let answered: Health = plain
    .get(format!("{base}/health"))
    .send()
    .await
    .expect("the service answered")
    .json()
    .await
    .expect("the answer reads");
  answered.version
}

async fn peer_answered_by(base: &str) -> String {
  let answered: Health = http(base)
    .unwrap()
    .get(format!("{base}/health"))
    .send()
    .await
    .expect("the peer answered")
    .json()
    .await
    .expect("the answer reads");
  answered.version
}

#[tokio::test]
async fn a_call_to_the_service_with_a_socket_beside_its_port_is_answered_on_that_socket() {
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a loopback port");
  let base = format!("http://{}", listener.local_addr().expect("the port is known"));
  // The road is answered by the listener, the path kept by its standing: the test serves on the
  // one and clears the other when its own assertions have run.
  let sockets = bmo_app_transport::beside(&listener);
  let (on_socket, standing) = sockets.into_iter().next().expect("the socket beside the port").into_parts();
  let over_address = tokio::spawn(async move { axum::serve(listener, road("address")).await });
  let over_socket = tokio::spawn(async move { axum::serve(on_socket, road("socket")).await });

  let said = answered_by(&base).await;
  let said_by_peer = peer_answered_by(&base).await;

  assert_eq!(said, "socket", "the call reached the service by its socket");
  assert_eq!(said_by_peer, "socket", "a peer client of the address takes the same road");
  over_address.abort();
  over_socket.abort();
  drop(standing);
}

#[tokio::test]
async fn a_call_to_the_service_with_no_socket_beside_its_port_is_answered_on_its_address() {
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a loopback port");
  let base = format!("http://{}", listener.local_addr().expect("the port is known"));
  if let Some(standing) = bmo_app_transport::path_for(&base) {
    let _ = std::fs::remove_file(standing);
  }
  let over_address = tokio::spawn(async move { axum::serve(listener, road("address")).await });

  let said = answered_by(&base).await;
  let said_by_peer = peer_answered_by(&base).await;

  assert_eq!(said, "address", "with no socket the address carries the call");
  assert_eq!(said_by_peer, "address", "a peer client of the address keeps it too");
  over_address.abort();
}

fn settings_over(root: &std::path::Path) -> bmo_voc::settings::Settings {
  let environment =
    std::collections::HashMap::from([("BMO_VOC_SERVER__DATA_ROOT".to_owned(), root.display().to_string())]);

  bmo_voc::settings::Settings::read(root, Some(environment)).unwrap()
}

#[test]
fn the_account_service_is_found_in_the_data_roots_file_and_never_from_one_that_cannot_be_read() {
  let root = crate::support::scratch();
  std::fs::create_dir_all(root.join("env")).unwrap();
  let file = root.join("env/web.toml");
  let settings = settings_over(&root);

  let absent = bmo_voc::peers::accounts(&settings).unwrap_err().to_string();
  assert!(absent.contains("set nowhere") && absent.contains("web.toml"), "{absent}");

  std::fs::write(&file, "[server]\nlisten = \"127.0.0.1:13127\"\ntoken = \"t\"\n").unwrap();
  let reach = bmo_voc::peers::accounts(&settings).unwrap();
  assert_eq!((reach.address.as_str(), reach.token.as_str()), ("http://127.0.0.1:13127", "t"));

  std::fs::write(&file, "[server\nlisten =").unwrap();
  let torn = bmo_voc::peers::accounts(&settings).unwrap_err().to_string();
  assert!(torn.contains("web.toml") && torn.contains("not TOML"), "{torn}");

  std::fs::remove_file(&file).unwrap();
  std::fs::create_dir(&file).unwrap();
  let unreadable = bmo_voc::peers::accounts(&settings).unwrap_err().to_string();
  assert!(
    unreadable.contains("web.toml") && unreadable.contains("could not be read"),
    "{unreadable}"
  );
}

#[test]
fn the_data_root_is_the_settings_else_the_home_and_otherwise_none() {
  use std::path::Path;

  use bmo_voc::settings::data_root_of;

  assert_eq!(data_root_of(Path::new("/srv/bmo"), None).unwrap(), Path::new("/srv/bmo"));
  assert_eq!(
    data_root_of(Path::new(""), Some("/srv/tester".into())).unwrap(),
    Path::new("/srv/tester/.local/share/bmo/data")
  );
  for home in [None, Some("".into())] {
    let refused = data_root_of(Path::new(""), home).unwrap_err();
    assert!(refused.contains("data_root") && refused.contains("HOME"), "{refused}");
  }
}

#[test]
fn a_receiver_env_file_that_stands_and_cannot_be_read_is_a_fault_naming_it() {
  let root = crate::support::scratch();
  std::fs::create_dir_all(root.join("env")).unwrap();
  let settings = settings_over(&root);

  let absent = bmo_voc::notices::receiver(&settings).unwrap_err();
  assert!(absent.contains("RECEIVER_ADDRESS") && absent.contains("receiver.env"), "{absent}");

  std::fs::create_dir(root.join("env/receiver.env")).unwrap();
  let unreadable = bmo_voc::notices::receiver(&settings).unwrap_err();
  assert!(
    unreadable.contains("receiver.env") && unreadable.contains("could not be read"),
    "{unreadable}"
  );
}
