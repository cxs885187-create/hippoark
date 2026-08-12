# Local Real Pilot Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build the first genuinely usable local elder-language collection mode: no cloud database, no required LLM/ASR, real browser audio chunks saved to local evidence storage, stop events synchronized, and researcher summary visible after restart.

**Architecture:** Keep `synthetic-demo` untouched for competition/soft-copyright demonstration, and add a separate `local-real-pilot` launch path. The new path wires a file-backed `PilotStore` behind the existing Field Server ports, using append-only JSONL manifests and local evidence directories as the authoritative fact source; Memory remains a derived/rebuildable layer and is not used as the primary database. Frontend changes complete the real pairing/upload/summary flow while preserving static-export compatibility.

**Tech Stack:** Rust 1.88, Axum 0.8, Tokio, Serde/JSONL, SHA-256 via `sha2`, temporary test dirs via `tempfile`, Next.js 16 static export, React 19, browser `MediaRecorder`, Node test runner, Playwright with an existing Chrome/Edge executable.

---

## Scope and safety boundary

This plan implements only the first real-use phase:

- `HIPPO_FIELD_MODE=local-real-pilot` can run locally on loopback.
- Researcher can create a real local interview session from the preparation page.
- Elder browser is paired to exactly one session before upload/stop.
- Elder `MediaRecorder` chunks are accepted by the backend, SHA-256 checked, written under the configured local data directory, and recorded in `manifest.jsonl`.
- Stop intent is written as `stop.json` and reflected in researcher summary.
- Researcher live console can read a local collection summary.
- Restart rebuilds summary from local files.
- ASR, LLM provider, automatic L0-L3 Memory creation, family sharing, and cloud database are not implemented in this phase.

Hard safety rules:

- Do not commit real elder audio, transcripts, screenshots, logs, field-data, secrets, `.env`, SQLite files, or generated pilot data.
- Tests may use only synthetic bytes in temporary directories.
- `synthetic-demo` must not read or reference real `field-data`.
- `local-real-pilot` must reject `DATABASE_URL` and `HIPPO_CLOUD_DATABASE_URL`.
- Memory is not the database. Evidence files and manifests are authoritative; Memory can be regenerated later from reviewed evidence.

## File structure

### Backend files

- Modify `Cargo.toml`
  - Add workspace dependency `hex = "0.4.3"` only if using `hex::encode`; otherwise use a local hex encoder.
- Modify `apps/field-server/Cargo.toml`
  - Enable Axum multipart support for this package.
  - Add `sha2.workspace = true`.
  - Add `tempfile.workspace = true` under dev-dependencies if tests use temp dirs directly.
- Modify `apps/field-server/src/lib.rs`
  - Export the new `pilot_store` module.
- Create `apps/field-server/src/pilot_store.rs`
  - Own path safety, local evidence layout, manifest append/replay, idempotent chunk writes, stop writes, and summary rebuild.
- Modify `apps/field-server/src/state.rs`
  - Add concrete data contracts used by the evidence port.
  - Extend `EvidencePort` with real session/chunk/stop/summary methods.
- Modify `apps/field-server/src/error.rs`
  - Add `conflict`, `payload_too_large`, and `internal` constructors with stable JSON error bodies.
- Modify `apps/field-server/src/launcher.rs`
  - Add `LaunchMode::LocalRealPilot`.
  - Parse `HIPPO_FIELD_MODE=local-real-pilot`.
  - Wire `PilotStore` into `AppState`.
  - Preserve `synthetic-demo` wiring.
- Modify `apps/field-server/src/routes/sessions.rs`
  - Accept optional subject metadata when creating pairing code.
  - Record the session in evidence storage.
  - Expose shared `require_elder_session`.
  - Add chunk upload, stop, and summary routes.
- Modify `apps/field-server/src/openapi.rs`
  - Document new request/response schemas and paths.
- Modify `docs/api/field-v1.openapi.json`
  - Regenerate from runtime OpenAPI.
- Modify `apps/field-web/src/lib/generated/field-api.ts`
  - Regenerate from OpenAPI.
- Modify `apps/field-web/src/lib/request.ts`
  - Read backend `message_zh` error bodies so real pairing/upload/summary failures show useful Chinese messages.
- Modify `apps/field-server/tests/support/mod.rs`
  - Add helpers for test state with a temporary `PilotStore`.
  - Add multipart request helper.
- Create `apps/field-server/tests/local_real_pilot.rs`
  - Cover launch config, chunk commit, hash mismatch, idempotence, conflict, stop, summary, restart rebuild, auth boundaries, and path safety.
- Modify `apps/field-server/tests/openapi_contract.rs`
  - Require new paths and schemas.

### Frontend files

- Modify `apps/field-web/src/features/prepare/session-launcher-model.ts`
  - Add `CreatePairingCodeRequest` shape at model boundary if useful.
  - Keep session URLs static-export compatible.
- Modify `apps/field-web/src/features/prepare/session-launcher.tsx`
  - POST `subject_id`, consent version, condition version, and degradation mode to pairing creation.
- Modify `apps/field-web/src/features/prepare/session-launcher.test.ts`
  - Cover pairing creation metadata.
- Create `apps/field-web/src/features/elder/elder-pairing-gate.tsx`
  - Gate recording behind pairing code exchange.
  - Auto-check `/api/v1/elder/sessions/{session_id}/status`.
  - Allow researcher/operator to type the code shown on preparation page.
- Create `apps/field-web/src/features/elder/elder-pairing-gate.test.ts`
  - Unit-test gate state transitions with mocked API functions.
- Modify `apps/field-web/src/features/elder/elder-session-route.tsx`
  - Wrap `ElderSession` in `ElderPairingGate`.
- Modify `apps/field-web/src/features/elder/elder-session.tsx`
  - Use `credentials: "include"` for chunk and stop requests.
  - Surface server error JSON messages consistently.
- Modify `apps/field-web/src/features/elder/elder-session.test.ts`
  - Keep local stop guarantees; add tests for API credentials if extracted into small senders.
- Create `apps/field-web/src/features/live/session-summary.tsx`
  - Fetch and display local real pilot summary.
- Modify `apps/field-web/src/features/live/live-console.tsx`
  - Render `SessionSummaryPanel` beside system health.
  - Preserve demo live state when summary endpoint is unavailable.
- Modify `apps/field-web/src/features/live/live-console.test.ts`
  - Cover summary rendering and unavailable/manual-degraded text.
- Modify `apps/field-web/e2e/field-session.spec.ts`
  - Keep synthetic demo coverage mocked and unchanged.
- Create `apps/field-web/e2e/local-real-pilot-static.spec.ts`
  - Static-export browser test for pairing gate UI without real backend writes.

### Scripts and docs

- Modify `.gitignore`
  - Add `field-data/`, `field-data*/`, `*.webm`, `*.ogg`, `*.m4a`, and `*.mp3` except existing allowed synthetic fixtures.
- Create `scripts/run-local-real-pilot.ps1`
  - Build static web, require or create a local data dir, set safe env vars, start Field Server in `local-real-pilot`.
- Create `docs/operations/local-real-pilot.md`
  - Manual full-function test guide for real microphone collection.
- Modify `scripts/verify-v1.ps1`
  - Keep current gate; add generated OpenAPI drift check when requested.
  - Do not require a real microphone.

## Data contracts

Define these structs in `apps/field-server/src/state.rs` so routes and adapters do not depend on filesystem implementation details:

```rust
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CreateCollectionSessionInput {
    pub session_id: String,
    pub subject_id: String,
    pub consent_version: Option<String>,
    pub condition_version: Option<String>,
    pub launch_mode: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CommitAudioChunkInput {
    pub session_id: String,
    pub subject_id: String,
    pub index: u64,
    pub created_at: DateTime<Utc>,
    pub mime_type: String,
    pub client_sha256: String,
    pub declared_size: u64,
    pub bytes: Vec<u8>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct CommitAudioChunkAck {
    pub committed: bool,
    pub index: u64,
    pub sha256: String,
    pub committed_at: DateTime<Utc>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StopCollectionInput {
    pub session_id: String,
    pub subject_id: String,
    pub stopped_at: DateTime<Utc>,
    pub reason: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct CollectionSessionSummary {
    pub session_id: String,
    pub subject_id: String,
    pub chunk_count: u64,
    pub total_bytes: u64,
    pub last_chunk_at: Option<DateTime<Utc>>,
    pub stopped: bool,
    pub stop_synced_at: Option<DateTime<Utc>>,
    pub mode: String,
    pub degraded: bool,
    pub needs_manual_reconciliation: bool,
}

#[derive(Clone, Debug, Eq, PartialEq, thiserror::Error)]
pub enum EvidenceError {
    #[error("invalid identifier")]
    InvalidIdentifier,
    #[error("session not found")]
    SessionNotFound,
    #[error("sha256 mismatch")]
    Sha256Mismatch,
    #[error("declared size mismatch")]
    SizeMismatch,
    #[error("chunk conflict")]
    ChunkConflict,
    #[error("audio chunk is empty")]
    EmptyChunk,
    #[error("audio chunk is too large")]
    ChunkTooLarge,
    #[error("storage failure: {0}")]
    Storage(String),
}
```

Extend the port:

```rust
pub trait EvidencePort: Send + Sync {
    fn create_collection_session(
        &self,
        input: CreateCollectionSessionInput,
    ) -> Result<(), EvidenceError>;

    fn commit_audio_chunk(
        &self,
        input: CommitAudioChunkInput,
    ) -> Result<CommitAudioChunkAck, EvidenceError>;

    fn stop_collection(&self, input: StopCollectionInput) -> Result<(), EvidenceError>;

    fn collection_summary(
        &self,
        session_id: &str,
    ) -> Result<CollectionSessionSummary, EvidenceError>;
}
```

Update every `NoopEvidence` implementation so `create_collection_session` returns `Ok(())`, while `commit_audio_chunk`, `stop_collection`, and `collection_summary` return `EvidenceError::SessionNotFound`. This preserves the existing `synthetic-demo` pairing-code flow and E2E tests, while still making it impossible for `synthetic-demo` to accept real local audio evidence.

## API contracts

### Create pairing code

