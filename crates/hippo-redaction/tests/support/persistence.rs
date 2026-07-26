use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use hippo_domain::SubjectId;
use hippo_redaction::{
    RedactedArtifact, RedactedArtifactStorageCodec, RedactionArtifactAllocation,
    RedactionArtifactAuthority, RedactionArtifactRequest, RedactionAuthorityError,
    ReviewApprovalAuthority, ReviewApprovalAuthorityError, ReviewApprovalRecord,
    ReviewApprovalRequest, ReviewApprovalStorageCodec,
};
use hippo_secrets::{
    KeySource, TestKeySource, derive_redacted_artifact_storage_key, derive_restricted_raw_key,
    derive_review_approval_storage_key,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub struct TestDirectory {
    path: PathBuf,
}

impl TestDirectory {
    pub fn new() -> io::Result<Self> {
        let path = std::env::temp_dir().join(format!("hippo-redaction-test-{}", Uuid::new_v4()));
        fs::create_dir(&path)?;
        Ok(Self { path })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TestDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

#[derive(Deserialize, Serialize)]
struct StoredAllocation {
    artifact_id: Uuid,
    epoch: u64,
    request_id: Uuid,
    request_digest: [u8; 32],
    subject_id: String,
    session_id: Uuid,
    turn_id: Uuid,
    source_version_id: Uuid,
    source_revision: u64,
    source_content_digest: [u8; 32],
}

impl StoredAllocation {
    fn from_request(request: &RedactionArtifactRequest, artifact_id: Uuid, epoch: u64) -> Self {
        Self {
            artifact_id,
            epoch,
            request_id: request.request_id(),
            request_digest: request.canonical_digest(),
            subject_id: request.subject_id().as_str().to_owned(),
            session_id: request.session_id(),
            turn_id: request.turn_id(),
            source_version_id: request.source_version_id(),
            source_revision: request.source_revision(),
            source_content_digest: request.source_content_digest(),
        }
    }

    fn matches(&self, request: &RedactionArtifactRequest) -> bool {
        self.request_id == request.request_id()
            && self.request_digest == request.canonical_digest()
            && self.subject_id == request.subject_id().as_str()
            && self.session_id == request.session_id()
            && self.turn_id == request.turn_id()
            && self.source_version_id == request.source_version_id()
            && self.source_revision == request.source_revision()
            && self.source_content_digest == request.source_content_digest()
    }

    fn allocation(&self) -> Result<RedactionArtifactAllocation, RedactionAuthorityError> {
        RedactionArtifactAllocation::new(
            self.artifact_id,
            self.epoch,
            self.request_id,
            self.request_digest,
            SubjectId::parse(&self.subject_id)
                .map_err(|_| RedactionAuthorityError::InvalidRecord)?,
            self.session_id,
            self.turn_id,
            self.source_version_id,
            self.source_revision,
            self.source_content_digest,
        )
    }
}

pub struct FileArtifactAuthority {
    root: PathBuf,
    codec: RedactedArtifactStorageCodec,
    fail_after_commit_once: AtomicBool,
    io_lock: Mutex<()>,
}

impl FileArtifactAuthority {
    pub fn open(root: PathBuf, fail_after_commit_once: bool) -> io::Result<Self> {
        fs::create_dir_all(&root)?;
        let master = TestKeySource::new([0x77; 32]).load_or_create().unwrap();
        let restricted_raw_key = derive_restricted_raw_key(&master).unwrap();
        let storage_key = derive_redacted_artifact_storage_key(&master).unwrap();
        Ok(Self {
            root,
            codec: RedactedArtifactStorageCodec::new(restricted_raw_key, storage_key),
            fail_after_commit_once: AtomicBool::new(fail_after_commit_once),
            io_lock: Mutex::new(()),
        })
    }

    fn allocation_path(&self, request_id: Uuid) -> PathBuf {
        self.root.join(format!("{request_id}.allocation.json"))
    }

    fn artifact_path(&self, request_id: Uuid) -> PathBuf {
        self.root.join(format!("{request_id}.artifact"))
    }

    fn read_allocation(
        &self,
        request_id: Uuid,
    ) -> Result<Option<StoredAllocation>, RedactionAuthorityError> {
        let path = self.allocation_path(request_id);
        match fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .map(Some)
                .map_err(|_| RedactionAuthorityError::InvalidRecord),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(_) => Err(RedactionAuthorityError::Unavailable),
        }
    }

    fn write_new(path: &Path, bytes: &[u8]) -> io::Result<()> {
        let temporary = path.with_extension(format!("tmp-{}", Uuid::new_v4()));
        let mut file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&temporary)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temporary, path)?;
        Ok(())
    }
}

