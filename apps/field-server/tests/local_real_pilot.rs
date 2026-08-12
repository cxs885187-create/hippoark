use std::collections::HashMap;
use std::path::PathBuf;

use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use hippo_field_server::launcher::{LaunchConfigError, LaunchMode, ReleaseLaunchConfig};
use hippo_field_server::pilot_store::PilotStore;
use hippo_field_server::state::{
    CommitAudioChunkInput, CreateCollectionSessionInput, EvidenceError, EvidencePort,
    StopCollectionInput,
};
use support::{
    cookie_headers, elder_cookie_for_session, multipart_chunk_request, request_with_headers,
    response_json, test_app_with_pilot_store,
};

mod support;

#[test]
fn local_real_pilot_mode_is_accepted_from_env_values() {
    let config = ReleaseLaunchConfig::from_env_values(env_map([
        ("HIPPO_FIELD_MODE", "local-real-pilot"),
        ("HIPPO_FIELD_BIND", "127.0.0.1:3210"),
        ("HIPPO_FIELD_DATA_DIR", "C:\\HippoArk\\field-data-test"),
        ("HIPPO_RESEARCHER_ID", "researcher-a"),
        ("HIPPO_RESEARCHER_PASSWORD", "correct horse battery staple"),
    ]))
    .expect("local real pilot config");

    assert_eq!(config.mode, LaunchMode::LocalRealPilot);
    assert_eq!(config.data_dir, PathBuf::from("C:\\HippoArk\\field-data-test"));
    assert!(!config.uses_cloud_database);
}

#[test]
fn local_real_pilot_still_rejects_cloud_database_env() {
    let error = ReleaseLaunchConfig::from_env_values(env_map([
        ("HIPPO_FIELD_MODE", "local-real-pilot"),
        ("DATABASE_URL", "postgres://example.invalid/db"),
    ]))
    .expect_err("cloud database must be forbidden");

    assert_eq!(error, LaunchConfigError::CloudDatabaseForbidden);
}

#[test]
fn unsupported_mode_error_mentions_both_supported_modes() {
    let error = ReleaseLaunchConfig::from_env_values(env_map([("HIPPO_FIELD_MODE", "production")]))
        .expect_err("production mode is not supported by this local launcher");

    assert_eq!(error, LaunchConfigError::UnsupportedMode);
    assert!(error.to_string().contains("synthetic-demo"));
    assert!(error.to_string().contains("local-real-pilot"));
}

#[test]
fn pilot_store_commits_chunk_manifest_and_summary() {
    let temp_dir = tempfile::tempdir().expect("temp dir");
    let store = PilotStore::open(temp_dir.path()).expect("pilot store");
    store
        .create_collection_session(session_input("session-a", "subject-a"))
        .expect("session created");

    let ack = store
        .commit_audio_chunk(chunk_input(
            "session-a",
            "subject-a",
            0,
            b"synthetic audio bytes",
        ))
        .expect("chunk committed");

    assert!(ack.committed);
    assert_eq!(ack.index, 0);
    assert_eq!(
        std::fs::read(
            temp_dir
                .path()
                .join("evidence")
                .join("subjects")
                .join("subject-a")
                .join("sessions")
                .join("session-a")
                .join("raw-audio")
                .join("chunk-000000.webm")
        )
        .expect("chunk file"),
        b"synthetic audio bytes"
    );

    let summary = store.collection_summary("session-a").expect("summary");
    assert_eq!(summary.subject_id, "subject-a");
    assert_eq!(summary.chunk_count, 1);
    assert_eq!(summary.total_bytes, b"synthetic audio bytes".len() as u64);
    assert!(!summary.stopped);
    assert_eq!(summary.mode, "local-real-pilot");
}

#[test]
fn pilot_store_rejects_hash_mismatch_without_writing_chunk() {
    let temp_dir = tempfile::tempdir().expect("temp dir");
    let store = PilotStore::open(temp_dir.path()).expect("pilot store");
    store
        .create_collection_session(session_input("session-a", "subject-a"))
        .expect("session created");

    let mut input = chunk_input("session-a", "subject-a", 0, b"synthetic audio bytes");
    input.client_sha256 = "0".repeat(64);

    let error = store.commit_audio_chunk(input).expect_err("hash mismatch");

    assert_eq!(error, EvidenceError::Sha256Mismatch);
    assert!(
        !temp_dir
            .path()
            .join("evidence/subjects/subject-a/sessions/session-a/raw-audio/chunk-000000.webm")
            .exists()
    );
}