```http
POST /api/v1/sessions/{session_id}/pairing-codes
Content-Type: application/json
Cookie: hippo_researcher_session=...
```

Request body:

```json
{
  "subject_id": "subject-a",
  "consent_version": "subject-a-consent-v1",
  "condition_version": "subject-a-condition-v1",
  "launch_mode": "manual_degraded"
}
```

Response:

```json
{
  "pairing_code": "PAIR-OR-UUID"
}
```

Compatibility rule: an empty body remains accepted for existing synthetic tests, but `local-real-pilot` should require `subject_id`. Route implementation can parse `Option<Json<CreatePairingCodeRequest>>`; when absent, derive `subject_id` from the part of `session_id` before the final UTC timestamp if possible, otherwise use `"unknown-subject"`. Frontend must always send explicit metadata.

### Upload chunk

```http
POST /api/v1/elder/sessions/{session_id}/chunks
Content-Type: multipart/form-data
Cookie: hippo_elder_pairing=...
```

Multipart fields:

- `audio`: browser audio blob.
- `manifest`: JSON string.

Manifest:

```json
{
  "createdAt": "2026-08-12T09:30:00.000Z",
  "index": 0,
  "mimeType": "audio/webm;codecs=opus",
  "sessionId": "subject-a-20260812093000",
  "sha256": "64 lowercase hex chars",
  "size": 1280,
  "subjectId": "subject-a"
}
```

Response:

```json
{
  "committed": true,
  "index": 0,
  "sha256": "64 lowercase hex chars",
  "committedAt": "2026-08-12T09:30:02Z"
}
```

Validation:

- Elder cookie must bind to the same `session_id`.
- `manifest.sessionId` must equal the path parameter.
- `manifest.subjectId` must be non-empty and match the session metadata when known.
- `audio` must be present and non-empty.
- Server-computed SHA-256 must equal `manifest.sha256`.
- `manifest.size` must equal the received byte length.
- Max chunk size is 25 MiB for the first pilot.
- Same `session_id + index + sha256` returns idempotent success.
- Same `session_id + index` with a different hash returns HTTP 409.

### Stop

```http
POST /api/v1/elder/sessions/{session_id}/stop
Content-Type: application/json
Cookie: hippo_elder_pairing=...
```

Request:

```json
{
  "sessionId": "subject-a-20260812093000",
  "subjectId": "subject-a",
  "stoppedAt": "2026-08-12T09:40:00.000Z",
  "reason": "elder_requested_stop"
}
```

Response: HTTP 204.

Validation:

- Elder cookie must bind to the same `session_id`.
- Request `sessionId` must equal path parameter.
- `subjectId` must be non-empty and match the session metadata when known.
- Repeated stop with the same or later timestamp remains idempotent success.
- Stop must not restart or require microphone state; frontend already stops locally before server sync.

### Summary

```http
GET /api/v1/sessions/{session_id}/summary
Cookie: hippo_researcher_session=...
```

Response:

```json
{
  "session_id": "subject-a-20260812093000",
  "subject_id": "subject-a",
  "chunk_count": 2,
  "total_bytes": 2560,
  "last_chunk_at": "2026-08-12T09:30:12Z",
  "stopped": true,
  "stop_synced_at": "2026-08-12T09:40:00Z",
  "mode": "local-real-pilot",
  "degraded": true,
  "needs_manual_reconciliation": false
}
```

---

### Task 1: Backend launch mode and dependency wiring

**Files:**

- Modify: `apps/field-server/Cargo.toml`
- Modify: `apps/field-server/src/launcher.rs`
- Modify: `apps/field-server/src/state.rs`
- Modify: `apps/field-server/tests/local_real_pilot.rs`

- [ ] **Step 1: Add failing launch config tests**

Create `apps/field-server/tests/local_real_pilot.rs` with the initial config tests:

```rust
use std::collections::HashMap;
use std::path::PathBuf;

use hippo_field_server::launcher::{LaunchConfigError, LaunchMode, ReleaseLaunchConfig};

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
    let error = ReleaseLaunchConfig::from_env_values(env_map([
        ("HIPPO_FIELD_MODE", "production"),
    ]))
    .expect_err("production mode is not supported by this local launcher");

    assert_eq!(error, LaunchConfigError::UnsupportedMode);
    assert!(error.to_string().contains("synthetic-demo"));
    assert!(error.to_string().contains("local-real-pilot"));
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
```

- [ ] **Step 2: Run tests to verify RED**

Run:

```powershell
cargo test -p hippo-field-server --test local_real_pilot local_real_pilot_mode_is_accepted_from_env_values
```

Expected: compile failure because `LaunchMode::LocalRealPilot` does not exist.

- [ ] **Step 3: Enable backend dependencies**

Change `apps/field-server/Cargo.toml` so Axum multipart, SHA-256, and temp dirs are available:

```toml
[dependencies]
anyhow.workspace = true
argon2.workspace = true
axum = { workspace = true, features = ["multipart"] }
chrono.workspace = true
futures-util.workspace = true
hippo-agent-runtime = { path = "../../crates/hippo-agent-runtime" }
hippo-domain = { path = "../../crates/hippo-domain" }
hippo-tools = { path = "../../crates/hippo-tools" }
serde.workspace = true
serde_json.workspace = true
sha2.workspace = true
thiserror.workspace = true
tokio.workspace = true
uuid.workspace = true

[dev-dependencies]
tempfile.workspace = true
tower.workspace = true
```

- [ ] **Step 4: Add mode parsing without changing state wiring yet**

Modify `apps/field-server/src/launcher.rs`:

```rust
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LaunchMode {
    SyntheticDemo,
    LocalRealPilot,
}
```

Update parsing:

```rust
let mode = match get_value("HIPPO_FIELD_MODE")
    .unwrap_or_else(|| "synthetic-demo".to_string())
    .as_str()
{
    "synthetic-demo" => LaunchMode::SyntheticDemo,
    "local-real-pilot" => LaunchMode::LocalRealPilot,
    _ => return Err(LaunchConfigError::UnsupportedMode),
};
```

Update the error text:

```rust
#[error("HIPPO_FIELD_MODE must be synthetic-demo or local-real-pilot for this release launcher")]
UnsupportedMode,
```

Add a temporary match arm that still uses synthetic wiring:

```rust
pub fn build_release_state(config: &ReleaseLaunchConfig) -> anyhow::Result<AppState> {
    match config.mode {
        LaunchMode::SyntheticDemo => build_synthetic_demo_state(config),
        LaunchMode::LocalRealPilot => build_synthetic_demo_state(config),
    }
}
```

This temporary arm keeps Task 1 green before `PilotStore` exists. Task 3 replaces it.

- [ ] **Step 5: Run launch tests**

Run:

```powershell
cargo test -p hippo-field-server --test local_real_pilot local_real_pilot_mode_is_accepted_from_env_values
cargo test -p hippo-field-server --test local_real_pilot local_real_pilot_still_rejects_cloud_database_env
cargo test -p hippo-field-server --test local_real_pilot unsupported_mode_error_mentions_both_supported_modes
```

Expected: all three tests pass.

- [ ] **Step 6: Commit Task 1**

```powershell
git add apps/field-server/Cargo.toml apps/field-server/src/launcher.rs apps/field-server/tests/local_real_pilot.rs
git commit -m "feat: accept local real pilot launch mode"
```

---

### Task 2: Evidence port contracts and API error mapping

**Files:**

- Modify: `apps/field-server/src/state.rs`
- Modify: `apps/field-server/src/error.rs`
- Modify: `apps/field-server/src/launcher.rs`
- Modify: `apps/field-server/tests/support/mod.rs`

- [ ] **Step 1: Extend state contracts**

Add the structs and `EvidenceError` from the "Data contracts" section to `apps/field-server/src/state.rs` below `FieldEvent`. Then replace the empty evidence trait with:

```rust
pub trait EvidencePort: Send + Sync {
    fn create_collection_session(
        &self,
        input: CreateCollectionSessionInput,
    ) -> Result<(), EvidenceError>;

    fn commit_audio_chunk(
        &self,
        input: CommitAudioChunkInput,
    ) -> Result<CommitAudioChunkAck, EvidenceError>;

    fn stop_collection(&self, input: StopCollectionInput) -> Result<(), EvidenceError>;

    fn collection_summary(
        &self,
        session_id: &str,
    ) -> Result<CollectionSessionSummary, EvidenceError>;
}
```

- [ ] **Step 2: Update `NoopEvidence` implementations**

In `apps/field-server/src/launcher.rs`, replace:

```rust
struct NoopEvidence;
impl EvidencePort for NoopEvidence {}
```

with:

```rust
struct NoopEvidence;

impl EvidencePort for NoopEvidence {
    fn create_collection_session(
        &self,
        _input: crate::state::CreateCollectionSessionInput,
    ) -> Result<(), crate::state::EvidenceError> {
        Ok(())
    }

    fn commit_audio_chunk(
        &self,
        _input: crate::state::CommitAudioChunkInput,
    ) -> Result<crate::state::CommitAudioChunkAck, crate::state::EvidenceError> {
        Err(crate::state::EvidenceError::SessionNotFound)
    }

    fn stop_collection(
        &self,
        _input: crate::state::StopCollectionInput,
    ) -> Result<(), crate::state::EvidenceError> {
        Err(crate::state::EvidenceError::SessionNotFound)
    }

    fn collection_summary(
        &self,
        _session_id: &str,
    ) -> Result<crate::state::CollectionSessionSummary, crate::state::EvidenceError> {
        Err(crate::state::EvidenceError::SessionNotFound)
    }
}
```

Make the equivalent replacement in `apps/field-server/tests/support/mod.rs`, importing the state types there instead of using fully-qualified names if clearer.

- [ ] **Step 3: Add API error constructors**

Modify `apps/field-server/src/error.rs`:

