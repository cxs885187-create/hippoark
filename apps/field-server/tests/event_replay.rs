mod support;

use axum::http::{HeaderMap, HeaderValue, StatusCode};
use hippo_field_server::state::FieldEvent;
use support::{
    cookie_headers, request_with_headers, researcher_cookie, response_text, test_app_with_events,
};

#[tokio::test]
async fn event_stream_replays_from_last_event_id_without_duplicates() {
    let app = test_app_with_events(vec![
        FieldEvent::new(
            1,
            "session-a",
            "session.created",
            serde_json::json!({"ok": true}),
        ),
        FieldEvent::new(
            2,
            "session-a",
            "recording.started",
            serde_json::json!({"chunk": 1}),
        ),
        FieldEvent::new(
            3,
            "session-a",
            "transcript.approved",
            serde_json::json!({"turn": 1}),
        ),
        FieldEvent::new(
            4,
            "session-b",
            "session.created",
            serde_json::json!({"ok": true}),
        ),
    ]);
    let cookie = researcher_cookie(&app).await;
    let mut headers: HeaderMap = cookie_headers(&cookie);
    headers.insert("last-event-id", HeaderValue::from_static("1"));

    let response = request_with_headers(
        &app,
        "GET",
        "/api/v1/sessions/session-a/events",
        headers,
        None,
    )
    .await;

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers()["content-type"],
        "text/event-stream; charset=utf-8"
    );
    let body = response_text(response).await;
    assert!(!body.contains("id: 1\n"));
    assert!(body.contains("id: 2\n"));
    assert!(body.contains("id: 3\n"));
    assert!(!body.contains("id: 4\n"));
    assert!(body.find("id: 2\n").unwrap() < body.find("id: 3\n").unwrap());
}

#[tokio::test]
async fn invalid_last_event_id_returns_bad_request_instead_of_full_replay() {
    let app = test_app_with_events(vec![FieldEvent::new(
        1,
        "session-a",
        "session.created",
        serde_json::json!({"ok": true}),
    )]);
    let cookie = researcher_cookie(&app).await;
    let mut headers: HeaderMap = cookie_headers(&cookie);
    headers.insert("last-event-id", HeaderValue::from_static("not-a-number"));

    let response = request_with_headers(
        &app,
        "GET",
        "/api/v1/sessions/session-a/events",
        headers,
        None,
    )
    .await;

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn sse_event_type_newlines_are_sanitized() {
    let app = test_app_with_events(vec![FieldEvent::new(
        1,
        "session-a",
        "bad\nevent",
        serde_json::json!({"ok": true}),
    )]);
    let cookie = researcher_cookie(&app).await;
    let response = request_with_headers(
        &app,
        "GET",
        "/api/v1/sessions/session-a/events",
        cookie_headers(&cookie),
        None,
    )
    .await;

    assert_eq!(response.status(), StatusCode::OK);
    let body = response_text(response).await;
    assert!(body.contains("event: message\n"));
    assert!(!body.contains("event: bad\nevent\n"));
}