#[test]
fn pilot_store_allows_same_hash_replay_and_rejects_different_hash_conflict() {
    let temp_dir = tempfile::tempdir().expect("temp dir");
    let store = PilotStore::open(temp_dir.path()).expect("pilot store");
    store
        .create_collection_session(session_input("session-a", "subject-a"))
        .expect("session created");

    let first = store
        .commit_audio_chunk(chunk_input("session-a", "subject-a", 0, b"same bytes"))
        .expect("first commit");
    let replay = store
        .commit_audio_chunk(chunk_input("session-a", "subject-a", 0, b"same bytes"))
        .expect("idempotent replay");
    let conflict = store
        .commit_audio_chunk(chunk_input(
            "session-a",
            "subject-a",
            0,
            b"different bytes",
        ))
        .expect_err("different bytes conflict");

    assert_eq!(first.sha256, replay.sha256);
    assert_eq!(conflict, EvidenceError::ChunkConflict);
    assert_eq!(store.collection_summary("session-a").unwrap().chunk_count, 1);
}

#[test]
fn pilot_store_records_stop_idempotently_and_rebuilds_after_restart() {
    let temp_dir = tempfile::tempdir().expect("temp dir");
    {
        let store = PilotStore::open(temp_dir.path()).expect("pilot store");
        store
            .create_collection_session(session_input("session-a", "subject-a"))
            .expect("session created");
        store
            .commit_audio_chunk(chunk_input("session-a", "subject-a", 0, b"bytes"))
            .expect("chunk");
        store
            .stop_collection(stop_input("session-a", "subject-a"))
            .expect("stop");
        store
            .stop_collection(stop_input("session-a", "subject-a"))
            .expect("idempotent stop");
    }

    let reopened = PilotStore::open(temp_dir.path()).expect("reopened pilot store");
    let summary = reopened.collection_summary("session-a").expect("summary");

    assert!(summary.stopped);
    assert_eq!(summary.chunk_count, 1);
    assert!(summary.stop_synced_at.is_some());
    assert!(!summary.needs_manual_reconciliation);
}

#[test]
fn pilot_store_rejects_path_traversal_identifiers() {
    let temp_dir = tempfile::tempdir().expect("temp dir");
    let store = PilotStore::open(temp_dir.path()).expect("pilot store");
    let error = store
        .create_collection_session(session_input("../escape", "subject-a"))
        .expect_err("path traversal rejected");

    assert_eq!(error, EvidenceError::InvalidIdentifier);
}

#[tokio::test]
async fn researcher_create_pairing_code_creates_summary_session() {
    let temp_dir = tempfile::tempdir().expect("temp dir");
    let app = test_app_with_pilot_store(temp_dir.path());
    let researcher = support::researcher_cookie(&app).await;

    let response = request_with_headers(
        &app,
        "POST",
        "/api/v1/sessions/session-a/pairing-codes",
        cookie_headers(&researcher),
        Some(serde_json::json!({
            "subject_id": "subject-a",
            "consent_version": "subject-a-consent-v1",
            "condition_version": "subject-a-condition-v1",
            "launch_mode": "manual_degraded"
        })),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);

    let summary_response = request_with_headers(
        &app,
        "GET",
        "/api/v1/sessions/session-a/summary",
        cookie_headers(&researcher),
        None,
    )
    .await;
    assert_eq!(summary_response.status(), StatusCode::OK);
    let summary = response_json(summary_response).await;
    assert_eq!(summary["subject_id"], "subject-a");
    assert_eq!(summary["chunk_count"], 0);
    assert_eq!(summary["degraded"], true);
}

#[tokio::test]
async fn elder_cookie_can_upload_chunk_and_researcher_can_read_summary() {
    let temp_dir = tempfile::tempdir().expect("temp dir");
    let app = test_app_with_pilot_store(temp_dir.path());
    let elder = elder_cookie_for_session(&app, "session-a", "subject-a").await;
    let bytes = b"synthetic browser audio";
    let manifest = serde_json::json!({
        "createdAt": "2026-08-12T09:30:00.000Z",
        "index": 0,
        "mimeType": "audio/webm",
        "sessionId": "session-a",
        "sha256": sha256_hex(bytes),
        "size": bytes.len(),
        "subjectId": "subject-a"
    });

    let upload = multipart_chunk_request(&app, "session-a", &elder, manifest, bytes).await;
    assert_eq!(upload.status(), StatusCode::OK);
    let ack = response_json(upload).await;
    assert_eq!(ack["committed"], true);
    assert_eq!(ack["index"], 0);
    assert_eq!(ack["sha256"], sha256_hex(bytes));

    let researcher = support::researcher_cookie(&app).await;
    let summary_response = request_with_headers(
        &app,
        "GET",
        "/api/v1/sessions/session-a/summary",
        cookie_headers(&researcher),
        None,
    )
    .await;
    let summary = response_json(summary_response).await;
    assert_eq!(summary["chunk_count"], 1);
    assert_eq!(summary["total_bytes"], bytes.len());
}

