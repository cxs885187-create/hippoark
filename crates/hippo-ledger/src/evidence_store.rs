use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use hippo_domain::SubjectId;
use hippo_evidence::{
    EvidenceCodec, EvidenceError as CodecError, MAX_AUDIO_CHUNK_BYTES, MAX_ENCODED_OBJECT_BYTES,
    SensitiveBytes,
};
use hippo_secrets::DerivedKey;
use sha2::{Digest, Sha256};
use thiserror::Error;
use zeroize::Zeroizing;

#[derive(Clone, Copy, Debug, Eq, Error, PartialEq)]
pub(crate) enum EvidenceStoreError {
    #[error("evidence identity is invalid")]
    InvalidIdentity,
    #[error("evidence path is unsafe")]
    UnsafePath,
    #[error("empty audio chunks are not accepted")]
    EmptyAudio,
    #[error("audio chunk exceeds the evidence size limit")]
    ChunkTooLarge,
    #[error("evidence encryption failed")]
    Encryption,
    #[error("evidence authentication failed")]
    AuthenticationFailed,
    #[error("evidence object format is invalid")]
    InvalidObject,
    #[error("evidence object was not found")]
    NotFound,
    #[error("evidence storage I/O failed")]
    Io,
    #[error("evidence chunk conflicts with an existing object")]
    IdempotencyConflict,
}

type EvidenceError = EvidenceStoreError;

const STORE_ID_FILE: &str = ".hippoark-evidence-store-id";
const STORE_ID_BYTES: usize = 32;
const STORE_ID_CREATE_ATTEMPTS: usize = 16;
const STORE_ID_READ_ATTEMPTS: usize = 25;
const STORE_ID_READ_BACKOFF: Duration = Duration::from_millis(2);
const STORE_ID_READ_BUSY_TIMEOUT: Duration = Duration::from_millis(500);
const MAX_PATH_COMPONENT_BYTES: usize = 64;
const SUBJECT_COMPONENT_DOMAIN: &[u8] = b"hippoark/evidence-path/subject/v1";
const SESSION_COMPONENT_DOMAIN: &[u8] = b"hippoark/evidence-path/session/v1";

pub(crate) struct ObjectIdentity<'a> {
    subject: &'a SubjectId,
    session: &'a str,
    index: u64,
}

impl<'a> ObjectIdentity<'a> {
    pub(crate) fn new(
        subject: &'a SubjectId,
        session: &'a str,
        index: u64,
    ) -> Result<Self, EvidenceError> {
        validate_raw_identity(subject.as_str())?;
        validate_raw_identity(session)?;
        Ok(Self {
            subject,
            session,
            index,
        })
    }

    pub(crate) fn relative_name(&self) -> String {
        format!(
            "objects/{}/{}/{:020}.hpae",
            self.subject_component(),
            self.session_component(),
            self.index
        )
    }

    fn subject_component(&self) -> String {
        derive_identity_component(SUBJECT_COMPONENT_DOMAIN, self.subject.as_str())
    }

    fn session_component(&self) -> String {
        derive_identity_component(SESSION_COMPONENT_DOMAIN, self.session)
    }

    pub(crate) fn request_id(&self) -> String {
        format!("evidence-chunk-{}", hex_digest(&Sha256::digest(self.aad())))
    }

    fn aad(&self) -> Vec<u8> {
        let mut aad = b"hippo-evidence-v1".to_vec();
        append_length_prefixed(&mut aad, self.subject.as_str().as_bytes());
        append_length_prefixed(&mut aad, self.session.as_bytes());
        aad.extend_from_slice(&self.index.to_le_bytes());
        aad
    }
}

pub(crate) struct EvidenceStore {
    objects: ObjectStore,
    binding: EvidenceStoreBinding,
}

impl EvidenceStore {
    #[cfg(test)]
    pub(crate) fn bootstrap_root(
        trusted_parent: &Path,
        root_component: &str,
    ) -> Result<PathBuf, EvidenceError> {
        ObjectStore::bootstrap_root(trusted_parent, root_component)
    }

    pub(crate) fn bootstrap_root_guard(
        trusted_parent: &Path,
        root_component: &str,
    ) -> Result<DirectoryGuard, EvidenceError> {
        ObjectStore::bootstrap_root_guard(trusted_parent, root_component)
    }

    pub(crate) fn open_root_guard(root: &Path) -> Result<DirectoryGuard, EvidenceError> {
        ObjectStore::open_root_guard(root)
    }

    #[cfg(test)]
    pub(crate) fn open(root: &Path, key: DerivedKey) -> Result<Self, EvidenceError> {
        let root_guard = Self::open_root_guard(root)?;
        Self::open_with_root_guard(root_guard, key)
    }

    pub(crate) fn open_with_root_guard(
        root_guard: DirectoryGuard,
        key: DerivedKey,
    ) -> Result<Self, EvidenceError> {
        Self::open_with_root_guard_and_directory_io(root_guard, key, Arc::new(RealDirectoryEntryIo))
    }

    fn open_with_root_guard_and_directory_io(
        root_guard: DirectoryGuard,
        key: DerivedKey,
        directory_io: Arc<dyn DirectoryEntryIo>,
    ) -> Result<Self, EvidenceError> {
        let codec = EvidenceCodec::new(key);
        let key_fingerprint = hex_digest(&codec.key_fingerprint().map_err(map_codec_error)?);
        let objects =
            ObjectStore::open_with_root_guard_and_directory_io(root_guard, codec, directory_io)?;
        let binding = EvidenceStoreBinding {
            store_id: objects.store_id().to_owned(),
            canonical_root_fingerprint: objects.canonical_root_fingerprint(),
            key_fingerprint,
        };
        Ok(Self { objects, binding })
    }

    pub(crate) fn binding(&self) -> &EvidenceStoreBinding {
        &self.binding
    }

    pub(crate) fn prepare_recording_chunk(
        &self,
        subject: &SubjectId,
        recording_session_id: &str,
        chunk_index: u64,
        audio: &[u8],
    ) -> Result<PreparedChunk, EvidenceError> {
        if audio.is_empty() {
            return Err(EvidenceError::EmptyAudio);
        }
        if audio.len() > MAX_AUDIO_CHUNK_BYTES {
            return Err(EvidenceError::ChunkTooLarge);
        }
        let identity = ObjectIdentity::new(subject, recording_session_id, chunk_index)?;
        let plaintext_sha256 = hex_digest(&Sha256::digest(audio));
        let plaintext_size =
            u64::try_from(audio.len()).map_err(|_| EvidenceError::InvalidObject)?;
        let object_name = identity.relative_name();
        let request_id = identity.request_id();
        let object = self.objects.prepare(&identity, audio)?;
        let ciphertext_size = object.ciphertext_size;
        Ok(PreparedChunk {
            subject_id: subject.clone(),
            recording_session_id: recording_session_id.to_owned(),
            sequence_number: chunk_index,
            request_id,
            object_name,
            plaintext_sha256,
            plaintext_size,
            ciphertext_size,
            committed_at: chrono::Utc::now().to_rfc3339(),
            object,
        })
    }

    pub(crate) fn publish_prepared(
        &self,
        prepared: &mut PreparedChunk,
    ) -> Result<bool, EvidenceError> {
        let identity = ObjectIdentity::new(
            &prepared.subject_id,
            &prepared.recording_session_id,
            prepared.sequence_number,
        )?;
        self.objects
            .publish(&mut prepared.object, &identity, &prepared.plaintext_sha256)
    }

    pub(crate) fn read_chunk(
        &self,
        subject: &SubjectId,
        recording_session_id: &str,
        chunk_index: u64,
    ) -> Result<DecryptedObject, EvidenceError> {
        let identity = ObjectIdentity::new(subject, recording_session_id, chunk_index)?;
        self.objects.read(&identity)
    }