```rust
impl ApiError {
    pub fn conflict(message_zh: &'static str) -> Self {
        Self::new(StatusCode::CONFLICT, "conflict", message_zh, false)
    }

    pub fn payload_too_large(message_zh: &'static str) -> Self {
        Self::new(StatusCode::PAYLOAD_TOO_LARGE, "payload_too_large", message_zh, false)
    }

    pub fn internal(message_zh: &'static str) -> Self {
        Self::new(StatusCode::INTERNAL_SERVER_ERROR, "internal_error", message_zh, true)
    }

    fn new(
        status: StatusCode,
        code: &'static str,
        message_zh: &'static str,
        retryable: bool,
    ) -> Self {
        Self {
            status,
            body: ErrorBody {
                code,
                message_zh,
                request_id: "local-request".to_string(),
                retryable,
                field_errors: Vec::new(),
            },
        }
    }
}
```

Refactor existing `unauthorized` and `bad_request` to call `Self::new`.

- [ ] **Step 4: Run compile check**

Run:

```powershell
cargo test -p hippo-field-server --no-run
```

Expected: compile succeeds. If this fails because a `NoopEvidence` implementation was missed, update that implementation with the same four methods.

- [ ] **Step 5: Commit Task 2**

```powershell
git add apps/field-server/src/state.rs apps/field-server/src/error.rs apps/field-server/src/launcher.rs apps/field-server/tests/support/mod.rs
git commit -m "feat: define local evidence collection port"
```

---

### Task 3: File-backed PilotStore

**Files:**

- Create: `apps/field-server/src/pilot_store.rs`
- Modify: `apps/field-server/src/lib.rs`
- Modify: `apps/field-server/src/launcher.rs`
- Modify: `apps/field-server/tests/local_real_pilot.rs`

- [ ] **Step 1: Add failing PilotStore tests**

Append these tests to `apps/field-server/tests/local_real_pilot.rs`:

```rust
use chrono::{DateTime, Utc};
use hippo_field_server::pilot_store::PilotStore;
use hippo_field_server::state::{
    CommitAudioChunkInput, CreateCollectionSessionInput, EvidenceError, EvidencePort,
    StopCollectionInput,
};

#[test]
fn pilot_store_commits_chunk_manifest_and_summary() {
    let temp_dir = tempfile::tempdir().expect("temp dir");
    let store = PilotStore::open(temp_dir.path()).expect("pilot store");
    store
        .create_collection_session(session_input("session-a", "subject-a"))
        .expect("session created");

    let ack = store
        .commit_audio_chunk(chunk_input("session-a", "subject-a", 0, b"synthetic audio bytes"))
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
    assert!(!temp_dir
        .path()
        .join("evidence/subjects/subject-a/sessions/session-a/raw-audio/chunk-000000.webm")
        .exists());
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
        .commit_audio_chunk(chunk_input("session-a", "subject-a", 0, b"different bytes"))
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
```

- [ ] **Step 2: Run tests to verify RED**

Run:

```powershell
cargo test -p hippo-field-server --test local_real_pilot pilot_store_
```

Expected: compile failure because `pilot_store` module and `PilotStore` do not exist.

- [ ] **Step 3: Export module**

Modify `apps/field-server/src/lib.rs`:

```rust
pub mod pilot_store;
```

- [ ] **Step 4: Implement PilotStore**

Create `apps/field-server/src/pilot_store.rs` with this structure:

```rust
use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::state::{
    CollectionSessionSummary, CommitAudioChunkAck, CommitAudioChunkInput,
    CreateCollectionSessionInput, EvidenceError, EvidencePort, StopCollectionInput,
};

const MAX_CHUNK_BYTES: usize = 25 * 1024 * 1024;

#[derive(Debug)]
pub struct PilotStore {
    root: PathBuf,
    index: RwLock<HashMap<String, SessionIndex>>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
struct SessionMetadata {
    session_id: String,
    subject_id: String,
    consent_version: Option<String>,
    condition_version: Option<String>,
    launch_mode: String,
    created_at: DateTime<Utc>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
struct ChunkManifestRecord {
    session_id: String,
    subject_id: String,
    index: u64,
    created_at: DateTime<Utc>,
    committed_at: DateTime<Utc>,
    mime_type: String,
    size: u64,
    sha256: String,
    relative_path: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
struct StopRecord {
    session_id: String,
    subject_id: String,
    stopped_at: DateTime<Utc>,
    synced_at: DateTime<Utc>,
    reason: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct SessionIndex {
    metadata: SessionMetadata,
    chunks: HashMap<u64, ChunkManifestRecord>,
    stop: Option<StopRecord>,
    needs_manual_reconciliation: bool,
}
```

Implement these methods:

```rust
impl PilotStore {
    pub fn open(root: impl AsRef<Path>) -> Result<Self, EvidenceError> {
        let root = root.as_ref().to_path_buf();
        fs::create_dir_all(root.join("ledger")).map_err(storage_error)?;
        fs::create_dir_all(root.join("evidence").join("subjects")).map_err(storage_error)?;
        fs::create_dir_all(root.join("logs")).map_err(storage_error)?;

        let store = Self {
            root,
            index: RwLock::new(HashMap::new()),
        };
        store.rebuild_index()?;
        Ok(store)
    }

    fn rebuild_index(&self) -> Result<(), EvidenceError> {
        let mut rebuilt = HashMap::new();
        let subjects_root = self.root.join("evidence").join("subjects");
        if !subjects_root.exists() {
            *self.index.write().expect("pilot index lock") = rebuilt;
            return Ok(());
        }

        for subject_entry in fs::read_dir(subjects_root).map_err(storage_error)? {
            let subject_path = subject_entry.map_err(storage_error)?.path();
            if !subject_path.is_dir() {
                continue;
            }
            let sessions_root = subject_path.join("sessions");
            if !sessions_root.exists() {
                continue;
            }
            for session_entry in fs::read_dir(sessions_root).map_err(storage_error)? {
                let session_path = session_entry.map_err(storage_error)?.path();
                if !session_path.is_dir() {
                    continue;
                }
                if let Some(index) = read_session_index(&session_path)? {
                    rebuilt.insert(index.metadata.session_id.clone(), index);
                }
            }
        }

        *self.index.write().expect("pilot index lock") = rebuilt;
        Ok(())
    }
}
```

Implement `EvidencePort for PilotStore`:

```rust
impl EvidencePort for PilotStore {
    fn create_collection_session(
        &self,
        input: CreateCollectionSessionInput,
    ) -> Result<(), EvidenceError> {
        validate_segment(&input.session_id)?;
        validate_segment(&input.subject_id)?;

        let now = Utc::now();
        let metadata = SessionMetadata {
            session_id: input.session_id.clone(),
            subject_id: input.subject_id.clone(),
            consent_version: input.consent_version,
            condition_version: input.condition_version,
            launch_mode: input.launch_mode,
            created_at: now,
        };

        let session_dir = self.session_dir(&metadata.subject_id, &metadata.session_id)?;
        fs::create_dir_all(session_dir.join("raw-audio")).map_err(storage_error)?;
        write_json_pretty(&session_dir.join("session.json"), &metadata)?;
        append_jsonl(
            &self.root.join("ledger").join("pilot-ledger.jsonl"),
            &serde_json::json!({
                "event_type": "session.created",
                "session_id": metadata.session_id,
                "subject_id": metadata.subject_id,
                "occurred_at": now,
            }),
        )?;

        let mut index = self.index.write().expect("pilot index lock");
        index.entry(metadata.session_id.clone()).or_insert(SessionIndex {
            metadata,
            chunks: HashMap::new(),
            stop: None,
            needs_manual_reconciliation: false,
        });
        Ok(())
    }

    fn commit_audio_chunk(
        &self,
        input: CommitAudioChunkInput,
    ) -> Result<CommitAudioChunkAck, EvidenceError> {
        validate_segment(&input.session_id)?;
        validate_segment(&input.subject_id)?;
        if input.bytes.is_empty() {
            return Err(EvidenceError::EmptyChunk);
        }
        if input.bytes.len() > MAX_CHUNK_BYTES {
            return Err(EvidenceError::ChunkTooLarge);
        }
        if input.declared_size != input.bytes.len() as u64 {
            return Err(EvidenceError::SizeMismatch);
        }

        let server_sha256 = sha256_hex(&input.bytes);
        if server_sha256 != input.client_sha256 {
            return Err(EvidenceError::Sha256Mismatch);
        }

        let mut index = self.index.write().expect("pilot index lock");
        let session = index
            .get_mut(&input.session_id)
            .ok_or(EvidenceError::SessionNotFound)?;
        if session.metadata.subject_id != input.subject_id {
            return Err(EvidenceError::InvalidIdentifier);
        }

        if let Some(existing) = session.chunks.get(&input.index) {
            if existing.sha256 == server_sha256 {
                return Ok(CommitAudioChunkAck {
                    committed: true,
                    index: existing.index,
                    sha256: existing.sha256.clone(),
                    committed_at: existing.committed_at,
                });
            }
            return Err(EvidenceError::ChunkConflict);
        }

        let committed_at = Utc::now();
        let relative_path = format!("raw-audio/chunk-{index:06}.webm", index = input.index);
        let session_dir = self.session_dir(&input.subject_id, &input.session_id)?;
        let chunk_path = session_dir.join(&relative_path);
        fs::write(&chunk_path, &input.bytes).map_err(storage_error)?;

        let record = ChunkManifestRecord {
            session_id: input.session_id.clone(),
            subject_id: input.subject_id.clone(),
            index: input.index,
            created_at: input.created_at,
            committed_at,
            mime_type: input.mime_type,
            size: input.bytes.len() as u64,
            sha256: server_sha256.clone(),
            relative_path,
        };
        append_jsonl(&session_dir.join("manifest.jsonl"), &record)?;
        append_jsonl(
            &self.root.join("ledger").join("pilot-ledger.jsonl"),
            &serde_json::json!({
                "event_type": "chunk.committed",
                "session_id": input.session_id,
                "subject_id": input.subject_id,
                "index": input.index,
                "sha256": server_sha256,
                "occurred_at": committed_at,
            }),
        )?;
        session.chunks.insert(record.index, record.clone());

        Ok(CommitAudioChunkAck {
            committed: true,
            index: record.index,
            sha256: record.sha256,
            committed_at,
        })
    }

    fn stop_collection(&self, input: StopCollectionInput) -> Result<(), EvidenceError> {
        validate_segment(&input.session_id)?;
        validate_segment(&input.subject_id)?;

        let mut index = self.index.write().expect("pilot index lock");
        let session = index
            .get_mut(&input.session_id)
            .ok_or(EvidenceError::SessionNotFound)?;
        if session.metadata.subject_id != input.subject_id {
            return Err(EvidenceError::InvalidIdentifier);
        }
        if session.stop.is_some() {
            return Ok(());
        }

        let stop = StopRecord {
            session_id: input.session_id.clone(),
            subject_id: input.subject_id.clone(),
            stopped_at: input.stopped_at,
            synced_at: Utc::now(),
            reason: input.reason,
        };
        let session_dir = self.session_dir(&input.subject_id, &input.session_id)?;
        write_json_pretty(&session_dir.join("stop.json"), &stop)?;
        append_jsonl(
            &self.root.join("ledger").join("pilot-ledger.jsonl"),
            &serde_json::json!({
                "event_type": "session.stopped",
                "session_id": input.session_id,
                "subject_id": input.subject_id,
                "occurred_at": stop.synced_at,
            }),
        )?;
        session.stop = Some(stop);
        Ok(())
    }

    fn collection_summary(
        &self,
        session_id: &str,
    ) -> Result<CollectionSessionSummary, EvidenceError> {
        validate_segment(session_id)?;
        let index = self.index.read().expect("pilot index lock");
        let session = index.get(session_id).ok_or(EvidenceError::SessionNotFound)?;
        Ok(summary_from_index(session))
    }
}
```

