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
        index
            .entry(metadata.session_id.clone())
            .or_insert(SessionIndex {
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
        let session = index
            .get(session_id)
            .ok_or(EvidenceError::SessionNotFound)?;
        Ok(summary_from_index(session))
    }
}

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
            let record: ChunkManifestRecord = serde_json::from_str(line)
                .map_err(|error| EvidenceError::Storage(error.to_string()))?;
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