    pub(crate) fn expected_object_name(
        subject: &SubjectId,
        recording_session_id: &str,
        chunk_index: u64,
    ) -> Result<String, EvidenceError> {
        Ok(ObjectIdentity::new(subject, recording_session_id, chunk_index)?.relative_name())
    }
}

pub(crate) struct EvidenceStoreBinding {
    store_id: String,
    canonical_root_fingerprint: String,
    key_fingerprint: String,
}

impl EvidenceStoreBinding {
    pub(crate) fn store_id(&self) -> &str {
        &self.store_id
    }

    pub(crate) fn canonical_root_fingerprint(&self) -> &str {
        &self.canonical_root_fingerprint
    }

    pub(crate) fn key_fingerprint(&self) -> &str {
        &self.key_fingerprint
    }
}

pub(crate) struct PreparedChunk {
    subject_id: SubjectId,
    recording_session_id: String,
    sequence_number: u64,
    request_id: String,
    object_name: String,
    plaintext_sha256: String,
    plaintext_size: u64,
    ciphertext_size: u64,
    committed_at: String,
    object: PreparedObject,
}

impl PreparedChunk {
    pub(crate) fn subject_id(&self) -> &SubjectId {
        &self.subject_id
    }

    pub(crate) fn recording_session_id(&self) -> &str {
        &self.recording_session_id
    }

    pub(crate) fn sequence_number(&self) -> u64 {
        self.sequence_number
    }

    pub(crate) fn request_id(&self) -> &str {
        &self.request_id
    }

    pub(crate) fn object_name(&self) -> &str {
        &self.object_name
    }

    pub(crate) fn plaintext_sha256(&self) -> &str {
        &self.plaintext_sha256
    }

    pub(crate) fn plaintext_size(&self) -> u64 {
        self.plaintext_size
    }

    pub(crate) fn ciphertext_size(&self) -> u64 {
        self.ciphertext_size
    }

    pub(crate) fn committed_at(&self) -> &str {
        &self.committed_at
    }
}

pub(crate) struct ObjectStore {
    root: PathBuf,
    _root_guard: DirectoryGuard,
    store_id: String,
    codec: EvidenceCodec,
    directory_io: Arc<dyn DirectoryEntryIo>,
}

impl ObjectStore {
    #[cfg(test)]
    pub(crate) fn bootstrap_root(
        trusted_parent: &Path,
        root_component: &str,
    ) -> Result<PathBuf, EvidenceError> {
        let root_guard = Self::bootstrap_root_guard(trusted_parent, root_component)?;
        Ok(root_guard.canonical_path.clone())
    }

    pub(crate) fn bootstrap_root_guard(
        trusted_parent: &Path,
        root_component: &str,
    ) -> Result<DirectoryGuard, EvidenceError> {
        Self::bootstrap_root_guard_with(trusted_parent, root_component, flush_directory_guard)
    }

    fn bootstrap_root_guard_with(
        trusted_parent: &Path,
        root_component: &str,
        mut flush_parent: impl FnMut(&DirectoryGuard) -> Result<(), EvidenceError>,
    ) -> Result<DirectoryGuard, EvidenceError> {
        validate_component(root_component)?;
        reject_reparse_ancestors(trusted_parent)?;
        let trusted_parent = open_directory_guard(trusted_parent)?;
        let root = trusted_parent.canonical_path.join(root_component);
        match fs::create_dir(&root) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(_) => return Err(EvidenceError::Io),
        }
        let root_guard = open_directory_guard(&root)?;
        confirm_directory_entry(&root, |_| flush_parent(&trusted_parent))?;

        ensure_store_id(&root_guard)?;
        Ok(root_guard)
    }

    #[cfg(test)]
    pub(crate) fn open(root: &Path, codec: EvidenceCodec) -> Result<Self, EvidenceError> {
        let root_guard = Self::open_root_guard(root)?;
        Self::open_with_root_guard_and_directory_io(
            root_guard,
            codec,
            Arc::new(RealDirectoryEntryIo),
        )
    }

    pub(crate) fn open_root_guard(root: &Path) -> Result<DirectoryGuard, EvidenceError> {
        reject_reparse_ancestors(root)?;
        open_directory_guard(root)
    }

    fn open_with_root_guard_and_directory_io(
        root_guard: DirectoryGuard,
        codec: EvidenceCodec,
        directory_io: Arc<dyn DirectoryEntryIo>,
    ) -> Result<Self, EvidenceError> {
        let root = root_guard.canonical_path.clone();
        let store_id = read_store_id(&root).map_err(StoreIdReadError::into_evidence_error)?;
        Ok(Self {
            root,
            _root_guard: root_guard,
            store_id,
            codec,
            directory_io,
        })
    }

    pub(crate) fn canonical_root_fingerprint(&self) -> String {
        canonical_path_fingerprint(&self.root)
    }

    pub(crate) fn store_id(&self) -> &str {
        &self.store_id
    }

    pub(crate) fn prepare(
        &self,
        identity: &ObjectIdentity<'_>,
        plaintext: &[u8],
    ) -> Result<PreparedObject, EvidenceError> {
        let verified_path = self.object_path(identity, true)?;
        let final_path = verified_path.path.clone();
        let aad = identity.aad();
        let ciphertext = self
            .codec
            .encode(&aad, plaintext)
            .map_err(map_codec_error)?;

        let ciphertext_size =
            u64::try_from(ciphertext.len()).map_err(|_| EvidenceError::InvalidObject)?;
        let temp_path = unique_temp_path(&final_path)?;
        let result = (|| {
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temp_path)
                .map_err(|_| EvidenceError::Io)?;
            file.write_all(ciphertext.as_slice())
                .map_err(|_| EvidenceError::Io)?;
            file.sync_all().map_err(|_| EvidenceError::Io)
        })();
        if let Err(error) = result {
            let _ = fs::remove_file(&temp_path);
            return Err(error);
        }

        Ok(PreparedObject {
            temp_path,
            final_path,
            ciphertext_size,
            _directory_guards: verified_path.directory_guards,
        })
    }

    pub(crate) fn read(
        &self,
        identity: &ObjectIdentity<'_>,
    ) -> Result<DecryptedObject, EvidenceError> {
        let verified_path = self.object_path(identity, false)?;
        let mut file = OpenOptions::new()
            .read(true)
            .open(&verified_path.path)
            .map_err(|error| {
                if error.kind() == std::io::ErrorKind::NotFound {
                    EvidenceError::NotFound
                } else {
                    EvidenceError::Io
                }
            })?;
        let bytes = read_bounded_object(&mut file)?;
        let ciphertext_size =
            u64::try_from(bytes.len()).map_err(|_| EvidenceError::InvalidObject)?;
        let plaintext = self.decrypt(identity, bytes.as_slice())?;
        if plaintext.is_empty() {
            return Err(EvidenceError::InvalidObject);
        }
        Ok(DecryptedObject {
            plaintext,
            ciphertext_size,
        })
    }

    pub(crate) fn publish(
        &self,
        prepared: &mut PreparedObject,
        identity: &ObjectIdentity<'_>,
        expected_hash: &str,
    ) -> Result<bool, EvidenceError> {
        let current_path = self.object_path(identity, true)?;
        if current_path.path != prepared.final_path {
            return Err(EvidenceError::UnsafePath);
        }
        match publish_new_file(&prepared.temp_path, &prepared.final_path) {
            Ok(()) => finish_created_publish(prepared, flush_parent_directory).map(|()| true),
            Err(PublishError::DestinationExists) => {
                let validation = self.read(identity).and_then(|existing| {
                    let actual_hash = hex_digest(&Sha256::digest(existing.plaintext.as_slice()));
                    if actual_hash != expected_hash
                        || existing.ciphertext_size != prepared.ciphertext_size
                    {
                        Err(EvidenceError::IdempotencyConflict)
                    } else {
                        Ok(())
                    }
                });
                finish_existing_publish(prepared, validation, flush_parent_directory)
            }
            Err(PublishError::Io) => {
                let _ = fs::remove_file(&prepared.temp_path);
                Err(EvidenceError::Io)
            }
        }
    }

    fn object_path(
        &self,
        identity: &ObjectIdentity<'_>,
        create: bool,
    ) -> Result<VerifiedObjectPath, EvidenceError> {
        let objects = self.root.join("objects");
        let objects_guard =
            ensure_safe_directory(&self.root, &objects, create, self.directory_io.as_ref())?;
        let subject = objects.join(identity.subject_component());
        let subject_guard =
            ensure_safe_directory(&self.root, &subject, create, self.directory_io.as_ref())?;
        let session = subject.join(identity.session_component());
        let session_guard =
            ensure_safe_directory(&self.root, &session, create, self.directory_io.as_ref())?;
        Ok(VerifiedObjectPath {
            path: session_guard
                .canonical_path
                .join(format!("{:020}.hpae", identity.index)),
            directory_guards: vec![objects_guard, subject_guard, session_guard],
        })
    }

    fn decrypt(
        &self,
        identity: &ObjectIdentity<'_>,
        bytes: &[u8],
    ) -> Result<SensitiveBytes, EvidenceError> {
        self.codec
            .decode(&identity.aad(), bytes)
            .map_err(map_codec_error)
    }
}