Implement helper functions in the same file:

```rust
fn validate_segment(value: &str) -> Result<(), EvidenceError> {
    let trimmed = value.trim();
    if trimmed.is_empty()
        || trimmed != value
        || trimmed == "."
        || trimmed == ".."
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains(':')
        || trimmed.contains('\0')
        || !trimmed
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
    {
        return Err(EvidenceError::InvalidIdentifier);
    }
    Ok(())
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>()
}

fn storage_error(error: std::io::Error) -> EvidenceError {
    EvidenceError::Storage(error.to_string())
}

fn write_json_pretty<T: Serialize>(path: &Path, value: &T) -> Result<(), EvidenceError> {
    let bytes = serde_json::to_vec_pretty(value)
        .map_err(|error| EvidenceError::Storage(error.to_string()))?;
    fs::write(path, bytes).map_err(storage_error)
}

fn append_jsonl<T: Serialize>(path: &Path, value: &T) -> Result<(), EvidenceError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(storage_error)?;
    }
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(storage_error)?;
    serde_json::to_writer(&mut file, value)
        .map_err(|error| EvidenceError::Storage(error.to_string()))?;
    file.write_all(b"\n").map_err(storage_error)?;
    Ok(())
}
```

Also implement:

```rust
impl PilotStore {
    fn session_dir(&self, subject_id: &str, session_id: &str) -> Result<PathBuf, EvidenceError> {
        validate_segment(subject_id)?;
        validate_segment(session_id)?;
        Ok(self
            .root
            .join("evidence")
            .join("subjects")
            .join(subject_id)
            .join("sessions")
            .join(session_id))
    }
}

fn read_session_index(session_path: &Path) -> Result<Option<SessionIndex>, EvidenceError> {
    let metadata_path = session_path.join("session.json");
    if !metadata_path.exists() {
        return Ok(None);
    }
    let metadata: SessionMetadata = read_json(&metadata_path)?;
    let mut chunks = HashMap::new();
    let mut needs_manual_reconciliation = false;
    let manifest_path = session_path.join("manifest.jsonl");
    if manifest_path.exists() {
        let content = fs::read_to_string(&manifest_path).map_err(storage_error)?;
        for line in content.lines().filter(|line| !line.trim().is_empty()) {
            let record: ChunkManifestRecord =
                serde_json::from_str(line).map_err(|error| EvidenceError::Storage(error.to_string()))?;
            if !session_path.join(&record.relative_path).exists() {
                needs_manual_reconciliation = true;
            }
            chunks.insert(record.index, record);
        }
    }
    let stop = if session_path.join("stop.json").exists() {
        Some(read_json(&session_path.join("stop.json"))?)
    } else {
        None
    };
    Ok(Some(SessionIndex {
        metadata,
        chunks,
        stop,
        needs_manual_reconciliation,
    }))
}

fn read_json<T: for<'de> Deserialize<'de>>(path: &Path) -> Result<T, EvidenceError> {
    let content = fs::read_to_string(path).map_err(storage_error)?;
    serde_json::from_str(&content).map_err(|error| EvidenceError::Storage(error.to_string()))
}

fn summary_from_index(session: &SessionIndex) -> CollectionSessionSummary {
    let chunk_count = session.chunks.len() as u64;
    let total_bytes = session.chunks.values().map(|chunk| chunk.size).sum();
    let last_chunk_at = session
        .chunks
        .values()
        .map(|chunk| chunk.committed_at)
        .max();
    CollectionSessionSummary {
        session_id: session.metadata.session_id.clone(),
        subject_id: session.metadata.subject_id.clone(),
        chunk_count,
        total_bytes,
        last_chunk_at,
        stopped: session.stop.is_some(),
        stop_synced_at: session.stop.as_ref().map(|stop| stop.synced_at),
        mode: "local-real-pilot".to_string(),
        degraded: session.metadata.launch_mode == "manual_degraded",
        needs_manual_reconciliation: session.needs_manual_reconciliation,
    }
}
```

- [ ] **Step 5: Wire local real pilot state**

Modify `apps/field-server/src/launcher.rs`:

```rust
use crate::pilot_store::PilotStore;
```

Change `build_release_state`:

```rust
pub fn build_release_state(config: &ReleaseLaunchConfig) -> anyhow::Result<AppState> {
    match config.mode {
        LaunchMode::SyntheticDemo => build_synthetic_demo_state(config),
        LaunchMode::LocalRealPilot => build_local_real_pilot_state(config),
    }
}
```

Add:

```rust
fn build_local_real_pilot_state(config: &ReleaseLaunchConfig) -> anyhow::Result<AppState> {
    let pilot_store = Arc::new(PilotStore::open(&config.data_dir)?);
    let ports = AppPorts {
        ledger: Arc::new(EmptyLedger),
        evidence: pilot_store,
        policy: Arc::new(NoopPolicy),
        memory: Arc::new(NoopMemory),
        tool_registry: Arc::new(NoopToolRegistry),
        agent_runtime: Arc::new(NoopAgentRuntime),
        event_bus: Arc::new(InMemoryEventBus::default()),
        clock: Arc::new(SystemClock),
    };
    let credentials = vec![
        ResearcherCredentials::new(&config.researcher_id, &config.researcher_password)
            .context("failed to create researcher credential")?,
    ];
    Ok(AppState::new(
        ServerConfig {
            bind_addr: config.bind_addr.clone(),
            ..ServerConfig::default()
        },
        ports,
        credentials,
        Arc::new(SessionStore::default()),
    ))
}

struct EmptyLedger;

impl LedgerPort for EmptyLedger {
    fn list_subjects(&self) -> Vec<SubjectSummary> {
        Vec::new()
    }

    fn replay_events(&self, _session_id: &str, _last_event_id: Option<u64>) -> Vec<FieldEvent> {
        Vec::new()
    }
}
```

- [ ] **Step 6: Run PilotStore tests**

Run:

```powershell
cargo test -p hippo-field-server --test local_real_pilot pilot_store_
```

Expected: all PilotStore tests pass.

- [ ] **Step 7: Commit Task 3**

```powershell
git add apps/field-server/src/lib.rs apps/field-server/src/pilot_store.rs apps/field-server/src/launcher.rs apps/field-server/tests/local_real_pilot.rs
git commit -m "feat: persist local pilot evidence files"
```

---

### Task 4: Backend session, chunk, stop, and summary routes

**Files:**

- Modify: `apps/field-server/src/routes/sessions.rs`
- Modify: `apps/field-server/tests/support/mod.rs`
- Modify: `apps/field-server/tests/local_real_pilot.rs`
- Modify: `apps/field-server/src/error.rs`

- [ ] **Step 1: Add API test helpers**

In `apps/field-server/tests/support/mod.rs`, add a `test_app_with_pilot_store` helper:

```rust
pub fn test_app_with_pilot_store(data_dir: &std::path::Path) -> Router {
    let config = ServerConfig {
        sse_idle_timeout: Duration::from_millis(5),
        ..ServerConfig::default()
    };
    let pilot_store = hippo_field_server::pilot_store::PilotStore::open(data_dir)
        .expect("pilot store");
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
```

Add an elder pairing helper:

```rust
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
```

Add multipart helper:

```rust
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

    let mut headers = cookie_headers(cookie);
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(&format!("multipart/form-data; boundary={boundary}")).unwrap(),
    );

    let request = Request::builder()
        .method(Method::POST)
        .uri(format!("/api/v1/elder/sessions/{session_id}/chunks"))
        .header(header::COOKIE, cookie)
        .header(header::CONTENT_TYPE, format!("multipart/form-data; boundary={boundary}"))
        .body(Body::from(body))
        .expect("multipart request");

    app.clone().oneshot(request).await.expect("response")
}
```

If Rust reports unused local `headers`, remove it and keep the direct request builder headers.

- [ ] **Step 2: Add failing route tests**

Append to `apps/field-server/tests/local_real_pilot.rs`:

```rust
use axum::http::StatusCode;
use support::{
    cookie_headers, elder_cookie_for_session, multipart_chunk_request, request_with_headers,
    response_json, test_app_with_pilot_store,
};

mod support;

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
```

Ensure the file has only one `mod support;` at top. Move imports accordingly.

- [ ] **Step 3: Run route tests to verify RED**

Run:

```powershell
cargo test -p hippo-field-server --test local_real_pilot researcher_create_pairing_code_creates_summary_session
```

Expected: 404 for summary or route missing compile failure.

- [ ] **Step 4: Implement route DTOs and shared auth**

Modify `apps/field-server/src/routes/sessions.rs`:

```rust
use axum::extract::{Multipart, Path, State};
use chrono::{DateTime, Utc};
use crate::state::{
    CommitAudioChunkInput, CreateCollectionSessionInput, EvidenceError, StopCollectionInput,
};
```