#[tokio::test]
async fn chunk_upload_requires_bound_elder_cookie_and_rejects_hash_mismatch() {
    let temp_dir = tempfile::tempdir().expect("temp dir");
    let app = test_app_with_pilot_store(temp_dir.path());
    let elder = elder_cookie_for_session(&app, "session-a", "subject-a").await;
    let bytes = b"synthetic browser audio";

    let no_cookie = multipart_chunk_request(
        &app,
        "session-a",
        "",
        serde_json::json!({
            "createdAt": "2026-08-12T09:30:00.000Z",
            "index": 0,
            "mimeType": "audio/webm",
            "sessionId": "session-a",
            "sha256": sha256_hex(bytes),
            "size": bytes.len(),
            "subjectId": "subject-a"
        }),
        bytes,
    )
    .await;
    assert_eq!(no_cookie.status(), StatusCode::UNAUTHORIZED);

    let mismatch = multipart_chunk_request(
        &app,
        "session-a",
        &elder,
        serde_json::json!({
            "createdAt": "2026-08-12T09:30:00.000Z",
            "index": 0,
            "mimeType": "audio/webm",
            "sessionId": "session-a",
            "sha256": "0".repeat(64),
            "size": bytes.len(),
            "subjectId": "subject-a"
        }),
        bytes,
    )
    .await;
    assert_eq!(mismatch.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn elder_stop_is_idempotent_and_requires_bound_cookie() {
    let temp_dir = tempfile::tempdir().expect("temp dir");
    let app = test_app_with_pilot_store(temp_dir.path());
    let elder = elder_cookie_for_session(&app, "session-a", "subject-a").await;

    let no_cookie = support::request(
        &app,
        "POST",
        "/api/v1/elder/sessions/session-a/stop",
        Some(serde_json::json!({
            "sessionId": "session-a",
            "subjectId": "subject-a",
            "stoppedAt": "2026-08-12T09:40:00.000Z",
            "reason": "elder_requested_stop"
        })),
    )
    .await;
    assert_eq!(no_cookie.status(), StatusCode::UNAUTHORIZED);

    for _ in 0..2 {
        let response = request_with_headers(
            &app,
            "POST",
            "/api/v1/elder/sessions/session-a/stop",
            cookie_headers(&elder),
            Some(serde_json::json!({
                "sessionId": "session-a",
                "subjectId": "subject-a",
                "stoppedAt": "2026-08-12T09:40:00.000Z",
                "reason": "elder_requested_stop"
            })),
        )
        .await;
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
    }
}

fn env_map<const N: usize>(
    values: [(&'static str, &'static str); N],
) -> impl Fn(&str) -> Option<String> {
    let map = values
        .into_iter()
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .collect::<HashMap<_, _>>();
    move |key| map.get(key).cloned()
}

fn session_input(session_id: &str, subject_id: &str) -> CreateCollectionSessionInput {
    CreateCollectionSessionInput {
        session_id: session_id.to_string(),
        subject_id: subject_id.to_string(),
        consent_version: Some("subject-a-consent-v1".to_string()),
        condition_version: Some("subject-a-condition-v1".to_string()),
        launch_mode: "manual_degraded".to_string(),
    }
}

fn chunk_input(
    session_id: &str,
    subject_id: &str,
    index: u64,
    bytes: &[u8],
) -> CommitAudioChunkInput {
    CommitAudioChunkInput {
        session_id: session_id.to_string(),
        subject_id: subject_id.to_string(),
        index,
        created_at: parse_time("2026-08-12T09:30:00Z"),
        mime_type: "audio/webm".to_string(),
        client_sha256: sha256_hex(bytes),
        declared_size: bytes.len() as u64,
        bytes: bytes.to_vec(),
    }
}

fn stop_input(session_id: &str, subject_id: &str) -> StopCollectionInput {
    StopCollectionInput {
        session_id: session_id.to_string(),
        subject_id: subject_id.to_string(),
        stopped_at: parse_time("2026-08-12T09:40:00Z"),
        reason: "elder_requested_stop".to_string(),
    }
}

fn parse_time(value: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(value)
        .expect("timestamp")
        .with_timezone(&Utc)
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(bytes);
    digest
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>()
}