fn read_bounded_object(reader: &mut impl Read) -> Result<SensitiveBytes, EvidenceError> {
    let mut bytes = Zeroizing::new(Vec::new());
    reader
        .take((MAX_ENCODED_OBJECT_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| EvidenceError::Io)?;
    if bytes.len() > MAX_ENCODED_OBJECT_BYTES {
        return Err(EvidenceError::ChunkTooLarge);
    }
    Ok(SensitiveBytes::new(std::mem::take(&mut *bytes)))
}

fn map_codec_error(error: CodecError) -> EvidenceError {
    match error {
        CodecError::EmptyAudio => EvidenceError::EmptyAudio,
        CodecError::ChunkTooLarge => EvidenceError::ChunkTooLarge,
        CodecError::Encryption => EvidenceError::Encryption,
        CodecError::AuthenticationFailed => EvidenceError::AuthenticationFailed,
        CodecError::InvalidObject => EvidenceError::InvalidObject,
    }
}

trait StoreIdIo {
    fn read_store_id(&mut self, root: &Path) -> Result<String, StoreIdReadError> {
        read_store_id(root)
    }

    fn fill_random(&mut self, bytes: &mut [u8]) -> Result<(), EvidenceError>;
    fn write_all(&mut self, file: &mut File, bytes: &[u8]) -> Result<(), EvidenceError>;
    fn sync_file(&mut self, file: &File) -> Result<(), EvidenceError>;
    fn publish(&mut self, temp: &Path, formal: &Path) -> Result<(), PublishError>;
    fn flush_root(&mut self, root: &DirectoryGuard) -> Result<(), EvidenceError>;
}

struct RealStoreIdIo;

impl StoreIdIo for RealStoreIdIo {
    fn fill_random(&mut self, bytes: &mut [u8]) -> Result<(), EvidenceError> {
        getrandom::fill(bytes).map_err(|_| EvidenceError::Encryption)
    }

    fn write_all(&mut self, file: &mut File, bytes: &[u8]) -> Result<(), EvidenceError> {
        file.write_all(bytes).map_err(|_| EvidenceError::Io)
    }

    fn sync_file(&mut self, file: &File) -> Result<(), EvidenceError> {
        file.sync_all().map_err(|_| EvidenceError::Io)
    }

    fn publish(&mut self, temp: &Path, formal: &Path) -> Result<(), PublishError> {
        publish_new_file(temp, formal)
    }

    fn flush_root(&mut self, root: &DirectoryGuard) -> Result<(), EvidenceError> {
        flush_directory_guard(root)
    }
}

fn ensure_store_id(root: &DirectoryGuard) -> Result<String, EvidenceError> {
    ensure_store_id_with(root, &mut RealStoreIdIo)
}

fn ensure_store_id_with(
    root: &DirectoryGuard,
    io: &mut impl StoreIdIo,
) -> Result<String, EvidenceError> {
    match io.read_store_id(&root.canonical_path) {
        Ok(store_id) => {
            io.flush_root(root)?;
            return Ok(store_id);
        }
        Err(StoreIdReadError::NotFound(_) | StoreIdReadError::TransientIo(_)) => {}
        Err(error) => return Err(error.into_evidence_error()),
    }

    let formal_path = root.canonical_path.join(STORE_ID_FILE);
    for _ in 0..STORE_ID_CREATE_ATTEMPTS {
        let mut id_random = [0_u8; 16];
        io.fill_random(&mut id_random)?;
        let store_id = hex_digest(&id_random);
        debug_assert!(is_strict_store_id(store_id.as_bytes()));

        let mut suffix_random = [0_u8; 8];
        io.fill_random(&mut suffix_random)?;
        let temp_path = root.canonical_path.join(format!(
            "{STORE_ID_FILE}.tmp-{}",
            hex_digest(&suffix_random)
        ));
        let mut temp_file = match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp_path)
        {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(_) => return Err(EvidenceError::Io),
        };

        let prepared = io
            .write_all(&mut temp_file, store_id.as_bytes())
            .and_then(|()| io.sync_file(&temp_file));
        drop(temp_file);
        if let Err(error) = prepared {
            let _ = fs::remove_file(&temp_path);
            return Err(error);
        }

        match io.publish(&temp_path, &formal_path) {
            Ok(()) => {
                io.flush_root(root)?;
                return Ok(store_id);
            }
            Err(PublishError::DestinationExists) => {
                fs::remove_file(&temp_path).map_err(|_| EvidenceError::Io)?;
                let winner = read_store_id_with_retry(&root.canonical_path, io)?;
                io.flush_root(root)?;
                return Ok(winner);
            }
            Err(PublishError::Io) => {
                let _ = fs::remove_file(&temp_path);
                return Err(EvidenceError::Io);
            }
        }
    }
    Err(EvidenceError::Io)
}

fn read_store_id_with_retry(root: &Path, io: &mut impl StoreIdIo) -> Result<String, EvidenceError> {
    let deadline = Instant::now() + STORE_ID_READ_BUSY_TIMEOUT;
    for attempt in 0..STORE_ID_READ_ATTEMPTS {
        if attempt > 0 && Instant::now() >= deadline {
            return Err(EvidenceError::Io);
        }
        match io.read_store_id(root) {
            Ok(store_id) => return Ok(store_id),
            Err(StoreIdReadError::NotFound(_) | StoreIdReadError::TransientIo(_)) => {
                if attempt + 1 >= STORE_ID_READ_ATTEMPTS {
                    return Err(EvidenceError::Io);
                }
                let remaining = deadline.saturating_duration_since(Instant::now());
                if remaining.is_zero() {
                    return Err(EvidenceError::Io);
                }
                std::thread::sleep(STORE_ID_READ_BACKOFF.min(remaining));
            }
            Err(error) => return Err(error.into_evidence_error()),
        }
    }
    Err(EvidenceError::Io)
}