Change `require_elder_session` visibility:

```rust
pub(crate) fn require_elder_session(
    state: &AppState,
    headers: &HeaderMap,
    session_id: &str,
) -> Result<(), ApiError> {
    ...
}
```

Add DTOs:

```rust
#[derive(Deserialize)]
struct CreatePairingCodeRequest {
    subject_id: Option<String>,
    consent_version: Option<String>,
    condition_version: Option<String>,
    launch_mode: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ChunkManifestRequest {
    created_at: DateTime<Utc>,
    index: u64,
    mime_type: String,
    session_id: String,
    sha256: String,
    size: u64,
    subject_id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct StopCollectionRequest {
    session_id: String,
    subject_id: String,
    stopped_at: DateTime<Utc>,
    reason: String,
}
```

Change `create_pairing_code` signature to accept optional JSON:

```rust
async fn create_pairing_code(
    State(state): State<AppState>,
    Path(session_id): Path<String>,
    headers: HeaderMap,
    body: Option<Json<CreatePairingCodeRequest>>,
) -> Result<Json<PairingCodeResponse>, ApiError> {
    require_researcher(&state, &headers)?;
    let request = body.map(|Json(value)| value);
    let subject_id = request
        .as_ref()
        .and_then(|value| value.subject_id.clone())
        .unwrap_or_else(|| infer_subject_id(&session_id));
    state
        .evidence
        .create_collection_session(CreateCollectionSessionInput {
            session_id: session_id.clone(),
            subject_id,
            consent_version: request.as_ref().and_then(|value| value.consent_version.clone()),
            condition_version: request.as_ref().and_then(|value| value.condition_version.clone()),
            launch_mode: request
                .as_ref()
                .and_then(|value| value.launch_mode.clone())
                .unwrap_or_else(|| "ready".to_string()),
        })
        .map_err(map_evidence_error)?;
    Ok(Json(PairingCodeResponse {
        pairing_code: state.sessions.create_pairing_code(session_id),
    }))
}
```

Add routes:

```rust
.route(
    "/api/v1/elder/sessions/{session_id}/chunks",
    post(upload_elder_chunk),
)
.route(
    "/api/v1/elder/sessions/{session_id}/stop",
    post(stop_elder_session),
)
.route(
    "/api/v1/sessions/{session_id}/summary",
    get(session_summary),
)
```

Implement handlers:

```rust
async fn upload_elder_chunk(
    State(state): State<AppState>,
    Path(session_id): Path<String>,
    headers: HeaderMap,
    mut multipart: Multipart,
) -> Result<Json<crate::state::CommitAudioChunkAck>, ApiError> {
    require_elder_session(&state, &headers, &session_id)?;

    let mut manifest: Option<ChunkManifestRequest> = None;
    let mut audio: Option<Vec<u8>> = None;

    while let Some(field) = multipart.next_field().await.map_err(|_| {
        ApiError::bad_request("录音分块格式无效")
    })? {
        let name = field.name().unwrap_or_default().to_string();
        if name == "manifest" {
            let text = field.text().await.map_err(|_| ApiError::bad_request("录音清单格式无效"))?;
            manifest = Some(
                serde_json::from_str(&text).map_err(|_| ApiError::bad_request("录音清单 JSON 无效"))?,
            );
        } else if name == "audio" {
            let bytes = field.bytes().await.map_err(|_| ApiError::bad_request("录音内容读取失败"))?;
            audio = Some(bytes.to_vec());
        }
    }

    let manifest = manifest.ok_or_else(|| ApiError::bad_request("缺少录音清单"))?;
    let bytes = audio.ok_or_else(|| ApiError::bad_request("缺少录音内容"))?;
    if manifest.session_id != session_id {
        return Err(ApiError::bad_request("录音清单与会话不一致"));
    }

    let ack = state
        .evidence
        .commit_audio_chunk(CommitAudioChunkInput {
            session_id,
            subject_id: manifest.subject_id,
            index: manifest.index,
            created_at: manifest.created_at,
            mime_type: manifest.mime_type,
            client_sha256: manifest.sha256,
            declared_size: manifest.size,
            bytes,
        })
        .map_err(map_evidence_error)?;

    Ok(Json(ack))
}

async fn stop_elder_session(
    State(state): State<AppState>,
    Path(session_id): Path<String>,
    headers: HeaderMap,
    Json(request): Json<StopCollectionRequest>,
) -> Result<axum::http::StatusCode, ApiError> {
    require_elder_session(&state, &headers, &session_id)?;
    if request.session_id != session_id {
        return Err(ApiError::bad_request("停止事件与会话不一致"));
    }
    state
        .evidence
        .stop_collection(StopCollectionInput {
            session_id,
            subject_id: request.subject_id,
            stopped_at: request.stopped_at,
            reason: request.reason,
        })
        .map_err(map_evidence_error)?;
    Ok(axum::http::StatusCode::NO_CONTENT)
}

async fn session_summary(
    State(state): State<AppState>,
    Path(session_id): Path<String>,
    headers: HeaderMap,
) -> Result<Json<crate::state::CollectionSessionSummary>, ApiError> {
    require_researcher(&state, &headers)?;
    let summary = state
        .evidence
        .collection_summary(&session_id)
        .map_err(map_evidence_error)?;
    Ok(Json(summary))
}
```

Add mapping:

```rust
fn map_evidence_error(error: EvidenceError) -> ApiError {
    match error {
        EvidenceError::InvalidIdentifier
        | EvidenceError::Sha256Mismatch
        | EvidenceError::SizeMismatch
        | EvidenceError::EmptyChunk
        | EvidenceError::SessionNotFound => ApiError::bad_request("采集证据请求无效"),
        EvidenceError::ChunkTooLarge => ApiError::payload_too_large("录音分块过大"),
        EvidenceError::ChunkConflict => ApiError::conflict("录音分块与已提交记录冲突"),
        EvidenceError::Storage(_) => ApiError::internal("本地证据存储失败"),
    }
}

fn infer_subject_id(session_id: &str) -> String {
    session_id
        .rsplit_once('-')
        .map(|(prefix, _)| prefix)
        .filter(|prefix| !prefix.trim().is_empty())
        .unwrap_or("unknown-subject")
        .to_string()
}
```

- [ ] **Step 5: Run route tests**

Run:

```powershell
cargo test -p hippo-field-server --test local_real_pilot
```

Expected: all local real pilot tests pass.

- [ ] **Step 6: Run security regression tests**

Run:

```powershell
cargo test -p hippo-field-server --test api_security
cargo test -p hippo-field-server --test cross_subject_security
```

Expected: existing researcher/elder boundaries remain green.

- [ ] **Step 7: Commit Task 4**

```powershell
git add apps/field-server/src/routes/sessions.rs apps/field-server/src/error.rs apps/field-server/tests/support/mod.rs apps/field-server/tests/local_real_pilot.rs
git commit -m "feat: accept local pilot chunks and stop events"
```

---

### Task 5: OpenAPI and generated client update

**Files:**

- Modify: `apps/field-server/src/openapi.rs`
- Modify: `apps/field-server/tests/openapi_contract.rs`
- Modify: `docs/api/field-v1.openapi.json`
- Modify: `apps/field-web/src/lib/generated/field-api.ts`

- [ ] **Step 1: Add failing OpenAPI assertions**

Modify `apps/field-server/tests/openapi_contract.rs`:

```rust
#[test]
fn openapi_documents_local_real_pilot_collection_paths() {
    let document: serde_json::Value =
        serde_json::from_str(&hippo_field_server::openapi::document_json()).expect("OpenAPI JSON");
    let paths = document
        .get("paths")
        .and_then(serde_json::Value::as_object)
        .expect("paths object");

    for path in [
        "/api/v1/elder/sessions/{session_id}/chunks",
        "/api/v1/elder/sessions/{session_id}/stop",
        "/api/v1/sessions/{session_id}/summary",
    ] {
        assert!(paths.contains_key(path), "missing path {path}");
    }

    for schema in [
        "CreatePairingCodeRequest",
        "ChunkManifestRequest",
        "CommitAudioChunkAck",
        "StopCollectionRequest",
        "CollectionSessionSummary",
    ] {
        assert!(
            document.pointer(&format!("/components/schemas/{schema}")).is_some(),
            "missing schema {schema}"
        );
    }
}
```

- [ ] **Step 2: Run OpenAPI test to verify RED**

Run:

```powershell
cargo test -p hippo-field-server --test openapi_contract openapi_documents_local_real_pilot_collection_paths
```

Expected: missing paths and schemas.

- [ ] **Step 3: Update `openapi.rs` paths**

In `apps/field-server/src/openapi.rs`, update the pairing-code path to include `requestBody`:

```rust
"/api/v1/sessions/{session_id}/pairing-codes": {
    "post": {
        "operationId": "createElderPairingCode",
        "summary": "Create a single-use elder pairing code for one local collection session",
        "security": [{ "ResearcherCookie": [] }],
        "parameters": [session_id_parameter()],
        "requestBody": {
            "required": false,
            "content": {
                "application/json": {
                    "schema": schema_ref("CreatePairingCodeRequest")
                }
            }
        },
        "responses": {
            "200": json_response_ref("PairingCodeResponse"),
            "400": error_response(),
            "401": error_response(),
            "500": error_response()
        }
    }
}
```

Add:

