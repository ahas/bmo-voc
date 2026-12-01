//! The service as it runs: its settings, the store it is master of and the events it publishes. Each
//! call's client stands beside the peer it calls, found afresh for the call.

use std::sync::Arc;

use crate::events::Events;
use crate::settings::Settings;
use crate::store::Store;

/// The service's state, shared by every route.
pub struct App {
  pub settings: Settings,
  pub store: Store,
  pub events: Events,
}

impl App {
  /// The service's state over `store`.
  pub fn new(settings: Settings, store: Store) -> Arc<Self> {
    Arc::new(Self {
      settings,
      store,
      events: Events::new(),
    })
  }
}
