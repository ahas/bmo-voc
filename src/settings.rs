//! The settings (`docs/api.md`, 「Settings」): the defaults built in from `settings.toml`, then the settings
//! folder's `settings.toml` and `settings.local.toml` where they stand, then the environment.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use bmo_app_settings as shared;
use serde::Deserialize;

/// The defaults, as the repository's own settings file states them.
const DEFAULTS: &str = include_str!("../settings.toml");
/// The environment variable naming the settings folder.
const SETTINGS_FOLDER: &str = "BMO_VOC_SETTINGS";
/// What every environment variable that sets a key begins with.
const ENVIRONMENT_PREFIX: &str = "BMO_VOC";

/// Everything the service and its command are started with.
#[derive(Clone, Debug, Deserialize)]
pub struct Settings {
  pub server: Server,
  pub console: Console,
  pub store: Store,
  pub attachments: Attachments,
  pub accounts: Peer,
  pub receiver: Peer,
}

/// The HTTP server.
#[derive(Clone, Debug, Deserialize)]
pub struct Server {
  /// Where the service answers.
  pub listen: SocketAddr,
  /// The service token; an empty one lets no reader of everything in.
  pub token: String,
  /// The data root; the deployment's conventional one under the home where empty.
  pub data_root: PathBuf,
}

/// The console bundle and the console's credential.
#[derive(Clone, Debug, Deserialize)]
pub struct Console {
  /// The console's credential; an empty one reaches nothing.
  pub token: String,
  /// The bundle's built folder; a relative one is read from where the process starts.
  pub folder: PathBuf,
  /// The console's public address, which the owner's notice writes a report's link under; empty, the link is
  /// the screen's path alone.
  pub address: String,
}

/// The store of reports and the folder of their attachments' bytes.
#[derive(Clone, Debug, Deserialize)]
pub struct Store {
  /// The SQLite file; a relative one is read from where the process starts.
  pub path: PathBuf,
  /// The folder of the attachments' bytes; a relative one is read from where the process starts.
  pub files: PathBuf,
}

/// What one report may carry.
#[derive(Clone, Debug, Deserialize)]
pub struct Attachments {
  /// How many files one report carries at most.
  pub max_files: usize,
  /// How large one file may be, in bytes.
  pub max_bytes: usize,
}

/// A peer the unit calls: its base address and token named outright, or nothing where the data root's file is
/// read.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Peer {
  pub address: String,
  pub token: String,
}

impl Settings {
  /// The settings of this process: its settings folder, then its environment.
  pub fn load() -> Result<Self, String> {
    Self::read(&folder()?, None)
  }

  /// The settings read from `dir`, then from `environment` where it is given and from the process's own
  /// environment where it is not.
  pub fn read(dir: &Path, environment: Option<HashMap<String, String>>) -> Result<Self, String> {
    shared::read(DEFAULTS, ENVIRONMENT_PREFIX, dir, environment)
  }

  /// The data root: the settings', else the deployment's conventional one under the home.
  pub fn data_root(&self) -> Result<PathBuf, String> {
    shared::data_root_of(&self.server.data_root, std::env::var_os("HOME"))
  }

  /// The service's own base address, as a caller on this machine reaches it.
  pub fn base_address(&self) -> String {
    shared::base_address(self.server.listen)
  }
}

/// The settings folder: the one the environment names, else the folder above the one holding the binary, a
/// deployment's root.
fn folder() -> Result<PathBuf, String> {
  shared::folder(SETTINGS_FOLDER)
    .map_err(|_| format!("the settings folder is set nowhere: set {SETTINGS_FOLDER}"))
}