```rust
"/api/v1/elder/sessions/{session_id}/chunks": {
    "post": {
        "operationId": "uploadElderAudioChunk",
        "summary": "Commit one elder browser recording chunk to local evidence storage",
        "security": [{ "ElderPairingCookie": [] }],
        "parameters": [session_id_parameter()],
        "requestBody": {
            "required": true,
            "content": {
                "multipart/form-data": {
                    "schema": object_schema(
                        [
                            ("manifest", schema_ref("ChunkManifestRequest")),
                            ("audio", json!({ "type": "string", "format": "binary" }))
                        ],
                        ["manifest", "audio"]
                    )
                }
            }
        },
        "responses": {
            "200": json_response_ref("CommitAudioChunkAck"),
            "400": error_response(),
            "401": error_response(),
            "409": error_response(),
            "413": error_response(),
            "500": error_response()
        }
    }
},
"/api/v1/elder/sessions/{session_id}/stop": {
    "post": {
        "operationId": "stopElderCollection",
        "summary": "Synchronize a locally applied elder stop event",
        "security": [{ "ElderPairingCookie": [] }],
        "parameters": [session_id_parameter()],
        "requestBody": json_request_ref("StopCollectionRequest"),
        "responses": {
            "204": { "description": "Stop synchronized" },
            "400": error_response(),
            "401": error_response(),
            "500": error_response()
        }
    }
},
"/api/v1/sessions/{session_id}/summary": {
    "get": {
        "operationId": "getCollectionSessionSummary",
        "summary": "Read local collection evidence summary for one session",
        "security": [{ "ResearcherCookie": [] }],
        "parameters": [session_id_parameter()],
        "responses": {
            "200": json_response_ref("CollectionSessionSummary"),
            "400": error_response(),
            "401": error_response(),
            "500": error_response()
        }
    }
}
```

- [ ] **Step 4: Add schemas**

In `schemas()`, add:

```rust
"CreatePairingCodeRequest": object_schema(
    [
        ("subject_id", string_schema()),
        ("consent_version", string_schema()),
        ("condition_version", string_schema()),
        ("launch_mode", string_schema())
    ],
    ["subject_id"]
),
"ChunkManifestRequest": object_schema(
    [
        ("createdAt", json!({ "type": "string", "format": "date-time" })),
        ("index", json!({ "type": "integer", "minimum": 0 })),
        ("mimeType", string_schema()),
        ("sessionId", string_schema()),
        ("sha256", string_schema()),
        ("size", json!({ "type": "integer", "minimum": 1 })),
        ("subjectId", string_schema())
    ],
    ["createdAt", "index", "mimeType", "sessionId", "sha256", "size", "subjectId"]
),
"CommitAudioChunkAck": object_schema(
    [
        ("committed", boolean_schema()),
        ("index", json!({ "type": "integer", "minimum": 0 })),
        ("sha256", string_schema()),
        ("committedAt", json!({ "type": "string", "format": "date-time" }))
    ],
    ["committed", "index", "sha256", "committedAt"]
),
"StopCollectionRequest": object_schema(
    [
        ("sessionId", string_schema()),
        ("subjectId", string_schema()),
        ("stoppedAt", json!({ "type": "string", "format": "date-time" })),
        ("reason", string_schema())
    ],
    ["sessionId", "subjectId", "stoppedAt", "reason"]
),
"CollectionSessionSummary": object_schema(
    [
        ("session_id", string_schema()),
        ("subject_id", string_schema()),
        ("chunk_count", json!({ "type": "integer", "minimum": 0 })),
        ("total_bytes", json!({ "type": "integer", "minimum": 0 })),
        ("last_chunk_at", json!({ "type": ["string", "null"], "format": "date-time" })),
        ("stopped", boolean_schema()),
        ("stop_synced_at", json!({ "type": ["string", "null"], "format": "date-time" })),
        ("mode", string_schema()),
        ("degraded", boolean_schema()),
        ("needs_manual_reconciliation", boolean_schema())
    ],
    [
        "session_id",
        "subject_id",
        "chunk_count",
        "total_bytes",
        "last_chunk_at",
        "stopped",
        "stop_synced_at",
        "mode",
        "degraded",
        "needs_manual_reconciliation"
    ]
),
```

- [ ] **Step 5: Regenerate OpenAPI artifacts**

Run:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\generate-api.ps1
```

Expected:

- `docs/api/field-v1.openapi.json` updated.
- `apps/field-web/src/lib/generated/field-api.ts` updated.

- [ ] **Step 6: Run OpenAPI tests**

Run:

```powershell
cargo test -p hippo-field-server --test openapi_contract
```

Expected: committed OpenAPI matches runtime schema and new paths are documented.

- [ ] **Step 7: Commit Task 5**

```powershell
git add apps/field-server/src/openapi.rs apps/field-server/tests/openapi_contract.rs docs/api/field-v1.openapi.json apps/field-web/src/lib/generated/field-api.ts
git commit -m "docs: document local pilot collection api"
```

---

### Task 6: Frontend pairing gate and real request credentials

**Files:**

- Modify: `apps/field-web/src/features/prepare/session-launcher-model.ts`
- Modify: `apps/field-web/src/features/prepare/session-launcher.tsx`
- Modify: `apps/field-web/src/features/prepare/session-launcher.test.ts`
- Modify: `apps/field-web/src/lib/request.ts`
- Create: `apps/field-web/src/features/elder/elder-pairing-gate.tsx`
- Create: `apps/field-web/src/features/elder/elder-pairing-gate.test.ts`
- Modify: `apps/field-web/src/features/elder/elder-session-route.tsx`
- Modify: `apps/field-web/src/features/elder/elder-session.tsx`

- [ ] **Step 1: Add frontend model expectation for metadata**

Modify `apps/field-web/src/features/prepare/session-launcher-model.ts`:

```ts
export type CreatePairingCodeRequest = {
  condition_version: string;
  consent_version: string;
  launch_mode: LaunchMode;
  subject_id: string;
};

export type SessionLaunchPlan = {
  pairingCodePath: string;
  pairingRequest: CreatePairingCodeRequest;
  elderUrl: string;
  liveUrl: string;
  sessionId: string;
};
```

In `buildSessionLaunchPlan`, return:

```ts
pairingRequest: {
  condition_version: condition.conditionVersion,
  consent_version: consentConfirmation.consentVersion,
  launch_mode: "ready",
  subject_id: subjectId,
},
```

Then update `SessionLauncher` to override `launch_mode` with `result.mode` when posting:

```ts
body: JSON.stringify({ ...plan.pairingRequest, launch_mode: result.mode }),
```

- [ ] **Step 2: Update session-launcher test**

Change the existing "builds a launch plan" assertion:

```ts
assert.deepEqual(plan.pairingRequest, {
  condition_version: "subject-a-condition-v1",
  consent_version: "subject-a-consent-v1",
  launch_mode: "ready",
  subject_id: "subject-a",
});
```

- [ ] **Step 3: Run frontend unit test to verify RED/GREEN locally**

Run:

```powershell
npm --prefix apps/field-web test -- src/features/prepare/session-launcher.test.ts
```

Expected after implementation: pass.

- [ ] **Step 4: Parse backend Chinese error bodies**

Modify `apps/field-web/src/lib/request.ts`:

```ts
async function readErrorMessage(response: Response): Promise<string> {
  const contentType = response.headers.get("content-type") ?? "";
  if (contentType.includes("application/json")) {
    const data = (await response.json()) as { detail?: string; error?: string; message_zh?: string };
    return data.message_zh ?? data.detail ?? data.error ?? "请求失败";
  }

  const text = await response.text();
  return text || "请求失败";
}
```

- [ ] **Step 5: Create pairing gate model/component**

Create `apps/field-web/src/features/elder/elder-pairing-gate.tsx`:

```tsx
"use client";

import { FormEvent, ReactNode, useEffect, useState } from "react";

import { fieldRequest } from "@/lib/request";

export type ElderPairingGateApi = {
  exchangePairingCode(pairingCode: string): Promise<void>;
  readStatus(sessionId: string): Promise<{ paired: boolean; session_id: string }>;
};

export function ElderPairingGate({
  api = createFieldPairingApi(),
  children,
  sessionId,
}: {
  api?: ElderPairingGateApi;
  children: ReactNode;
  sessionId: string;
}) {
  const [status, setStatus] = useState<"checking" | "paired" | "needs_code" | "submitting">("checking");
  const [pairingCode, setPairingCode] = useState("");
  const [message, setMessage] = useState("正在检查老人端配对状态");

  useEffect(() => {
    let cancelled = false;
    void api
      .readStatus(sessionId)
      .then((result) => {
        if (cancelled) return;
        if (result.paired && result.session_id === sessionId) {
          setStatus("paired");
          setMessage("老人端已配对");
        } else {
          setStatus("needs_code");
          setMessage("请输入研究员端显示的配对码");
        }
      })
      .catch(() => {
        if (cancelled) return;
        setStatus("needs_code");
        setMessage("请输入研究员端显示的配对码");
      });
    return () => {
      cancelled = true;
    };
  }, [api, sessionId]);

  async function submitPairing(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!pairingCode.trim() || status === "submitting") return;
    setStatus("submitting");
    setMessage("正在配对老人端");
    try {
      await api.exchangePairingCode(pairingCode.trim());
      setStatus("paired");
      setMessage("老人端已配对");
    } catch (error) {
      setStatus("needs_code");
      setMessage(error instanceof Error ? error.message : "配对失败，请核对配对码");
    }
  }

  if (status === "paired") {
    return <>{children}</>;
  }

  return (
    <main className="mx-auto grid max-w-3xl gap-5 px-5 py-8 md:px-8 md:py-14">
      <section className="rounded-3xl border border-[var(--line)] bg-[var(--panel)] p-6 shadow-sm md:p-8">
        <p className="font-data text-xs tracking-[0.18em] text-[var(--accent)]">ELDER PAIRING</p>
        <h1 className="mt-3 text-4xl font-black tracking-[-0.05em]">连接访谈会话</h1>
        <p className="mt-4 text-lg leading-8 text-[var(--muted)]">{message}</p>
        <form className="mt-6 grid gap-4" onSubmit={(event) => void submitPairing(event)}>
          <label className="grid gap-2 text-sm font-semibold">
            老人端配对码
            <input
              aria-label="老人端配对码"
              className="rounded-2xl border border-[var(--line)] bg-white px-4 py-3 text-lg"
              disabled={status === "checking" || status === "submitting"}
              onChange={(event) => setPairingCode(event.target.value)}
              value={pairingCode}
            />
          </label>
          <button
            className="rounded-full bg-[var(--accent)] px-5 py-3 text-sm font-semibold text-white disabled:cursor-not-allowed disabled:opacity-50"
            disabled={status === "checking" || status === "submitting" || !pairingCode.trim()}
            type="submit"
          >
            {status === "submitting" ? "正在配对" : "确认配对"}
          </button>
        </form>
      </section>
    </main>
  );
}

