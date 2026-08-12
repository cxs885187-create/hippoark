#![allow(dead_code)]

use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, Request, Response, header};
use chrono::{DateTime, Utc};
use hippo_field_server::app::build_router;
use hippo_field_server::auth::{ResearcherCredentials, SessionStore};
use hippo_field_server::state::{
    AgentRuntimePort, AppPorts, AppState, ClockPort, CollectionSessionSummary,
    CommitAudioChunkAck, CommitAudioChunkInput, CreateCollectionSessionInput, EvidenceError,
    EvidencePort, FieldEvent, InMemoryEventBus, LedgerPort, MemoryPort, PolicyPort, ServerConfig,
    StopCollectionInput, SubjectSummary, ToolRegistryPort,
};
use serde_json::Value;
use tower::ServiceExt;

pub fn test_app() -> Router {
    build_router(test_state(Vec::new()))
}

pub fn test_app_with_events(events: Vec<FieldEvent>) -> Router {
    build_router(test_state(events))
}

pub fn test_app_with_pilot_store(data_dir: &std::path::Path) -> Router {
    let config = ServerConfig {
        sse_idle_timeout: Duration::from_millis(5),
        ..ServerConfig::default()
    };
    let pilot_store =
        hippo_field_server::pilot_store::PilotStore::open(data_dir).expect("pilot store");
    let ports = AppPorts {
        ledger: Arc::new(FakeLedger::new(Vec::new())),
        evidence: Arc::new(pilot_store),
        policy: Arc::new(NoopPolicy),
        memory: Arc::new(NoopMemory),
        tool_registry: Arc::new(NoopToolRegistry),
        agent_runtime: Arc::new(NoopAgentRuntime),
        event_bus: Arc::new(InMemoryEventBus::default()),
        clock: Arc::new(TestClock),
    };
    build_router(AppState::new(
        config,
        ports,
        vec![
            ResearcherCredentials::new("researcher-a", "correct horse battery staple")
                .expect("test credential hash"),
        ],
        Arc::new(SessionStore::default()),
    ))
}

fn test_state(events: Vec<FieldEvent>) -> AppState {
    let config = ServerConfig {
        sse_idle_timeout: Duration::from_millis(5),
        ..ServerConfig::default()
    };
    let ports = AppPorts {
        ledger: Arc::new(FakeLedger::new(events.clone())),
        evidence: Arc::new(NoopEvidence),
        policy: Arc::new(NoopPolicy),
        memory: Arc::new(NoopMemory),
        tool_registry: Arc::new(NoopToolRegistry),
        agent_runtime: Arc::new(NoopAgentRuntime),
        event_bus: Arc::new(InMemoryEventBus::new(events)),
        clock: Arc::new(TestClock),
    };
    AppState::new(
        config,
        ports,
        vec![
            ResearcherCredentials::new("researcher-a", "correct horse battery staple")
                .expect("test credential hash"),
        ],
        Arc::new(SessionStore::default()),
    )
}

pub async fn request(app: &Router, method: &str, uri: &str, body: Option<Value>) -> Response<Body> {
    request_with_headers(app, method, uri, HeaderMap::new(), body).await
}

pub async fn request_with_headers(
    app: &Router,
    method: &str,
    uri: &str,
    headers: HeaderMap,
    body: Option<Value>,
) -> Response<Body> {
    let mut builder = Request::builder()
        .method(method.parse::<Method>().expect("valid method"))
        .uri(uri);

    for (name, value) in headers {
        let Some(name) = name else {
            continue;
        };
        builder = builder.header(name, value);
    }

    let request_body = if let Some(value) = body {
        builder = builder.header(header::CONTENT_TYPE, "application/json");
        Body::from(serde_json::to_vec(&value).expect("json body"))
    } else {
        Body::empty()
    };

    app.clone()
        .oneshot(builder.body(request_body).expect("request"))
        .await
        .expect("response")
}

pub async fn get_json(app: Router, uri: &str) -> Value {
    let response = request(&app, "GET", uri, None).await;
    response_json(response).await
}

pub async fn response_json(response: Response<Body>) -> Value {
    let bytes = to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("body bytes");
    serde_json::from_slice(&bytes).expect("json response")
}

pub async fn response_text(response: Response<Body>) -> String {
    let bytes = to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("body bytes");
    String::from_utf8(bytes.to_vec()).expect("utf8 body")
}

pub async fn researcher_cookie(app: &Router) -> String {
    let response = request(
        app,
        "POST",
        "/api/v1/auth/login",
        Some(serde_json::json!({
            "researcher_id": "researcher-a",
            "password": "correct horse battery staple"
        })),
    )
    .await;

    assert_eq!(response.status(), axum::http::StatusCode::OK);
    response
        .headers()
        .get_all("set-cookie")
        .iter()
        .map(|value| value.to_str().expect("cookie header"))
        .find(|value| value.starts_with("hippo_researcher_session="))
        .expect("researcher cookie")
        .split(';')
        .next()
        .expect("cookie pair")
        .to_string()
}