impl RedactionArtifactAuthority for FileArtifactAuthority {
    fn lookup(
        &self,
        subject_id: &SubjectId,
        request_id: Uuid,
    ) -> Result<Option<RedactedArtifact>, RedactionAuthorityError> {
        let _guard = self
            .io_lock
            .lock()
            .map_err(|_| RedactionAuthorityError::Unavailable)?;
        let Some(allocation) = self.read_allocation(request_id)? else {
            return Ok(None);
        };
        if allocation.subject_id != subject_id.as_str() {
            return Ok(None);
        }
        match fs::read(self.artifact_path(request_id)) {
            Ok(bytes) => self
                .codec
                .decode(&bytes)
                .map(Some)
                .map_err(|_| RedactionAuthorityError::InvalidRecord),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(_) => Err(RedactionAuthorityError::Unavailable),
        }
    }

    fn allocate(
        &self,
        request: &RedactionArtifactRequest,
    ) -> Result<RedactionArtifactAllocation, RedactionAuthorityError> {
        let _guard = self
            .io_lock
            .lock()
            .map_err(|_| RedactionAuthorityError::Unavailable)?;
        if let Some(stored) = self.read_allocation(request.request_id())? {
            if !stored.matches(request) {
                return Err(RedactionAuthorityError::IdempotencyConflict);
            }
            return stored.allocation();
        }
        let epoch = fs::read_dir(&self.root)
            .map_err(|_| RedactionAuthorityError::Unavailable)?
            .filter_map(Result::ok)
            .filter(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .ends_with(".allocation.json")
            })
            .count() as u64
            + 1;
        let stored = StoredAllocation::from_request(request, Uuid::new_v4(), epoch);
        let bytes =
            serde_json::to_vec(&stored).map_err(|_| RedactionAuthorityError::InvalidRecord)?;
        Self::write_new(&self.allocation_path(request.request_id()), &bytes)
            .map_err(|_| RedactionAuthorityError::Unavailable)?;
        stored.allocation()
    }

    fn commit(
        &self,
        request: &RedactionArtifactRequest,
        artifact: RedactedArtifact,
    ) -> Result<RedactedArtifact, RedactionAuthorityError> {
        let _guard = self
            .io_lock
            .lock()
            .map_err(|_| RedactionAuthorityError::Unavailable)?;
        let allocation = self
            .read_allocation(request.request_id())?
            .ok_or(RedactionAuthorityError::InvalidRecord)?;
        if !allocation.matches(request)
            || artifact.metadata().artifact_id() != allocation.artifact_id
            || artifact.metadata().epoch() != allocation.epoch
        {
            return Err(RedactionAuthorityError::IdempotencyConflict);
        }
        let path = self.artifact_path(request.request_id());
        if let Ok(bytes) = fs::read(&path) {
            let stored = self
                .codec
                .decode(&bytes)
                .map_err(|_| RedactionAuthorityError::InvalidRecord)?;
            return if stored == artifact {
                Ok(stored)
            } else {
                Err(RedactionAuthorityError::IdempotencyConflict)
            };
        }
        let encoded = self
            .codec
            .encode(&artifact)
            .map_err(|_| RedactionAuthorityError::InvalidRecord)?;
        Self::write_new(&path, &encoded).map_err(|_| RedactionAuthorityError::Unavailable)?;
        if self.fail_after_commit_once.swap(false, Ordering::SeqCst) {
            return Err(RedactionAuthorityError::Unavailable);
        }
        Ok(artifact)
    }
}

