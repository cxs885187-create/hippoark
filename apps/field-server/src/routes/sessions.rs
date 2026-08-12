use axum::Json;
use axum::Router;
use axum::extract::{Multipart, Path, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::auth::{elder_set_cookie, find_elder_pairing_cookie};
use crate::error::ApiError;
use crate::routes::subjects::require_researcher;
use crate::state::{
    AppState, CommitAudioChunkInput, CreateCollectionSessionInput, EvidenceError,
    StopCollectionInput,
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/sessions/{session_id}/pairing-codes",
            post(create_pairing_code),
        )
        .route("/api/v1/elder/pairings/exchange", post(exchange_pairing))
        .route(
            "/api/v1/elder/sessions/{session_id}/status",
            get(elder_session_status),
        )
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
}

#[derive(Serialize)]
struct PairingCodeResponse {
    pairing_code: String,
}

#[derive(Deserialize)]
struct CreatePairingCodeRequest {
    subject_id: Option<String>,
    consent_version: Option<String>,
    condition_version: Option<String>,
    launch_mode: Option<String>,
}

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
            consent_version: request
                .as_ref()
                .and_then(|value| value.consent_version.clone()),
            condition_version: request
                .as_ref()
                .and_then(|value| value.condition_version.clone()),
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

#[derive(Deserialize)]
struct ExchangePairingRequest {
    pairing_code: String,
}

#[derive(Serialize)]
struct ExchangePairingResponse {
    ok: bool,
}

async fn exchange_pairing(
    State(state): State<AppState>,
    Json(request): Json<ExchangePairingRequest>,
) -> Result<Response, ApiError> {
    let Some(token) = state.sessions.exchange_pairing_code(&request.pairing_code) else {
        return Err(ApiError::unauthorized());
    };

    Ok((
        [(header::SET_COOKIE, elder_set_cookie(&token))],
        Json(ExchangePairingResponse { ok: true }),
    )
        .into_response())
}

#[derive(Serialize)]
struct ElderSessionStatusResponse {
    session_id: String,
    paired: bool,
}

async fn elder_session_status(
    State(state): State<AppState>,
    Path(session_id): Path<String>,
    headers: HeaderMap,
) -> Result<Json<ElderSessionStatusResponse>, ApiError> {
    require_elder_session(&state, &headers, &session_id)?;
    Ok(Json(ElderSessionStatusResponse {
        session_id,
        paired: true,
    }))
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

async fn upload_elder_chunk(
    State(state): State<AppState>,
    Path(session_id): Path<String>,
    headers: HeaderMap,
    mut multipart: Multipart,
) -> Result<Json<crate::state::CommitAudioChunkAck>, ApiError> {
    require_elder_session(&state, &headers, &session_id)?;

    let mut manifest: Option<ChunkManifestRequest> = None;
    let mut audio: Option<Vec<u8>> = None;

    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|_| ApiError::bad_request("录音分块格式无效"))?
    {
        let name = field.name().unwrap_or_default().to_string();
        if name == "manifest" {
            let text = field
                .text()
                .await
                .map_err(|_| ApiError::bad_request("录音清单格式无效"))?;
            manifest = Some(
                serde_json::from_str(&text)
                    .map_err(|_| ApiError::bad_request("录音清单 JSON 无效"))?,
            );
        } else if name == "audio" {
            let bytes = field
                .bytes()
                .await
                .map_err(|_| ApiError::bad_request("录音内容读取失败"))?;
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
) -> Result<StatusCode, ApiError> {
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
    Ok(StatusCode::NO_CONTENT)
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

pub(crate) fn require_elder_session(
    state: &AppState,
    headers: &HeaderMap,
    session_id: &str,
) -> Result<(), ApiError> {
    let Some(token) = find_elder_pairing_cookie(headers) else {
        return Err(ApiError::unauthorized());
    };
    let Some(elder_session) = state.sessions.get_elder_session(token) else {
        return Err(ApiError::unauthorized());
    };
    if elder_session.session_id != session_id {
        return Err(ApiError::unauthorized());
    }
    Ok(())
}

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
