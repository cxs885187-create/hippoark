mod support;

use axum::http::StatusCode;
use hippo_field_server::state::ServerConfig;
use support::{
    cookie_headers, get_json, request, request_with_headers, researcher_cookie, response_json,
    test_app,
};

#[tokio::test]
async fn subject_routes_require_researcher_session() {
    let app = test_app();
    let response = request(&app, "GET", "/api/v1/subjects", None).await;

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn health_does_not_expose_paths_or_provider_secrets() {
    let body = get_json(test_app(), "/api/v1/health").await;

    assert!(body.get("status").is_some());
    assert!(body.get("data_dir").is_none());
    assert!(body.get("api_key").is_none());
    assert!(body.get("provider_secret").is_none());
}

#[tokio::test]
async fn researcher_login_sets_httponly_strict_cookie() {
    let app = test_app();
    let response = request(
        &app,
        "POST",
        "/api/v1/auth/login",
        Some(serde_json::json!({
            "researcher_id": "researcher-a",
            "password": "correct horse battery staple"
        })),
    )
    .await;

    assert_eq!(response.status(), StatusCode::OK);
    let cookie = response
        .headers()
        .get("set-cookie")
        .expect("set-cookie")
        .to_str()
        .expect("cookie string");
    assert!(cookie.contains("HttpOnly"));
    assert!(cookie.contains("SameSite=Strict"));
    assert!(cookie.contains("Path=/"));
}

#[tokio::test]
async fn authenticated_researcher_can_read_subjects() {
    let app = test_app();
    let cookie = researcher_cookie(&app).await;
    let response = request_with_headers(
        &app,
        "GET",
        "/api/v1/subjects",
        cookie_headers(&cookie),
        None,
    )
    .await;

    assert_eq!(response.status(), StatusCode::OK);
}

#[test]
fn server_config_defaults_to_loopback_bind() {
    assert_eq!(ServerConfig::default().bind_addr, "127.0.0.1:3210");
}

#[tokio::test]
async fn pairing_token_cannot_access_researcher_subject_list() {
    let app = test_app();
    let response = request_with_headers(
        &app,
        "GET",
        "/api/v1/subjects",
        cookie_headers("hippo_elder_pairing=pair-session-a"),
        None,
    )
    .await;

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn elder_pairing_code_is_single_use_and_bound_to_one_session() {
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
    let body = response_json(create_response).await;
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

    let replay_exchange = request(
        &app,
        "POST",
        "/api/v1/elder/pairings/exchange",
        Some(serde_json::json!({ "pairing_code": code })),
    )
    .await;
    assert_eq!(replay_exchange.status(), StatusCode::UNAUTHORIZED);

    let own_session = request_with_headers(
        &app,
        "GET",
        "/api/v1/elder/sessions/session-a/status",
        cookie_headers(&elder_cookie),
        None,
    )
    .await;
    assert_eq!(own_session.status(), StatusCode::OK);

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
async fn elder_pairing_cookie_cannot_access_sensitive_researcher_routes() {
    let app = test_app();
    for path in [
        "/api/v1/subjects",
        "/api/v1/memory",
        "/api/v1/exports",
        "/api/v1/recordings/raw-audio",
    ] {
        let response = request_with_headers(
            &app,
            "GET",
            path,
            cookie_headers("hippo_elder_pairing=elder-session-a"),
            None,
        )
        .await;
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED, "{path}");
    }
}