function createFieldPairingApi(): ElderPairingGateApi {
  return {
    exchangePairingCode(pairingCode) {
      return fieldRequest<void>("/api/v1/elder/pairings/exchange", {
        body: JSON.stringify({ pairing_code: pairingCode }),
        method: "POST",
      });
    },
    readStatus(sessionId) {
      return fieldRequest(`/api/v1/elder/sessions/${encodeURIComponent(sessionId)}/status`);
    },
  };
}
```

- [ ] **Step 6: Add pairing gate tests**

Create `apps/field-web/src/features/elder/elder-pairing-gate.test.ts` with component-level logic only if the current Node runner can render React. If it cannot, extract a small model instead:

Create `apps/field-web/src/features/elder/elder-pairing-gate-model.ts`:

```ts
export type PairingGateStatus = "checking" | "paired" | "needs_code" | "submitting";

export function pairingMessage(status: PairingGateStatus) {
  switch (status) {
    case "checking":
      return "正在检查老人端配对状态";
    case "paired":
      return "老人端已配对";
    case "submitting":
      return "正在配对老人端";
    case "needs_code":
      return "请输入研究员端显示的配对码";
  }
}

export function canSubmitPairing(status: PairingGateStatus, code: string) {
  return status === "needs_code" && code.trim().length > 0;
}
```

Then import this model in the component and test:

```ts
import assert from "node:assert/strict";
import test from "node:test";

import { canSubmitPairing, pairingMessage } from "./elder-pairing-gate-model.ts";

test("pairing gate requires an entered code before submission", () => {
  assert.equal(pairingMessage("needs_code"), "请输入研究员端显示的配对码");
  assert.equal(canSubmitPairing("needs_code", ""), false);
  assert.equal(canSubmitPairing("needs_code", "PAIR-1234"), true);
  assert.equal(canSubmitPairing("checking", "PAIR-1234"), false);
});
```

- [ ] **Step 7: Wrap elder route**

Modify `apps/field-web/src/features/elder/elder-session-route.tsx`:

```tsx
import { ElderPairingGate } from "./elder-pairing-gate";
```

Return:

```tsx
if (!sessionId || !subjectId) {
  return <ElderSession sessionId={sessionId} subjectId={subjectId} />;
}

return (
  <ElderPairingGate sessionId={sessionId}>
    <ElderSession sessionId={sessionId} subjectId={subjectId} />
  </ElderPairingGate>
);
```

The fallback keeps legacy demo route behavior if no session parameters are present.

- [ ] **Step 8: Include credentials in elder requests**

Modify `apps/field-web/src/features/elder/elder-session.tsx`:

```ts
const response = await fetch(`/api/v1/elder/sessions/${intent.sessionId}/stop`, {
  body: JSON.stringify(intent),
  credentials: "include",
  headers: {
    "content-type": "application/json",
  },
  method: "POST",
});
```

And:

```ts
const response = await fetch(`/api/v1/elder/sessions/${chunk.sessionId}/chunks`, {
  body,
  credentials: "include",
  method: "POST",
});
```

- [ ] **Step 9: Run frontend unit tests**

Run:

```powershell
npm --prefix apps/field-web test -- src/features/prepare/session-launcher.test.ts src/features/elder/elder-pairing-gate.test.ts src/features/elder/elder-session.test.ts
```

Expected: all pass.

- [ ] **Step 10: Commit Task 6**

```powershell
git add apps/field-web/src/features/prepare/session-launcher-model.ts apps/field-web/src/features/prepare/session-launcher.tsx apps/field-web/src/features/prepare/session-launcher.test.ts apps/field-web/src/lib/request.ts apps/field-web/src/features/elder/elder-pairing-gate.tsx apps/field-web/src/features/elder/elder-pairing-gate-model.ts apps/field-web/src/features/elder/elder-pairing-gate.test.ts apps/field-web/src/features/elder/elder-session-route.tsx apps/field-web/src/features/elder/elder-session.tsx
git commit -m "feat: pair elder browser before collection"
```

---

### Task 7: Live console local summary

**Files:**

- Create: `apps/field-web/src/features/live/session-summary.tsx`
- Create: `apps/field-web/src/features/live/session-summary-model.ts`
- Create: `apps/field-web/src/features/live/session-summary.test.ts`
- Modify: `apps/field-web/src/features/live/live-console.tsx`
- Modify: `apps/field-web/src/features/live/live-console.test.ts`

- [ ] **Step 1: Create summary display model tests**

Create `apps/field-web/src/features/live/session-summary.test.ts`:

```ts
import assert from "node:assert/strict";
import test from "node:test";

import { formatBytes, summaryStatusText } from "./session-summary-model.ts";

test("formats local collection summary status", () => {
  assert.equal(formatBytes(0), "0 B");
  assert.equal(formatBytes(1536), "1.5 KB");
  assert.equal(
    summaryStatusText({
      stopped: false,
      needs_manual_reconciliation: false,
      degraded: true,
    }),
    "人工降级采集中",
  );
  assert.equal(
    summaryStatusText({
      stopped: true,
      needs_manual_reconciliation: false,
      degraded: true,
    }),
    "已停止，待人工处理",
  );
  assert.equal(
    summaryStatusText({
      stopped: true,
      needs_manual_reconciliation: true,
      degraded: false,
    }),
    "需要人工核对本地证据",
  );
});
```

- [ ] **Step 2: Implement model**

Create `apps/field-web/src/features/live/session-summary-model.ts`:

```ts
export type CollectionSessionSummary = {
  session_id: string;
  subject_id: string;
  chunk_count: number;
  total_bytes: number;
  last_chunk_at: string | null;
  stopped: boolean;
  stop_synced_at: string | null;
  mode: string;
  degraded: boolean;
  needs_manual_reconciliation: boolean;
};

export function formatBytes(value: number) {
  if (value < 1024) return `${value} B`;
  if (value < 1024 * 1024) return `${(value / 1024).toFixed(1)} KB`;
  return `${(value / 1024 / 1024).toFixed(1)} MB`;
}

export function summaryStatusText(summary: Pick<CollectionSessionSummary, "degraded" | "needs_manual_reconciliation" | "stopped">) {
  if (summary.needs_manual_reconciliation) return "需要人工核对本地证据";
  if (summary.stopped) return summary.degraded ? "已停止，待人工处理" : "已停止";
  return summary.degraded ? "人工降级采集中" : "采集中";
}
```

- [ ] **Step 3: Implement summary component**

Create `apps/field-web/src/features/live/session-summary.tsx`:

```tsx
"use client";

import { useEffect, useState } from "react";

import { fieldRequest } from "@/lib/request";

import { CollectionSessionSummary, formatBytes, summaryStatusText } from "./session-summary-model.ts";

export function SessionSummaryPanel({ sessionId }: { sessionId: string }) {
  const [summary, setSummary] = useState<CollectionSessionSummary | null>(null);
  const [status, setStatus] = useState<"loading" | "ready" | "unavailable">("loading");

  useEffect(() => {
    let cancelled = false;
    async function load() {
      try {
        const result = await fieldRequest<CollectionSessionSummary>(
          `/api/v1/sessions/${encodeURIComponent(sessionId)}/summary`,
        );
        if (!cancelled) {
          setSummary(result);
          setStatus("ready");
        }
      } catch {
        if (!cancelled) {
          setStatus("unavailable");
        }
      }
    }
    void load();
    const timer = window.setInterval(() => void load(), 5000);
    return () => {
      cancelled = true;
      window.clearInterval(timer);
    };
  }, [sessionId]);

  return (
    <section className="rounded-3xl border border-[var(--line)] bg-[var(--panel)] p-5 shadow-sm md:p-6">
      <p className="font-data text-xs tracking-[0.18em] text-[var(--accent)]">LOCAL EVIDENCE</p>
      <h2 className="mt-2 text-2xl font-black tracking-[-0.03em]">本地真实采集摘要</h2>
      {status === "loading" ? <p className="mt-4 text-sm text-[var(--muted)]">正在读取本地证据摘要</p> : null}
      {status === "unavailable" ? (
        <p className="mt-4 rounded-2xl border border-[var(--line)] bg-white/70 p-4 text-sm leading-7 text-[var(--muted)]">
          当前会话未连接真实本地证据摘要；如果正在演示 synthetic-demo，这是正常状态。
        </p>
      ) : null}
      {summary ? (
        <div className="mt-4 grid gap-3 text-sm">
          <p className="rounded-2xl border border-[var(--line)] bg-white/70 p-4 font-semibold">
            {summaryStatusText(summary)}
          </p>
          <dl className="grid grid-cols-2 gap-3">
            <Metric label="分块数" value={String(summary.chunk_count)} />
            <Metric label="总大小" value={formatBytes(summary.total_bytes)} />
            <Metric label="停止同步" value={summary.stopped ? "已同步" : "未停止"} />
            <Metric label="模式" value={summary.degraded ? "人工降级" : summary.mode} />
          </dl>
        </div>
      ) : null}
    </section>
  );
}

function Metric({ label, value }: { label: string; value: string }) {
  return (
    <div className="rounded-2xl border border-[var(--line)] bg-white/70 p-4">
      <dt className="text-xs text-[var(--muted)]">{label}</dt>
      <dd className="mt-1 font-data text-lg font-black">{value}</dd>
    </div>
  );
}
```

- [ ] **Step 4: Render in live console**

Modify `apps/field-web/src/features/live/live-console.tsx`:

```tsx
import { SessionSummaryPanel } from "./session-summary";
```

Place under the header or inside the right column:

```tsx
<SessionSummaryPanel sessionId={state.sessionId} />
```

The preferred layout is to add it above `<SystemHealth state={state} />` in the right column:

```tsx
<div className="grid gap-5">
  <SessionSummaryPanel sessionId={state.sessionId} />
  <SystemHealth state={state} />
