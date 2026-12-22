//! The event stream (`docs/api.md`, 「Events the voc unit publishes」): an event told to one maker reaches that
//! maker and a reader of everything; any other reaches every maker and a reader of everything, and a sender for the
//! reports they own alone, judged on the account service's relations for the report its data names.

use std::convert::Infallible;
use std::sync::Arc;
use std::time::Duration;

use axum::extract::rejection::QueryRejection;
use axum::extract::{Query, State};
use axum::http::HeaderMap;
use axum::response::sse::{Event as Sent, KeepAlive, Sse};
use axum::response::{IntoResponse, Json, Response};
use futures_util::{StreamExt, stream};

use super::{Answer, MOST, PAGE, Served, query};
use crate::access::{self, Caller, event_reader, header_text};
use crate::app::App;
use crate::error::ApiError;
use crate::events::TOLD;
use crate::wire::{EventsQuery, Page, Side, StreamEvent};

/// How often a comment line keeps a stream open.
const KEEP_OPEN: Duration = Duration::from_secs(15);

/// Whether an event reaches a caller: an event told to one maker that maker and a reader of everything alone;
/// any other every maker and a reader of everything, and a sender where they own its report. A check the account
/// service does not answer passes the event over.
async fn reaches(app: &App, caller: &Caller, event: &StreamEvent) -> bool {
  if TOLD.contains(&event.kind.as_str()) {
    return match caller.user.as_deref() {
      None => true,
      Some(user) => caller.side == Side::Maker && event.data["maker"].as_str() == Some(user),
    };
  }
  let Some(report) = event.data["reportId"].as_str() else {
    return false;
  };
  match access::reads_one(app, caller, report).await {
    Ok(reached) => reached,
    Err(why) => {
      eprintln!("bmo-voc: the event {} was not sent: {}", event.id, why.error);
      false
    }
  }
}

fn sent(event: &StreamEvent) -> Sent {
  Sent::default()
    .event(event.kind.clone())
    .id(event.id.to_string())
    .json_data(event)
    .unwrap_or_else(|_| Sent::default().comment("an event that did not render"))
}

fn gone() -> ApiError {
  ApiError::gone("The events after that number are no longer kept; read the reports again.")
}

pub(super) async fn events(
  State(served): State<Served>,
  headers: HeaderMap,
  given: Result<Query<EventsQuery>, QueryRejection>,
) -> Answer<Response> {
  let app = Arc::clone(&served.app);
  let caller = event_reader(&app, &headers).await?;
  let given = query(given)?;
  let resumed = header_text(&headers, "last-event-id").and_then(|id| id.parse::<i64>().ok());
  let after = resumed.or(given.after);
  let kinds: Option<Vec<String>> = given
    .kinds
    .as_deref()
    .map(|kinds| kinds.split(',').map(str::trim).map(str::to_owned).collect());
  let kinded = move |event: &StreamEvent| kinds.as_ref().is_none_or(|kinds| kinds.contains(&event.kind));
  let paged = header_text(&headers, "accept").is_some_and(|accepted| accepted.contains("application/json"));
  if paged {
    let limit = given.limit.unwrap_or(PAGE);
    if !(1..=MOST).contains(&limit) {
      return Err(ApiError::bad_request("`limit` is 1 to 200."));
    }
    let (events, was_gone) = app.events.after(after.unwrap_or(app.events.first()));
    if was_gone && after.is_some() {
      return Err(gone());
    }
    let mut seen: Vec<StreamEvent> = Vec::new();
    for event in events.into_iter().filter(|event| kinded(event)) {
      if seen.len() > limit as usize {
        break;
      }
      if reaches(&app, &caller, &event).await {
        seen.push(event);
      }
    }
    let more = seen.len() > limit as usize;
    seen.truncate(limit as usize);
    return Ok(Json(Page { items: seen, more }).into_response());
  }
  let reader = Arc::clone(&app);
  let live = app.events.subscribe();
  let backlog = match after {
    Some(after) => {
      let (events, was_gone) = app.events.after(after);
      if was_gone {
        return Err(gone());
      }
      events
    }
    None => Vec::new(),
  };
  let cursor = backlog.last().map(|event| event.id).or(after).unwrap_or_else(|| app.events.latest());
  let live = stream::unfold((live, cursor), |(mut live, cursor)| async move {
    loop {
      match live.recv().await {
        Ok(event) if event.id > cursor => {
          let id = event.id;
          return Some((event, (live, id)));
        }
        Ok(_) | Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
        Err(tokio::sync::broadcast::error::RecvError::Closed) => return None,
      }
    }
  });
  let events = stream::iter(backlog)
    .chain(live)
    .filter(move |event| std::future::ready(kinded(event)))
    .filter_map(move |event| {
      let app = Arc::clone(&reader);
      let caller = caller.clone();
      async move { reaches(&app, &caller, &event).await.then_some(event) }
    })
    .map(|event| Ok::<_, Infallible>(sent(&event)))
    .take_until(app.events.stopped());
  Ok(Sse::new(events).keep_alive(KeepAlive::new().interval(KEEP_OPEN)).into_response())
}
