//! What the service reads of where it stands: its data root, and the account service and the receiver it finds in
//! the data root's env files.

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