</div>
```

- [ ] **Step 5: Run live tests**

Run:

```powershell
npm --prefix apps/field-web test -- src/features/live/session-summary.test.ts src/features/live/live-console.test.ts
```

Expected: summary model tests pass and existing live console tests remain green.

- [ ] **Step 6: Commit Task 7**

```powershell
git add apps/field-web/src/features/live/session-summary.tsx apps/field-web/src/features/live/session-summary-model.ts apps/field-web/src/features/live/session-summary.test.ts apps/field-web/src/features/live/live-console.tsx apps/field-web/src/features/live/live-console.test.ts
git commit -m "feat: show local collection summary"
```

---

### Task 8: Git ignore, run script, and operations guide

**Files:**

- Modify: `.gitignore`
- Create: `scripts/run-local-real-pilot.ps1`
- Create: `docs/operations/local-real-pilot.md`

- [ ] **Step 1: Protect real local data in `.gitignore`**

Modify `.gitignore`:

```gitignore
field-data/
field-data*/
*.webm
*.ogg
*.m4a
*.mp3
```

Keep existing exceptions:

```gitignore
!fixtures/synthetic/legacy-poc.db
!fixtures/synthetic/audio/legacy-turn-1.wav
```

Do not add exceptions for real pilot data.

- [ ] **Step 2: Add local run script**

Create `scripts/run-local-real-pilot.ps1`:

```powershell
param(
    [string]$DataDir = "",
    [string]$Bind = "127.0.0.1:3210",
    [string]$ResearcherId = "demo-researcher",
    [string]$ResearcherPassword = "hippoark-demo-local-only",
    [switch]$SkipWebBuild
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

function Get-RepositoryRoot {
    $root = git rev-parse --show-toplevel
    if ($LASTEXITCODE -ne 0 -or [string]::IsNullOrWhiteSpace($root)) {
        throw 'Unable to resolve repository root.'
    }
    return (Resolve-Path $root.Trim()).Path
}

$repositoryRoot = Get-RepositoryRoot
if ([string]::IsNullOrWhiteSpace($DataDir)) {
    $DataDir = Join-Path $env:LOCALAPPDATA 'HippoArk\field-data-local-real-pilot'
}
$resolvedDataDir = [System.IO.Path]::GetFullPath($DataDir)
New-Item -ItemType Directory -Path $resolvedDataDir -Force | Out-Null

if (-not $SkipWebBuild) {
    & npm --prefix (Join-Path $repositoryRoot 'apps\field-web') run build
    if ($LASTEXITCODE -ne 0) {
        throw 'field-web build failed.'
    }
}

$env:HIPPO_FIELD_MODE = 'local-real-pilot'
$env:HIPPO_FIELD_BIND = $Bind
$env:HIPPO_FIELD_DATA_DIR = $resolvedDataDir
$env:HIPPO_RESEARCHER_ID = $ResearcherId
$env:HIPPO_RESEARCHER_PASSWORD = $ResearcherPassword
Remove-Item Env:DATABASE_URL -ErrorAction SilentlyContinue
Remove-Item Env:HIPPO_CLOUD_DATABASE_URL -ErrorAction SilentlyContinue

Write-Host "Starting HippoArk local real pilot"
Write-Host "URL: http://$Bind"
Write-Host "Data dir: $resolvedDataDir"
Write-Host "Researcher ID: $ResearcherId"
Write-Host "Password: $ResearcherPassword"

Push-Location $repositoryRoot
try {
    cargo run -p hippo-field-server
}
finally {
    Pop-Location
}
```

- [ ] **Step 3: Add operations guide**

Create `docs/operations/local-real-pilot.md`:

```md
# HippoArk Local Real Pilot 本地真实采集操作指南

## 适用范围

本指南用于第一阶段真实本地采集：保存真实老人语音分块、记录 manifest、同步停止事件、在研究员实时控制台查看摘要。此阶段不需要云数据库、大模型、ASR 或 Memory 自动生成。

## 启动

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\run-local-real-pilot.ps1
```

默认数据目录：

```text
%LOCALAPPDATA%\HippoArk\field-data-local-real-pilot
```

如需指定目录：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\run-local-real-pilot.ps1 -DataDir "D:\HippoArkFieldData"
```

## 全功能手动测试

1. 打开 `http://127.0.0.1:3210/login`。
2. 使用脚本输出的研究员账号密码登录。
3. 进入 `/prepare`。
4. 确认授权范围。
5. 确认研究条件。
6. 硬门禁必须通过：麦克风、试录回放、磁盘空间、事实账本、DPAPI 密钥。
7. ASR、模型、Memory、网络可以标记失败；系统应显示人工降级可启动。
8. 点击“创建访谈会话”。
9. 记录页面显示的配对码。
10. 打开老人端链接。
11. 输入配对码并确认配对。
12. 点击“开始访谈”，允许浏览器麦克风权限。
13. 至少等待 20 秒，让浏览器产生两个 10 秒录音分块。
14. 点击“停止访谈”。
15. 打开实时控制台链接。
16. 确认“本地真实采集摘要”显示分块数、总字节数和停止同步状态。
17. 到数据目录检查：

```text
evidence/subjects/{subject_id}/sessions/{session_id}/raw-audio/
evidence/subjects/{subject_id}/sessions/{session_id}/manifest.jsonl
evidence/subjects/{subject_id}/sessions/{session_id}/stop.json
ledger/pilot-ledger.jsonl
```

18. 停止服务器并重新运行启动脚本。
19. 再次打开实时控制台，确认 summary 能从本地文件恢复。

## 数据安全

- 不要把真实 `field-data` 目录复制进仓库。
- 不要把真实音频、转录、截图、日志提交到 Git。
- 软著材料只放合成演示数据和界面截图，不放真实老人数据。
- Memory 不是数据库；真实证据以本地 evidence/manifest/ledger 为准。
```

- [ ] **Step 4: Run sensitive scan**

Run:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify-v1.ps1 -SkipPlaywright -SkipShowcase
```

Expected: sensitive tracked artifact scan passes. If the scan rejects new `*.mp3` ignore text, it should not; it scans tracked file extensions and binary artifacts, not ignore rules.

- [ ] **Step 5: Commit Task 8**

```powershell
git add .gitignore scripts/run-local-real-pilot.ps1 docs/operations/local-real-pilot.md
git commit -m "docs: add local real pilot runbook"
```

---

### Task 9: Local real pilot full verification

**Files:**

- Verify all touched files.
- No code changes unless verification reveals failures.

- [ ] **Step 1: Run Rust formatting**

```powershell
cargo fmt --all -- --check
```

Expected: pass.

- [ ] **Step 2: Run targeted backend tests**

```powershell
cargo test -p hippo-field-server --test local_real_pilot
cargo test -p hippo-field-server --test api_security
cargo test -p hippo-field-server --test openapi_contract
```

Expected: pass.

- [ ] **Step 3: Run workspace backend tests**

```powershell
cargo test --workspace
```

Expected: pass.

- [ ] **Step 4: Run frontend unit tests**

```powershell
npm --prefix apps/field-web test
```

Expected: pass.

- [ ] **Step 5: Run frontend lint and build**

```powershell
npm --prefix apps/field-web run lint
npm --prefix apps/field-web run build
```

Expected: pass.

- [ ] **Step 6: Run generated API drift check**

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\generate-api.ps1
git diff --exit-code -- docs/api/field-v1.openapi.json apps/field-web/src/lib/generated/field-api.ts
```

Expected: no diff.

- [ ] **Step 7: Run release gate without requiring a real microphone**

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify-v1.ps1 -SkipShowcase -PlaywrightExecutablePath "C:\Program Files\Google\Chrome\Application\chrome.exe"
```

Expected: `HippoArk Field Station V1 verification passed.`

If Chrome is not installed at that path, use Edge:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify-v1.ps1 -SkipShowcase -PlaywrightExecutablePath "C:\Program Files\Microsoft\Edge\Application\msedge.exe"
```

- [ ] **Step 8: Manual real microphone smoke test**

Run:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\run-local-real-pilot.ps1
```

Then follow `docs/operations/local-real-pilot.md`. Expected:

- At least two `.webm` chunks exist under the configured data dir.
- `manifest.jsonl` has matching SHA-256 records.
- `stop.json` exists after stop.
- Live console summary shows chunk count, total bytes, and stop status.
- Restart preserves summary.

Do not commit the resulting data directory.

- [ ] **Step 9: Check Git status and sensitive artifacts**

```powershell
git status --short
git ls-files *.webm *.mp3 *.m4a *.ogg *.wav *.db *.sqlite *.sqlite3
```

Expected:

- `git status --short` shows only intended source/doc changes before final commit, or is clean after commit.
- The only tracked binary exceptions remain:
  - `fixtures/synthetic/legacy-poc.db`
  - `fixtures/synthetic/audio/legacy-turn-1.wav`

- [ ] **Step 10: Final commit if verification fixes were needed**

If verification required fixes:

```powershell
git add <fixed files>
git commit -m "fix: stabilize local real pilot verification"
```

If no fixes were needed, do not create an empty commit.

## Acceptance checklist

- [ ] `HIPPO_FIELD_MODE=synthetic-demo` still works and does not read real data.
- [ ] `HIPPO_FIELD_MODE=local-real-pilot` starts on loopback.
- [ ] Cloud database env vars are rejected.
- [ ] Researcher can create a session after consent, research condition, gate, and preflight.
- [ ] Elder must pair before recording upload/stop.
- [ ] Real browser chunks are written under `HIPPO_FIELD_DATA_DIR`.
- [ ] Backend validates size and SHA-256.
- [ ] Duplicate chunk with same hash is idempotent.
- [ ] Duplicate chunk with different hash returns 409.
- [ ] Stop event is idempotent and safe after local microphone stop.
- [ ] Researcher summary shows chunk count, bytes, last upload, stop status, degraded mode, and reconciliation flag.
- [ ] Restart rebuilds summary from local files.
- [ ] No real data enters Git, generated API, fixtures, or soft-copyright assets.
- [ ] ASR/model/Memory unavailable does not block real recording collection when hard gates pass.

## Execution notes

Prefer frequent commits exactly at task boundaries. If a task uncovers a mismatch with current code, keep the change inside that task's file scope and update tests first. Do not widen this phase into ASR, LLM calls, Memory generation, family sharing, or cloud database wiring.
