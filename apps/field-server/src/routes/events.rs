use std::convert::Infallible;

use axum::Router;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, HeaderValue, header};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use futures_util::StreamExt;
use futures_util::stream;
use tokio::sync::broadcast;

use crate::error::ApiError;
use crate::routes::subjects::require_researcher;
use crate::state::{AppState, FieldEvent};

pub fn router() -> Router<AppState> {
    Router::new().route("/api/v1/sessions/{session_id}/events", get(session_events))
}

async fn session_events(
    State(state): State<AppState>,
    Path(session_id): Path<String>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    require_researcher(&state, &headers)?;
    let last_event_id = parse_last_event_id(&headers)?;
    let receiver = state.event_bus.subscribe();
    let events = state.ledger.replay_events(&session_id, last_event_id);
    let last_replayed_id = events
        .iter()
        .map(|event| event.event_seq)
        .max()
        .or(last_event_id)
        .unwrap_or_default();
    // Local clients reconnect with Last-Event-ID. Closing an idle stream bounds
    // stale LAN connections and test reads without losing events, because each
    // reconnect starts by replaying the ledger after the last delivered id.
    let idle_timeout = state.config.sse_idle_timeout;

    let replay_stream = stream::iter(
        events
            .into_iter()
            .map(|event| Ok::<Event, Infallible>(format_sse_event(event))),
    );
    let live_stream = stream::unfold(
        (receiver, session_id, last_replayed_id, idle_timeout),
        |(mut receiver, session_id, mut last_seen_id, idle_timeout)| async move {
            loop {
                match tokio::time::timeout(idle_timeout, receiver.recv()).await {
                    Ok(Ok(event)) => {
                        if event.session_id == session_id && event.event_seq > last_seen_id {
                            last_seen_id = event.event_seq;
                            return Some((
                                Ok::<Event, Infallible>(format_sse_event(event)),
                                (receiver, session_id, last_seen_id, idle_timeout),
                            ));
                        }
                    }
                    Ok(Err(error)) => {
                        if live_recv_error_closes_for_replay(&error) {
                            return None;
                        }
                    }
                    Err(_) => return None,
                }
            }
        },
    );

    let response =
        Sse::new(replay_stream.chain(live_stream).boxed()).keep_alive(KeepAlive::default());
    let mut response = response.into_response();
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/event-stream; charset=utf-8"),
    );
    Ok(response)
}

fn parse_last_event_id(headers: &HeaderMap) -> Result<Option<u64>, ApiError> {
    let Some(value) = headers.get("last-event-id") else {
        return Ok(None);
    };
    let value = value
        .to_str()
        .map_err(|_| ApiError::bad_request("Last-Event-ID must be numeric"))?;
    value
        .parse::<u64>()
        .map(Some)
        .map_err(|_| ApiError::bad_request("Last-Event-ID must be numeric"))
}

fn format_sse_event(event: FieldEvent) -> Event {
    let payload = serde_json::to_string(&event.payload).expect("event payload JSON");
    Event::default()
        .id(event.event_seq.to_string())
        .event(safe_event_type(&event.event_type))
        .data(payload)
}

fn safe_event_type(event_type: &str) -> String {
    if !event_type.is_empty()
        && event_type.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '.' | '_' | '-')
        })
    {
        return event_type.to_string();
    }

    "message".to_string()
}

fn live_recv_error_closes_for_replay(error: &broadcast::error::RecvError) -> bool {
    matches!(
        error,
        broadcast::error::RecvError::Lagged(_) | broadcast::error::RecvError::Closed
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lagged_broadcast_receiver_closes_stream_so_client_can_replay_from_last_event_id() {
        assert!(live_recv_error_closes_for_replay(
            &broadcast::error::RecvError::Lagged(3)
        ));
    }
}
