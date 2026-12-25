//! The events the voc unit publishes (`docs/api.md`, 「Events the voc unit publishes」): kept since the start, at
//! most the last 1000, numbered upward from the start's moment in milliseconds times 1000, and handed to every
//! open stream as they are published.

use std::ops::Deref;

use bmo_app_events as shared;
use serde::Serialize;

/// A report sent by a sender.
pub const RECEIVED: &str = "report.received";
/// A reply of the maker's.
pub const ANSWERED: &str = "report.answered";
/// A reply of the sender's.
pub const FOLLOWED: &str = "report.followed";
/// A state moved by the maker.
pub const CHANGED: &str = "report.changed";
/// A report sent, told to one maker: one for each account holding the maker's relation, naming it.
pub const INBOX_RECEIVED: &str = "inbox.received";
/// A reply of the sender's, told to one maker as `INBOX_RECEIVED` is.
pub const INBOX_FOLLOWED: &str = "inbox.followed";

/// The kinds the unit publishes.
pub const KINDS: [&str; 6] = [RECEIVED, ANSWERED, FOLLOWED, CHANGED, INBOX_RECEIVED, INBOX_FOLLOWED];
/// The kinds told to one maker, each reaching the maker it names alone.
pub const TOLD: [&str; 2] = [INBOX_RECEIVED, INBOX_FOLLOWED];

/// The kept events and the live readers.
#[derive(Default)]
pub struct Events(shared::Events);

impl Deref for Events {
  type Target = shared::Events;

  fn deref(&self) -> &Self::Target {
    &self.0
  }
}

impl Events {
  pub fn new() -> Self {
    Self::default()
  }

  /// One event published to every reader it reaches.
  pub fn publish(&self, kind: &str, data: impl Serialize) {
    self.0.publish(kind, serde_json::to_value(data).unwrap_or_default(), ());
  }
}