pub async fn elder_cookie_for_session(app: &Router, session_id: &str, subject_id: &str) -> String {
    let researcher = researcher_cookie(app).await;
    let create_response = request_with_headers(
        app,
        "POST",
        &format!("/api/v1/sessions/{session_id}/pairing-codes"),
        cookie_headers(&researcher),
        Some(serde_json::json!({
            "subject_id": subject_id,
            "consent_version": "subject-a-consent-v1",
            "condition_version": "subject-a-condition-v1",
            "launch_mode": "manual_degraded"
        })),
    )
    .await;
    assert_eq!(create_response.status(), axum::http::StatusCode::OK);
    let body = response_json(create_response).await;
    let code = body["pairing_code"].as_str().expect("pairing code");
    let exchange_response = request(
        app,
        "POST",
        "/api/v1/elder/pairings/exchange",
        Some(serde_json::json!({ "pairing_code": code })),
    )
    .await;
    assert_eq!(exchange_response.status(), axum::http::StatusCode::OK);
    exchange_response
        .headers()
        .get("set-cookie")
        .expect("elder cookie")
        .to_str()
        .expect("cookie")
        .split(';')
        .next()
        .expect("cookie pair")
        .to_string()
}

pub async fn multipart_chunk_request(
    app: &Router,
    session_id: &str,
    cookie: &str,
    manifest: serde_json::Value,
    bytes: &[u8],
) -> Response<Body> {
    let boundary = "hippo-test-boundary";
    let body = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"manifest\"\r\n\r\n{}\r\n--{boundary}\r\nContent-Disposition: form-data; name=\"audio\"; filename=\"chunk.webm\"\r\nContent-Type: audio/webm\r\n\r\n",
        manifest
    )
    .into_bytes()
    .into_iter()
    .chain(bytes.iter().copied())
    .chain(format!("\r\n--{boundary}--\r\n").into_bytes())
    .collect::<Vec<_>>();

    let request = Request::builder()
        .method(Method::POST)
        .uri(format!("/api/v1/elder/sessions/{session_id}/chunks"))
        .header(header::COOKIE, cookie)
        .header(
            header::CONTENT_TYPE,
            format!("multipart/form-data; boundary={boundary}"),
        )
        .body(Body::from(body))
        .expect("multipart request");

    app.clone().oneshot(request).await.expect("response")
}

pub fn cookie_headers(cookie: &str) -> HeaderMap {
    let mut headers = HeaderMap::new();
    headers.insert(
        HeaderName::from_static("cookie"),
        HeaderValue::from_str(cookie).expect("cookie header"),
    );
    headers
}

struct FakeLedger {
    subjects: Vec<SubjectSummary>,
    events: Vec<FieldEvent>,
}

impl FakeLedger {
    fn new(events: Vec<FieldEvent>) -> Self {
        Self {
            subjects: vec![SubjectSummary {
                subject_id: "subject-a".to_string(),
                display_code: "SYN-A".to_string(),
            }],
            events,
        }
    }
}

impl LedgerPort for FakeLedger {
    fn list_subjects(&self) -> Vec<SubjectSummary> {
        self.subjects.clone()
    }

    fn replay_events(&self, session_id: &str, last_event_id: Option<u64>) -> Vec<FieldEvent> {
        self.events
            .iter()
            .filter(|event| event.session_id == session_id)
            .filter(|event| last_event_id.is_none_or(|last_id| event.event_seq > last_id))
            .cloned()
            .collect()
    }
}

struct NoopEvidence;

impl EvidencePort for NoopEvidence {
    fn create_collection_session(
        &self,
        _input: CreateCollectionSessionInput,
    ) -> Result<(), EvidenceError> {
        Ok(())
    }

    fn commit_audio_chunk(
        &self,
        _input: CommitAudioChunkInput,
    ) -> Result<CommitAudioChunkAck, EvidenceError> {
        Err(EvidenceError::SessionNotFound)
    }

    fn stop_collection(&self, _input: StopCollectionInput) -> Result<(), EvidenceError> {
        Err(EvidenceError::SessionNotFound)
    }

    fn collection_summary(
        &self,
        _session_id: &str,
    ) -> Result<CollectionSessionSummary, EvidenceError> {
        Err(EvidenceError::SessionNotFound)
    }
}

struct NoopPolicy;
impl PolicyPort for NoopPolicy {}

struct NoopMemory;
impl MemoryPort for NoopMemory {}

struct NoopToolRegistry;
impl ToolRegistryPort for NoopToolRegistry {}

struct NoopAgentRuntime;
impl AgentRuntimePort for NoopAgentRuntime {}

struct TestClock;

impl ClockPort for TestClock {
    fn now(&self) -> DateTime<Utc> {
        Utc::now()
    }
}
