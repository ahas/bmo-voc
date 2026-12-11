//! The store's schema: the numbered migrations applied in order as the store opens, each once, and a file holding
//! more than the binary knows refused.

use rusqlite::Connection;

use bmo_voc::store::Store;

use crate::support::scratch;

const MIGRATIONS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/src/migrations");

/// How many migrations the file holds, by its `user_version`.
fn held(path: &std::path::Path) -> i64 {
  Connection::open(path)
    .unwrap()
    .query_row("PRAGMA user_version", [], |row| row.get(0))
    .unwrap()
}

#[test]
fn every_migration_is_applied_once_and_a_newer_file_is_refused() {
  let written = std::fs::read_dir(MIGRATIONS).unwrap().count() as i64;
  let path = scratch().join("voc.db");

  drop(Store::open(&path).unwrap());
  assert_eq!(held(&path), written);
  drop(Store::open(&path).expect("a store holding every migration opens again, applying none twice"));
  assert_eq!(held(&path), written);

  Connection::open(&path)
    .unwrap()
    .execute_batch(&format!("PRAGMA user_version = {}", written + 1))
    .unwrap();
  assert!(
    Store::open(&path).is_err(),
    "a store holding a migration this binary does not know is refused"
  );
}

// A store file holding one report written with the kind and state words given, and the id it stands under.
fn holding(kind: &str, state: &str) -> (Store, &'static str) {
  let path = scratch().join("voc.db");
  drop(Store::open(&path).unwrap());
  Connection::open(&path)
    .unwrap()
    .execute(
      "INSERT INTO reports (id, kind, title, body, state, sender_user, sender_name, context_path, \
       context_console_version, context_browser, sent_at, activity_at, maker_activity_at) \
       VALUES ('r1', ?1, 't', 'b', ?2, 'u', 'U', '/', '1', 'b', 1, 1, 1)",
      [kind, state],
    )
    .unwrap();
  (Store::open(&path).unwrap(), "r1")
}

#[test]
fn a_report_whose_kind_and_state_words_read_is_answered() {
  let (store, id) = holding("bug", "received");
  let head = store.read(|connection| bmo_voc::store::head(connection, id)).unwrap().unwrap();

  assert_eq!((head.kind, head.state), (bmo_voc::wire::Kind::Bug, bmo_voc::wire::State::Received));
}

#[test]
fn a_stored_kind_or_state_that_does_not_read_fails_naming_the_word() {
  for (kind, state, word) in
    [("bogus-kind", "received", "bogus-kind"), ("bug", "bogus-state", "bogus-state")]
  {
    let (store, id) = holding(kind, state);
    let refused = store
      .read(|connection| bmo_voc::store::head(connection, id))
      .expect_err("an unreadable word fails");

    assert!(refused.error.contains(word), "{}", refused.error);
  }
}
