mod support;

use axum::http::StatusCode;
use hippo_field_server::launcher::{LaunchMode, ReleaseLaunchConfig, build_release_state};
use hippo_field_server::state::FieldEvent;
use support::{
    cookie_headers, request, request_with_headers, researcher_cookie, response_text, test_app,
    test_app_with_events,
};

#[test]
fn release_launcher_defaults_to_loopback_synthetic_demo_without_cloud_database() {
    let config = ReleaseLaunchConfig::from_env_values(|key| match key {
        "HIPPO_FIELD_MODE" => Some("synthetic-demo".to_string()),
        "HIPPO_FIELD_DATA_DIR" => Some("field-data".to_string()),
        _ => None,
    })
    .expect("synthetic demo config");

    assert_eq!(config.bind_addr, "127.0.0.1:3210");
    assert_eq!(config.mode, LaunchMode::SyntheticDemo);
    assert!(config.data_dir.ends_with("field-data"));
    assert!(!config.uses_cloud_database);
}

#[test]
fn release_demo_state_lists_only_synthetic_subjects() {
    let config = ReleaseLaunchConfig::from_env_values(|key| match key {
        "HIPPO_FIELD_MODE" => Some("synthetic-demo".to_string()),
        _ => None,
    })
    .expect("synthetic demo config");
    let state = build_release_state(&config).expect("release demo state");

    let subjects = state.ledger.list_subjects();
    assert_eq!(subjects.len(), 1);
    assert_eq!(subjects[0].subject_id, "subject-demo-a");
    assert!(subjects[0].display_code.contains("DEMO"));
}

#[tokio::test]
async fn sse_replay_never_leaks_events_from_another_session() {
    let app = test_app_with_events(vec![
        FieldEvent::new(
            1,
            "session-a",
            "transcript.approved",
            serde_json::json!({"subject_id": "subject-a", "text": "synthetic-a"}),
        ),
        FieldEvent::new(
            2,
            "session-b",
            "transcript.approved",
            serde_json::json!({"subject_id": "subject-b", "text": "synthetic-b-should-not-leak"}),
        ),
    ]);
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
    assert!(body.contains("synthetic-a"));
    assert!(!body.contains("synthetic-b-should-not-leak"));
    assert!(!body.contains("subject-b"));
}

#[tokio::test]
async fn elder_pairing_cookie_cannot_cross_session_boundary() {
    let app = test_app();
    let researcher = researcher_cookie(&app).await;
    let create_response = request_with_headers(
        &app,
        "POST",
        "/api/v1/sessions/session-a/pairing-codes",
        cookie_headers(&researcher),
        None,
    )
    .await;
    assert_eq!(create_response.status(), StatusCode::OK);
    let body = support::response_json(create_response).await;
    let code = body["pairing_code"].as_str().expect("pairing code");

    let exchange_response = request(
        &app,
        "POST",
        "/api/v1/elder/pairings/exchange",
        Some(serde_json::json!({ "pairing_code": code })),
    )
    .await;
    assert_eq!(exchange_response.status(), StatusCode::OK);
    let elder_cookie = exchange_response
        .headers()
        .get("set-cookie")
        .expect("elder cookie")
        .to_str()
        .expect("cookie string")
        .split(';')
        .next()
        .expect("cookie pair")
        .to_string();

    let other_session = request_with_headers(
        &app,
        "GET",
        "/api/v1/elder/sessions/session-b/status",
        cookie_headers(&elder_cookie),
        None,
    )
    .await;

    assert_eq!(other_session.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn static_fallback_rejects_encoded_path_traversal_before_file_lookup() {
    let response = request(&test_app(), "GET", "/%2e%2e/product.toml", None).await;
    let status = response.status();
    let body = response_text(response).await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(!body.contains("HippoArk"));
}