fn read_store_id(root: &Path) -> Result<String, StoreIdReadError> {
    let identity_path = root.join(STORE_ID_FILE);
    let mut file = open_store_id_file(&identity_path)?;
    let mut bytes = Vec::with_capacity(STORE_ID_BYTES + 1);
    Read::by_ref(&mut file)
        .take((STORE_ID_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(classify_store_id_io_error)?;
    if !is_strict_store_id(&bytes) {
        return Err(StoreIdReadError::InvalidIdentity);
    }
    String::from_utf8(bytes).map_err(|_| StoreIdReadError::InvalidIdentity)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct StoreIdIoError {
    kind: std::io::ErrorKind,
    raw_os_error: Option<i32>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum StoreIdReadError {
    NotFound(StoreIdIoError),
    TransientIo(StoreIdIoError),
    PermanentIo(StoreIdIoError),
    InvalidIdentity,
    UnsafePath,
}

impl StoreIdReadError {
    fn into_evidence_error(self) -> EvidenceError {
        match self {
            Self::NotFound(_) => EvidenceError::NotFound,
            Self::TransientIo(_) | Self::PermanentIo(_) => EvidenceError::Io,
            Self::InvalidIdentity => EvidenceError::InvalidIdentity,
            Self::UnsafePath => EvidenceError::UnsafePath,
        }
    }
}

fn classify_store_id_io_error(error: std::io::Error) -> StoreIdReadError {
    let details = StoreIdIoError {
        kind: error.kind(),
        raw_os_error: error.raw_os_error(),
    };
    if error.kind() == std::io::ErrorKind::NotFound {
        return StoreIdReadError::NotFound(details);
    }
    #[cfg(windows)]
    if error.raw_os_error() == Some(windows_sys::Win32::Foundation::ERROR_SHARING_VIOLATION as i32)
    {
        return StoreIdReadError::TransientIo(details);
    }
    StoreIdReadError::PermanentIo(details)
}

fn is_strict_store_id(bytes: &[u8]) -> bool {
    bytes.len() == STORE_ID_BYTES
        && bytes
            .iter()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(byte))
}

#[cfg(windows)]
fn open_store_id_file(path: &Path) -> Result<File, StoreIdReadError> {
    use std::os::windows::fs::OpenOptionsExt;

    use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ};

    let file = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .map_err(classify_store_id_io_error)?;
    let metadata = file.metadata().map_err(classify_store_id_io_error)?;
    if !metadata.is_file() || is_reparse_point(&metadata) {
        return Err(StoreIdReadError::UnsafePath);
    }
    Ok(file)
}

#[cfg(unix)]
fn open_store_id_file(path: &Path) -> Result<File, StoreIdReadError> {
    use std::os::unix::fs::OpenOptionsExt;

    if fs::symlink_metadata(path)
        .map_err(classify_store_id_io_error)?
        .file_type()
        .is_symlink()
    {
        return Err(StoreIdReadError::UnsafePath);
    }
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path)
        .map_err(classify_store_id_io_error)?;
    if !file
        .metadata()
        .map_err(classify_store_id_io_error)?
        .is_file()
    {
        return Err(StoreIdReadError::UnsafePath);
    }
    Ok(file)
}

#[cfg(not(any(windows, unix)))]
fn open_store_id_file(path: &Path) -> Result<File, StoreIdReadError> {
    reject_reparse_point(path).map_err(|error| match error {
        EvidenceError::NotFound => StoreIdReadError::NotFound(StoreIdIoError {
            kind: std::io::ErrorKind::NotFound,
            raw_os_error: None,
        }),
        EvidenceError::UnsafePath => StoreIdReadError::UnsafePath,
        _ => StoreIdReadError::PermanentIo(StoreIdIoError {
            kind: std::io::ErrorKind::Other,
            raw_os_error: None,
        }),
    })?;
    let file = File::open(path).map_err(classify_store_id_io_error)?;
    if !file
        .metadata()
        .map_err(classify_store_id_io_error)?
        .is_file()
    {
        return Err(StoreIdReadError::UnsafePath);
    }
    Ok(file)
}

fn finish_created_publish(
    prepared: &mut PreparedObject,
    mut flush: impl FnMut(&Path) -> Result<(), EvidenceError>,
) -> Result<(), EvidenceError> {
    let parent = prepared
        .final_path
        .parent()
        .ok_or(EvidenceError::UnsafePath)?;
    flush(parent)
}

fn finish_existing_publish(
    prepared: &mut PreparedObject,
    validation: Result<(), EvidenceError>,
    mut flush: impl FnMut(&Path) -> Result<(), EvidenceError>,
) -> Result<bool, EvidenceError> {
    fs::remove_file(&prepared.temp_path).map_err(|_| EvidenceError::Io)?;
    validation?;
    let parent = prepared
        .final_path
        .parent()
        .ok_or(EvidenceError::UnsafePath)?;
    flush(parent)?;
    Ok(false)
}

fn confirm_directory_entry(
    path: &Path,
    mut flush: impl FnMut(&Path) -> Result<(), EvidenceError>,
) -> Result<(), EvidenceError> {
    flush(path.parent().ok_or(EvidenceError::UnsafePath)?)
}

pub(crate) struct PreparedObject {
    temp_path: PathBuf,
    final_path: PathBuf,
    pub(crate) ciphertext_size: u64,
    _directory_guards: Vec<DirectoryGuard>,
}

struct VerifiedObjectPath {
    path: PathBuf,
    directory_guards: Vec<DirectoryGuard>,
}

pub(crate) struct DecryptedObject {
    pub(crate) plaintext: SensitiveBytes,
    pub(crate) ciphertext_size: u64,
}

impl Drop for PreparedObject {
    fn drop(&mut self) {
        if self.temp_path.exists() {
            let _ = fs::remove_file(&self.temp_path);
        }
    }
}

fn validate_component(value: &str) -> Result<(), EvidenceError> {
    if value.is_empty()
        || value.len() > MAX_PATH_COMPONENT_BYTES
        || value == "."
        || value == ".."
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
    {
        return Err(EvidenceError::InvalidIdentity);
    }
    Ok(())
}

fn validate_raw_identity(value: &str) -> Result<(), EvidenceError> {
    if value.trim().is_empty() {
        Err(EvidenceError::InvalidIdentity)
    } else {
        Ok(())
    }
}

fn derive_identity_component(domain: &[u8], value: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(domain);
    hasher.update((value.len() as u64).to_le_bytes());
    hasher.update(value.as_bytes());
    hex_digest(&hasher.finalize())
}

fn append_length_prefixed(buffer: &mut Vec<u8>, value: &[u8]) {
    buffer.extend_from_slice(&(value.len() as u64).to_le_bytes());
    buffer.extend_from_slice(value);
}

fn hex_digest(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn canonical_path_fingerprint(path: &Path) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"hippoark/evidence-store-binding/canonical-root/v1");
    update_path_fingerprint(&mut hasher, path);
    hex_digest(&hasher.finalize())
}

#[cfg(windows)]
fn update_path_fingerprint(hasher: &mut Sha256, path: &Path) {
    use std::os::windows::ffi::OsStrExt;

    hasher.update(b"windows-utf16le");
    for unit in path.as_os_str().encode_wide() {
        hasher.update(unit.to_le_bytes());
    }
}

#[cfg(unix)]
fn update_path_fingerprint(hasher: &mut Sha256, path: &Path) {
    use std::os::unix::ffi::OsStrExt;

    hasher.update(b"unix-osstr-bytes");
    hasher.update(path.as_os_str().as_bytes());
}

#[cfg(not(any(windows, unix)))]
fn update_path_fingerprint(hasher: &mut Sha256, path: &Path) {
    hasher.update(b"rust-osstr-encoded-bytes");
    hasher.update(path.as_os_str().as_encoded_bytes());
}