pub struct FileReviewApprovalAuthority {
    root: PathBuf,
    codec: ReviewApprovalStorageCodec,
    fail_after_commit_once: AtomicBool,
    io_lock: Mutex<()>,
}

impl FileReviewApprovalAuthority {
    pub fn open(root: PathBuf, fail_after_commit_once: bool) -> io::Result<Self> {
        fs::create_dir_all(&root)?;
        let master = TestKeySource::new([0x77; 32]).load_or_create().unwrap();
        let storage_key = derive_review_approval_storage_key(&master).unwrap();
        Ok(Self {
            root,
            codec: ReviewApprovalStorageCodec::new(storage_key),
            fail_after_commit_once: AtomicBool::new(fail_after_commit_once),
            io_lock: Mutex::new(()),
        })
    }

    fn record_path(&self, request_id: Uuid) -> PathBuf {
        self.root.join(format!("{request_id}.approval"))
    }
}

impl ReviewApprovalAuthority for FileReviewApprovalAuthority {
    fn lookup(
        &self,
        subject_id: &SubjectId,
        request_id: Uuid,
    ) -> Result<Option<ReviewApprovalRecord>, ReviewApprovalAuthorityError> {
        let _guard = self
            .io_lock
            .lock()
            .map_err(|_| ReviewApprovalAuthorityError::Unavailable)?;
        match fs::read(self.record_path(request_id)) {
            Ok(bytes) => {
                let record = self
                    .codec
                    .decode(&bytes)
                    .map_err(|_| ReviewApprovalAuthorityError::InvalidRecord)?;
                if record.memory_candidate().subject_id() == subject_id {
                    Ok(Some(record))
                } else {
                    Ok(None)
                }
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(_) => Err(ReviewApprovalAuthorityError::Unavailable),
        }
    }

    fn commit(
        &self,
        request: &ReviewApprovalRequest,
    ) -> Result<ReviewApprovalRecord, ReviewApprovalAuthorityError> {
        let _guard = self
            .io_lock
            .lock()
            .map_err(|_| ReviewApprovalAuthorityError::Unavailable)?;
        let path = self.record_path(request.request_id());
        if let Ok(bytes) = fs::read(&path) {
            let record = self
                .codec
                .decode(&bytes)
                .map_err(|_| ReviewApprovalAuthorityError::InvalidRecord)?;
            if record.request_id() != request.request_id()
                || record.approval_digest() != request.approval_digest()
                || record.memory_candidate() != request.memory_candidate()
                || record.reviewer_principal_hash() != request.reviewer_principal_hash()
                || record.reviewer_role() != request.reviewer_role()
                || record.reviewer_auth_epoch() != request.reviewer_auth_epoch()
            {
                return Err(ReviewApprovalAuthorityError::IdempotencyConflict);
            }
            return Ok(record);
        }
        let record = ReviewApprovalRecord::new(
            Uuid::new_v4(),
            request.request_id(),
            request.approval_digest(),
            request.memory_candidate().clone(),
            request.reviewer_principal_hash(),
            request.reviewer_role(),
            request.reviewer_auth_epoch(),
            request.approved_at(),
        )?;
        let encoded = self
            .codec
            .encode(&record)
            .map_err(|_| ReviewApprovalAuthorityError::InvalidRecord)?;
        FileArtifactAuthority::write_new(&path, &encoded)
            .map_err(|_| ReviewApprovalAuthorityError::Unavailable)?;
        if self.fail_after_commit_once.swap(false, Ordering::SeqCst) {
            return Err(ReviewApprovalAuthorityError::Unavailable);
        }
        Ok(record)
    }
}