fn unique_temp_path(path: &Path) -> Result<PathBuf, EvidenceError> {
    let name = path.file_name().ok_or(EvidenceError::UnsafePath)?;
    for _ in 0..16 {
        let mut random = [0_u8; 8];
        getrandom::fill(&mut random).map_err(|_| EvidenceError::Encryption)?;
        let suffix = hex_digest(&random);
        let mut temp_name = name.to_os_string();
        temp_name.push(format!(".tmp-{suffix}"));
        let candidate = path.with_file_name(temp_name);
        if !candidate.exists() {
            return Ok(candidate);
        }
    }
    Err(EvidenceError::Io)
}

pub(crate) struct DirectoryGuard {
    file: File,
    canonical_path: PathBuf,
}

trait DirectoryEntryIo: Send + Sync {
    fn flush_parent(&self, parent: &Path) -> Result<(), EvidenceError>;
}

struct RealDirectoryEntryIo;

impl DirectoryEntryIo for RealDirectoryEntryIo {
    fn flush_parent(&self, parent: &Path) -> Result<(), EvidenceError> {
        flush_parent_directory(parent)
    }
}

impl DirectoryGuard {
    pub(crate) fn canonical_path(&self) -> &Path {
        &self.canonical_path
    }
}

fn ensure_safe_directory(
    root: &Path,
    path: &Path,
    create: bool,
    directory_io: &dyn DirectoryEntryIo,
) -> Result<DirectoryGuard, EvidenceError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => {
            if !metadata.is_dir() || is_reparse_point(&metadata) {
                return Err(EvidenceError::UnsafePath);
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound && create => {
            match fs::create_dir(path) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(_) => return Err(EvidenceError::Io),
            }
            reject_reparse_point(path)?;
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(EvidenceError::NotFound);
        }
        Err(_) => return Err(EvidenceError::Io),
    }

    let guard = open_directory_guard(path)?;
    if !guard.canonical_path.starts_with(root) {
        return Err(EvidenceError::UnsafePath);
    }
    if create {
        confirm_directory_entry(path, |parent| directory_io.flush_parent(parent))?;
    }
    Ok(guard)
}

fn reject_reparse_ancestors(path: &Path) -> Result<(), EvidenceError> {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|_| EvidenceError::Io)?
            .join(path)
    };
    for ancestor in absolute.ancestors() {
        if ancestor.as_os_str().is_empty() {
            continue;
        }
        let metadata = fs::symlink_metadata(ancestor).map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                EvidenceError::NotFound
            } else {
                EvidenceError::Io
            }
        })?;
        if is_reparse_point(&metadata) {
            return Err(EvidenceError::UnsafePath);
        }
    }
    Ok(())
}

#[cfg(windows)]
fn open_directory_guard(path: &Path) -> Result<DirectoryGuard, EvidenceError> {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;
    use std::ptr::null_mut;

    use windows_sys::Win32::Storage::FileSystem::{
        FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ,
        FILE_SHARE_WRITE, GetFinalPathNameByHandleW,
    };

    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                EvidenceError::NotFound
            } else {
                EvidenceError::Io
            }
        })?;
    let metadata = file.metadata().map_err(|_| EvidenceError::Io)?;
    if !metadata.is_dir() || is_reparse_point(&metadata) {
        return Err(EvidenceError::UnsafePath);
    }

    // SAFETY: file owns a live directory handle and both calls use valid buffers.
    let required =
        unsafe { GetFinalPathNameByHandleW(file.as_raw_handle().cast(), null_mut(), 0, 0) };
    if required == 0 {
        return Err(EvidenceError::Io);
    }
    let mut path_buffer = vec![0_u16; required as usize];
    // SAFETY: path_buffer has the capacity reported by the first call.
    let written = unsafe {
        GetFinalPathNameByHandleW(
            file.as_raw_handle().cast(),
            path_buffer.as_mut_ptr(),
            required,
            0,
        )
    };
    if written == 0 || written >= required {
        return Err(EvidenceError::Io);
    }
    path_buffer.truncate(written as usize);
    let canonical_path = PathBuf::from(OsString::from_wide(&path_buffer));
    Ok(DirectoryGuard {
        file,
        canonical_path,
    })
}

#[cfg(not(windows))]
fn open_directory_guard(path: &Path) -> Result<DirectoryGuard, EvidenceError> {
    reject_reparse_point(path)?;
    let file = File::open(path).map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            EvidenceError::NotFound
        } else {
            EvidenceError::Io
        }
    })?;
    if !file.metadata().map_err(|_| EvidenceError::Io)?.is_dir() {
        return Err(EvidenceError::UnsafePath);
    }
    Ok(DirectoryGuard {
        file,
        canonical_path: path.canonicalize().map_err(|_| EvidenceError::Io)?,
    })
}

fn reject_reparse_point(path: &Path) -> Result<(), EvidenceError> {
    let metadata = fs::symlink_metadata(path).map_err(|_| EvidenceError::Io)?;
    if is_reparse_point(&metadata) {
        Err(EvidenceError::UnsafePath)
    } else {
        Ok(())
    }
}

#[cfg(windows)]
fn is_reparse_point(metadata: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;

    metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

#[cfg(not(windows))]
fn is_reparse_point(metadata: &fs::Metadata) -> bool {
    metadata.file_type().is_symlink()
}

enum PublishError {
    DestinationExists,
    Io,
}

#[cfg(windows)]
fn publish_new_file(temp_path: &Path, path: &Path) -> Result<(), PublishError> {
    use std::io;
    use std::iter;
    use std::os::windows::ffi::OsStrExt;

    use windows_sys::Win32::Foundation::{ERROR_ALREADY_EXISTS, ERROR_FILE_EXISTS};
    use windows_sys::Win32::Storage::FileSystem::{MOVEFILE_WRITE_THROUGH, MoveFileExW};

    let temp_wide = temp_path
        .as_os_str()
        .encode_wide()
        .chain(iter::once(0))
        .collect::<Vec<_>>();
    let path_wide = path
        .as_os_str()
        .encode_wide()
        .chain(iter::once(0))
        .collect::<Vec<_>>();
    // SAFETY: paths are live NUL-terminated UTF-16 buffers. No replace flag is
    // supplied, so a competing committed object cannot be overwritten.
    let moved = unsafe {
        MoveFileExW(
            temp_wide.as_ptr(),
            path_wide.as_ptr(),
            MOVEFILE_WRITE_THROUGH,
        )
    };
    if moved != 0 {
        return Ok(());
    }
    match io::Error::last_os_error().raw_os_error() {
        Some(code) if code == ERROR_ALREADY_EXISTS as i32 || code == ERROR_FILE_EXISTS as i32 => {
            Err(PublishError::DestinationExists)
        }
        _ => Err(PublishError::Io),
    }
}

#[cfg(not(windows))]
fn publish_new_file(temp_path: &Path, path: &Path) -> Result<(), PublishError> {
    match fs::hard_link(temp_path, path) {
        Ok(()) => {
            fs::remove_file(temp_path).map_err(|_| PublishError::Io)?;
            Ok(())
        }
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            Err(PublishError::DestinationExists)
        }
        Err(_) => Err(PublishError::Io),
    }
}

#[cfg(windows)]
fn flush_parent_directory(parent: &Path) -> Result<(), EvidenceError> {
    let directory = open_directory_guard(parent)?;
    flush_directory_guard(&directory)
}

#[cfg(windows)]
fn flush_directory_guard(directory: &DirectoryGuard) -> Result<(), EvidenceError> {
    use std::os::windows::io::AsRawHandle;

    use windows_sys::Win32::Storage::FileSystem::FlushFileBuffers;

    // SAFETY: directory owns a valid writable directory handle.
    let flushed = unsafe { FlushFileBuffers(directory.file.as_raw_handle().cast()) };
    if flushed == 0 {
        Err(EvidenceError::Io)
    } else {
        Ok(())
    }
}

#[cfg(not(windows))]
fn flush_parent_directory(parent: &Path) -> Result<(), EvidenceError> {
    let directory = open_directory_guard(parent)?;
    flush_directory_guard(&directory)
}

#[cfg(not(windows))]
fn flush_directory_guard(directory: &DirectoryGuard) -> Result<(), EvidenceError> {
    directory.file.sync_all().map_err(|_| EvidenceError::Io)
}

#[cfg(test)]
mod unit_tests {
    use std::cell::Cell;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Barrier};
    use std::thread;

    use super::*;
    use hippo_secrets::{KeyPurpose, KeySource, TestKeySource, derive_key};

    struct FailTwiceDirectoryIo {
        target_parent: PathBuf,
        target_calls: AtomicUsize,
    }

    impl FailTwiceDirectoryIo {
        fn new(target_parent: PathBuf) -> Self {
            Self {
                target_parent,
                target_calls: AtomicUsize::new(0),
            }
        }

        fn target_calls(&self) -> usize {
            self.target_calls.load(Ordering::SeqCst)
        }
    }

    impl DirectoryEntryIo for FailTwiceDirectoryIo {
        fn flush_parent(&self, parent: &Path) -> Result<(), EvidenceError> {
            if parent == self.target_parent {
                let call = self.target_calls.fetch_add(1, Ordering::SeqCst);
                if call < 2 {
                    return Err(EvidenceError::Io);
                }
            }
            flush_parent_directory(parent)
        }
    }

    #[test]
    fn failed_directory_flush_leaves_a_visible_object_for_reconciliation() {
        let directory = tempfile::tempdir().unwrap();
        let final_path = directory.path().join("chunk.hpae");
        fs::write(&final_path, b"ciphertext").unwrap();
        let mut prepared = PreparedObject {
            temp_path: directory.path().join("already-moved.tmp"),
            final_path: final_path.clone(),
            ciphertext_size: 10,
            _directory_guards: Vec::new(),
        };
        let calls = Cell::new(0);

        let result = finish_created_publish(&mut prepared, |_| {
            let call = calls.get();
            calls.set(call + 1);
            if call == 0 {
                Err(EvidenceError::Io)
            } else {
                Ok(())
            }
        });

        assert_eq!(result, Err(EvidenceError::Io));
        assert!(final_path.exists());
        assert_eq!(calls.get(), 1);
    }

    #[test]
    fn authenticated_object_with_empty_plaintext_is_rejected_on_read() {
        let directory = tempfile::tempdir().unwrap();
        let root = ObjectStore::bootstrap_root(directory.path(), "evidence").unwrap();
        let source = TestKeySource::new([0x71; 32]);
        let master = source.load_or_create().unwrap();
        let key = derive_key(&master, KeyPurpose::Evidence).unwrap();
        let store = ObjectStore::open(&root, EvidenceCodec::new(key)).unwrap();
        let subject = SubjectId::parse("subject-a").unwrap();
        let identity = ObjectIdentity::new(&subject, "session-a", 0).unwrap();
        let mut prepared = store.prepare(&identity, b"").unwrap();
        assert!(
            store
                .publish(&mut prepared, &identity, &hex_digest(&Sha256::digest(b"")))
                .unwrap()
        );

        let result = store.read(&identity);

        assert!(matches!(result, Err(EvidenceError::InvalidObject)));
    }

    #[test]
    fn bounded_ciphertext_buffer_is_zeroizing_on_every_exit_path() {
        let mut reader = std::io::Cursor::new(b"ciphertext".to_vec());

        let bytes = read_bounded_object(&mut reader).unwrap();
        let _: &SensitiveBytes = &bytes;
    }

    #[test]
    fn root_bootstrap_reflushes_an_existing_entry_before_binding_or_commit() {
        let directory = tempfile::tempdir().unwrap();
        let ledger_path = directory.path().join("authoritative.db");
        let source = TestKeySource::new([0x73; 32]);
        let ledger = crate::Ledger::open(&ledger_path, &source).unwrap();
        let calls = AtomicUsize::new(0);

        for _ in 0..2 {
            let result =
                ObjectStore::bootstrap_root_guard_with(directory.path(), "evidence", |parent| {
                    let call = calls.fetch_add(1, Ordering::SeqCst);
                    if call < 2 {
                        Err(EvidenceError::Io)
                    } else {
                        flush_directory_guard(parent)
                    }
                });
            assert!(matches!(result, Err(EvidenceError::Io)));
            assert_eq!(evidence_binding_count(&ledger), 0);
        }

        let root_guard =
            ObjectStore::bootstrap_root_guard_with(directory.path(), "evidence", |parent| {
                calls.fetch_add(1, Ordering::SeqCst);
                flush_directory_guard(parent)
            })
            .unwrap();
        let field = crate::FieldEvidence::open(
            &ledger_path,
            crate::EvidenceRoot { guard: root_guard },
            &source,
        )
        .unwrap();
        let subject = SubjectId::parse("老人-01").unwrap();
        field.insert_subject(&subject).unwrap();
        field
            .start_recording_session(&subject, "录音/一", "root-retry-session")
            .unwrap();
        field
            .commit_recording_chunk(&subject, "录音/一", 0, b"root-retry-audio")
            .unwrap();

        assert_eq!(calls.load(Ordering::SeqCst), 3);
        assert_eq!(evidence_binding_count(&ledger), 1);
        assert_eq!(
            field
                .read_recording_chunk(&subject, "录音/一", 0)
                .unwrap()
                .plaintext(),
            b"root-retry-audio"
        );
    }

    #[test]
    fn objects_subject_and_session_retries_reflush_before_ledger_insert() {
        for target_level in 0..3 {
            assert_directory_retry_blocks_ledger_insert(target_level);
        }
    }

    #[test]
    fn authenticated_existing_destination_must_flush_before_reconciliation() {
        let directory = tempfile::tempdir().unwrap();
        let final_path = directory.path().join("chunk.hpae");
        fs::write(&final_path, b"ciphertext").unwrap();
        let mut first = test_prepared_object(directory.path(), &final_path, "first.tmp");
        let first_calls = Cell::new(0);

        let first_result = finish_existing_publish(&mut first, Ok(()), |_| {
            first_calls.set(first_calls.get() + 1);
            Err(EvidenceError::Io)
        });

        assert_eq!(first_result, Err(EvidenceError::Io));
        assert_eq!(first_calls.get(), 1);
        assert!(final_path.exists());
        assert!(!first.temp_path.exists());

        let mut retry = test_prepared_object(directory.path(), &final_path, "retry.tmp");
        let retry_calls = Cell::new(0);
        let retry_result = finish_existing_publish(&mut retry, Ok(()), |_| {
            retry_calls.set(retry_calls.get() + 1);
            Ok(())
        });

        assert_eq!(retry_result, Ok(false));
        assert_eq!(retry_calls.get(), 1);
        assert!(!retry.temp_path.exists());
    }

    #[test]
    fn concurrent_first_bootstrap_converges_on_one_strict_store_id() {
        for round in 0..100 {
            let directory = tempfile::tempdir().unwrap();
            let parent = Arc::new(directory.path().to_path_buf());
            let barrier = Arc::new(Barrier::new(16));
            let handles = (0..16)
                .map(|_| {
                    let parent = Arc::clone(&parent);
                    let barrier = Arc::clone(&barrier);
                    thread::spawn(move || {
                        barrier.wait();
                        ObjectStore::bootstrap_root(parent.as_ref(), "evidence")
                    })
                })
                .collect::<Vec<_>>();

            let roots = handles
                .into_iter()
                .map(|handle| {
                    handle
                        .join()
                        .unwrap()
                        .unwrap_or_else(|error| panic!("bootstrap round {round}: {error:?}"))
                })
                .collect::<Vec<_>>();

            assert!(roots.windows(2).all(|pair| pair[0] == pair[1]));
            let root = &roots[0];
            let store_id = fs::read(root.join(STORE_ID_FILE)).unwrap();
            assert!(is_strict_store_id(&store_id));
            let names = fs::read_dir(root)
                .unwrap()
                .map(|entry| entry.unwrap().file_name())
                .collect::<Vec<_>>();
            assert_eq!(
                names,
                [std::ffi::OsString::from(STORE_ID_FILE)],
                "bootstrap round {round} left unexpected files"
            );
        }
    }

    #[test]
    fn existing_store_id_must_be_exactly_32_lowercase_hex_bytes() {
        let invalid_values = [
            Vec::new(),
            b"0123456789abcdef".to_vec(),
            b"ABCDEF0123456789ABCDEF0123456789".to_vec(),
            b"0123456789abcdef0123456789abcdef0".to_vec(),
            b"0123456789abcdef0123456789abcdef\n".to_vec(),
        ];

        for (index, value) in invalid_values.into_iter().enumerate() {
            let directory = tempfile::tempdir().unwrap();
            let root_name = format!("evidence-{index}");
            let root = directory.path().join(&root_name);
            fs::create_dir(&root).unwrap();
            fs::write(root.join(STORE_ID_FILE), value).unwrap();

            assert!(matches!(
                ObjectStore::bootstrap_root(directory.path(), &root_name),
                Err(EvidenceError::InvalidIdentity)
            ));
            assert_eq!(store_id_temp_count(&root), 0);
        }
    }

    #[cfg(windows)]
    #[test]
    fn windows_store_id_read_classifies_only_sharing_violations_as_transient() {
        use windows_sys::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_SHARING_VIOLATION};

        let sharing_code = ERROR_SHARING_VIOLATION as i32;
        let sharing_error = std::io::Error::from_raw_os_error(sharing_code);
        assert_eq!(
            classify_store_id_io_error(sharing_error),
            StoreIdReadError::TransientIo(StoreIdIoError {
                kind: std::io::Error::from_raw_os_error(sharing_code).kind(),
                raw_os_error: Some(sharing_code),
            })
        );

        let access_denied_code = ERROR_ACCESS_DENIED as i32;
        let access_denied_error = std::io::Error::from_raw_os_error(access_denied_code);
        assert_eq!(
            classify_store_id_io_error(access_denied_error),
            StoreIdReadError::PermanentIo(StoreIdIoError {
                kind: std::io::Error::from_raw_os_error(access_denied_code).kind(),
                raw_os_error: Some(access_denied_code),
            })
        );
    }

    #[test]
    fn transient_initial_read_publishes_a_candidate_then_converges_on_the_winner() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().join("evidence");
        fs::create_dir(&root).unwrap();
        let guard = open_directory_guard(&root).unwrap();
        let mut io = FaultStoreIdIo::new(StoreIdFault::TransientThenWinner);

        let store_id = ensure_store_id_with(&guard, &mut io).unwrap();

        assert_eq!(store_id, TEST_WINNER_STORE_ID);
        assert_eq!(io.read_calls, 2);
        assert_eq!(io.publish_calls, 1);
        assert_eq!(io.flush_calls, 1);
        assert_eq!(store_id_temp_count(&root), 0);
        assert_eq!(
            fs::read(root.join(STORE_ID_FILE)).unwrap(),
            store_id.as_bytes()
        );
    }

    #[test]
    fn persistent_transient_winner_read_is_bounded_and_cleans_the_candidate() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().join("evidence");
        fs::create_dir(&root).unwrap();
        let guard = open_directory_guard(&root).unwrap();
        let mut io = FaultStoreIdIo::new(StoreIdFault::TransientForever);

        assert_eq!(
            ensure_store_id_with(&guard, &mut io),
            Err(EvidenceError::Io)
        );
        assert!(io.read_calls > 1);
        assert!(io.read_calls <= STORE_ID_READ_ATTEMPTS + 1);
        assert_eq!(io.publish_calls, 1);
        assert_eq!(store_id_temp_count(&root), 0);
    }

    #[test]
    fn permanent_io_and_invalid_initial_reads_do_not_create_or_retry() {
        for fault in [StoreIdFault::PermanentRead, StoreIdFault::InvalidRead] {
            let directory = tempfile::tempdir().unwrap();
            let root = directory.path().join("evidence");
            fs::create_dir(&root).unwrap();
            let guard = open_directory_guard(&root).unwrap();
            let mut io = FaultStoreIdIo::new(fault);

            assert!(ensure_store_id_with(&guard, &mut io).is_err());
            assert_eq!(io.read_calls, 1);
            assert_eq!(io.publish_calls, 0);
            assert_eq!(store_id_temp_count(&root), 0);
            assert!(fs::read_dir(&root).unwrap().next().is_none());
        }
    }

    #[test]
    fn winner_retry_does_not_hide_permanent_io_or_invalid_identity() {
        for (fault, expected) in [
            (StoreIdFault::PermanentAfterDestination, EvidenceError::Io),
            (
                StoreIdFault::InvalidAfterDestination,
                EvidenceError::InvalidIdentity,
            ),
        ] {
            let directory = tempfile::tempdir().unwrap();
            let root = directory.path().join("evidence");
            fs::create_dir(&root).unwrap();
            let guard = open_directory_guard(&root).unwrap();
            let mut io = FaultStoreIdIo::new(fault);

            assert_eq!(ensure_store_id_with(&guard, &mut io), Err(expected));
            assert_eq!(io.read_calls, 2);
            assert_eq!(io.publish_calls, 1);
            assert_eq!(store_id_temp_count(&root), 0);
        }
    }

    #[test]
    fn store_id_creation_faults_never_leave_formal_or_temporary_files() {
        for fault in [
            StoreIdFault::Random,
            StoreIdFault::Write,
            StoreIdFault::Sync,
            StoreIdFault::Publish,
        ] {
            let directory = tempfile::tempdir().unwrap();
            let root = directory.path().join("evidence");
            fs::create_dir(&root).unwrap();
            let guard = open_directory_guard(&root).unwrap();
            let mut io = FaultStoreIdIo::new(fault);

            assert!(ensure_store_id_with(&guard, &mut io).is_err());
            assert!(fs::read_dir(&root).unwrap().next().is_none());
        }
    }

    #[test]
    fn store_id_recovers_after_publish_succeeds_but_first_root_flush_fails() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().join("evidence");
        fs::create_dir(&root).unwrap();
        let guard = open_directory_guard(&root).unwrap();
        let mut io = FaultStoreIdIo::new(StoreIdFault::FlushOnce);

        assert_eq!(
            ensure_store_id_with(&guard, &mut io),
            Err(EvidenceError::Io)
        );
        let persisted = fs::read(root.join(STORE_ID_FILE)).unwrap();
        assert!(is_strict_store_id(&persisted));
        assert_eq!(ensure_store_id(&guard).unwrap().as_bytes(), persisted);
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
    }

    #[derive(Clone, Copy, Eq, PartialEq)]
    enum StoreIdFault {
        Random,
        Write,
        Sync,
        Publish,
        FlushOnce,
        TransientThenWinner,
        TransientForever,
        PermanentRead,
        InvalidRead,
        PermanentAfterDestination,
        InvalidAfterDestination,
    }

    struct FaultStoreIdIo {
        fault: StoreIdFault,
        flush_calls: usize,
        read_calls: usize,
        publish_calls: usize,
    }

    impl FaultStoreIdIo {
        fn new(fault: StoreIdFault) -> Self {
            Self {
                fault,
                flush_calls: 0,
                read_calls: 0,
                publish_calls: 0,
            }
        }
    }

    impl StoreIdIo for FaultStoreIdIo {
        fn read_store_id(&mut self, root: &Path) -> Result<String, StoreIdReadError> {
            self.read_calls += 1;
            match self.fault {
                StoreIdFault::TransientThenWinner if self.read_calls == 1 => {
                    Err(test_store_id_read_error(true, 32))
                }
                StoreIdFault::TransientForever => Err(test_store_id_read_error(true, 32)),
                StoreIdFault::PermanentRead => Err(test_store_id_read_error(false, 5)),
                StoreIdFault::InvalidRead => Err(StoreIdReadError::InvalidIdentity),
                StoreIdFault::PermanentAfterDestination if self.read_calls > 1 => {
                    Err(test_store_id_read_error(false, 5))
                }
                StoreIdFault::InvalidAfterDestination if self.read_calls > 1 => {
                    Err(StoreIdReadError::InvalidIdentity)
                }
                _ => read_store_id(root),
            }
        }

        fn fill_random(&mut self, bytes: &mut [u8]) -> Result<(), EvidenceError> {
            if self.fault == StoreIdFault::Random {
                return Err(EvidenceError::Encryption);
            }
            bytes.fill(if bytes.len() == 16 { 0xab } else { 0xcd });
            Ok(())
        }

        fn write_all(&mut self, file: &mut File, bytes: &[u8]) -> Result<(), EvidenceError> {
            if self.fault == StoreIdFault::Write {
                file.write_all(&bytes[..8]).unwrap();
                return Err(EvidenceError::Io);
            }
            file.write_all(bytes).map_err(|_| EvidenceError::Io)
        }

        fn sync_file(&mut self, file: &File) -> Result<(), EvidenceError> {
            if self.fault == StoreIdFault::Sync {
                return Err(EvidenceError::Io);
            }
            file.sync_all().map_err(|_| EvidenceError::Io)
        }

        fn publish(&mut self, temp: &Path, formal: &Path) -> Result<(), PublishError> {
            self.publish_calls += 1;
            if self.fault == StoreIdFault::Publish {
                return Err(PublishError::Io);
            }
            if matches!(
                self.fault,
                StoreIdFault::TransientThenWinner
                    | StoreIdFault::TransientForever
                    | StoreIdFault::PermanentAfterDestination
                    | StoreIdFault::InvalidAfterDestination
            ) {
                let formal_bytes = if self.fault == StoreIdFault::InvalidAfterDestination {
                    b"invalid".as_slice()
                } else {
                    TEST_WINNER_STORE_ID.as_bytes()
                };
                fs::write(formal, formal_bytes).unwrap();
                return Err(PublishError::DestinationExists);
            }
            publish_new_file(temp, formal)
        }

        fn flush_root(&mut self, root: &DirectoryGuard) -> Result<(), EvidenceError> {
            let call = self.flush_calls;
            self.flush_calls += 1;
            if self.fault == StoreIdFault::FlushOnce && call == 0 {
                return Err(EvidenceError::Io);
            }
            flush_directory_guard(root)
        }
    }

    const TEST_WINNER_STORE_ID: &str = "0123456789abcdef0123456789abcdef";

    fn test_store_id_read_error(transient: bool, raw_os_error: i32) -> StoreIdReadError {
        let details = StoreIdIoError {
            kind: std::io::Error::from_raw_os_error(raw_os_error).kind(),
            raw_os_error: Some(raw_os_error),
        };
        if transient {
            StoreIdReadError::TransientIo(details)
        } else {
            StoreIdReadError::PermanentIo(details)
        }
    }

    fn store_id_temp_count(root: &Path) -> usize {
        fs::read_dir(root)
            .unwrap()
            .filter_map(Result::ok)
            .filter(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with(&format!("{STORE_ID_FILE}.tmp-"))
            })
            .count()
    }

    fn assert_directory_retry_blocks_ledger_insert(target_level: usize) {
        let directory = tempfile::tempdir().unwrap();
        let root = ObjectStore::bootstrap_root(directory.path(), "evidence").unwrap();
        let subject = SubjectId::parse("老人/a").unwrap();
        let session = "录音 session/一";
        let identity = ObjectIdentity::new(&subject, session, 0).unwrap();
        let objects = root.join("objects");
        let subject_directory = objects.join(identity.subject_component());
        let session_directory = subject_directory.join(identity.session_component());
        let directories = [&objects, &subject_directory, &session_directory];
        for path in directories.iter().take(target_level) {
            fs::create_dir(path).unwrap();
        }

        let target = directories[target_level];
        let target_parent = target.parent().unwrap().to_path_buf();
        let controller = Arc::new(FailTwiceDirectoryIo::new(target_parent));
        let directory_io: Arc<dyn DirectoryEntryIo> = controller.clone();
        let source = TestKeySource::new([0x74; 32]);
        let master = source.load_or_create().unwrap();
        let evidence_key = derive_key(&master, KeyPurpose::Evidence).unwrap();
        let root_guard = ObjectStore::open_root_guard(&root).unwrap();
        let evidence = EvidenceStore::open_with_root_guard_and_directory_io(
            root_guard,
            evidence_key,
            directory_io,
        )
        .unwrap();
        let ledger_path = directory.path().join("authoritative.db");
        let ledger = crate::Ledger::open(&ledger_path, &source).unwrap();
        ledger.insert_subject(&subject).unwrap();
        ledger
            .start_recording_session(&subject, session, "directory-retry-session")
            .unwrap();

        let first = ledger.commit_recording_chunk(&evidence, &subject, session, 0, b"retry-audio");
        assert!(matches!(
            first,
            Err(crate::RecordingChunkCommitError::Storage)
        ));
        assert!(target.is_dir());
        assert_eq!(ledger.recording_chunk_count(&subject).unwrap(), 0);

        let second = ledger.commit_recording_chunk(&evidence, &subject, session, 0, b"retry-audio");
        assert!(matches!(
            second,
            Err(crate::RecordingChunkCommitError::Storage)
        ));
        assert_eq!(ledger.recording_chunk_count(&subject).unwrap(), 0);

        ledger
            .commit_recording_chunk(&evidence, &subject, session, 0, b"retry-audio")
            .unwrap();
        assert!(controller.target_calls() >= 3);
        assert_eq!(ledger.recording_chunk_count(&subject).unwrap(), 1);
        assert_eq!(
            evidence
                .read_chunk(&subject, session, 0)
                .unwrap()
                .plaintext
                .as_slice(),
            b"retry-audio"
        );
    }

    fn evidence_binding_count(ledger: &crate::Ledger) -> i64 {
        ledger
            .connect_ready()
            .unwrap()
            .query_row("SELECT COUNT(*) FROM evidence_store_binding", [], |row| {
                row.get(0)
            })
            .unwrap()
    }

    fn test_prepared_object(
        directory: &Path,
        final_path: &Path,
        temp_name: &str,
    ) -> PreparedObject {
        let temp_path = directory.join(temp_name);
        fs::write(&temp_path, b"temporary-ciphertext").unwrap();
        PreparedObject {
            temp_path,
            final_path: final_path.to_path_buf(),
            ciphertext_size: 10,
            _directory_guards: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests;
