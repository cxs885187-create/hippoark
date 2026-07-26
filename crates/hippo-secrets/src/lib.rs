mod derive;
mod dpapi;

use std::fmt;
use std::path::{Path, PathBuf};

use thiserror::Error;
use zeroize::{Zeroize, ZeroizeOnDrop};

pub use derive::{
    KeyPurpose, derive_key, derive_memory_database_key, derive_redacted_artifact_storage_key,
    derive_restricted_raw_key, derive_review_approval_storage_key,
};
pub use dpapi::{protect_for_current_user, unprotect_for_current_user};

pub const MASTER_KEY_LENGTH: usize = 32;

#[derive(Error, Debug, Clone, Copy, Eq, PartialEq)]
pub enum SecretError {
    #[error("secret storage I/O failed")]
    StorageIo,
    #[error("secure random generation failed")]
    RandomGeneration,
    #[error("secret protection failed")]
    ProtectionFailed,
    #[error("secret unprotection failed")]
    UnprotectionFailed,
    #[error("protected secret has an invalid length")]
    InvalidKeyLength,
    #[error("secret protection is unsupported on this platform")]
    UnsupportedPlatform,
    #[error("unknown key purpose")]
    InvalidPurpose,
}

#[derive(Clone, Eq, PartialEq, Zeroize, ZeroizeOnDrop)]
pub struct MasterKey([u8; MASTER_KEY_LENGTH]);

impl MasterKey {
    pub(crate) fn from_bytes(bytes: [u8; MASTER_KEY_LENGTH]) -> Self {
        Self(bytes)
    }

    pub(crate) fn as_bytes(&self) -> &[u8; MASTER_KEY_LENGTH] {
        &self.0
    }
}

impl fmt::Debug for MasterKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("MasterKey(REDACTED)")
    }
}

#[derive(Clone, Eq, PartialEq, Zeroize, ZeroizeOnDrop)]
pub struct DerivedKey([u8; MASTER_KEY_LENGTH]);

impl DerivedKey {
    pub(crate) fn new(bytes: [u8; MASTER_KEY_LENGTH]) -> Self {
        Self(bytes)
    }

    pub fn as_bytes(&self) -> &[u8; MASTER_KEY_LENGTH] {
        &self.0
    }
}

impl fmt::Debug for DerivedKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("DerivedKey(REDACTED)")
    }
}

macro_rules! define_purpose_key {
    ($name:ident, $context:literal) => {
        #[derive(Clone, Eq, PartialEq, Zeroize, ZeroizeOnDrop)]
        pub struct $name([u8; MASTER_KEY_LENGTH]);

        impl $name {
            pub const fn context() -> &'static [u8] {
                $context
            }

            pub(crate) fn new(bytes: [u8; MASTER_KEY_LENGTH]) -> Self {
                Self(bytes)
            }

            pub fn as_bytes(&self) -> &[u8; MASTER_KEY_LENGTH] {
                &self.0
            }
        }

        impl fmt::Debug for $name {
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str(concat!(stringify!($name), "(REDACTED)"))
            }
        }
    };
}

define_purpose_key!(RestrictedRawKey, b"hippo-restricted-raw-v1");
define_purpose_key!(MemoryDatabaseKey, b"hippo-memory-v1");
define_purpose_key!(
    RedactedArtifactStorageKey,
    b"hippo-redacted-artifact-storage-v1"
);
define_purpose_key!(
    ReviewApprovalStorageKey,
    b"hippo-review-approval-storage-v1"
);

#[derive(Clone, Eq, PartialEq, Zeroize, ZeroizeOnDrop)]
pub struct ProtectedBlob(Vec<u8>);

impl ProtectedBlob {
    pub fn new(bytes: Vec<u8>) -> Self {
        Self(bytes)
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }
}

impl fmt::Debug for ProtectedBlob {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("ProtectedBlob(REDACTED)")
    }
}

#[cfg_attr(
    not(feature = "test-utils"),
    doc = "Fixed test keys are not part of the production API.\n\n```compile_fail\nuse hippo_secrets::TestKeySource;\n```"
)]
pub trait KeySource {
    fn load_or_create(&self) -> Result<MasterKey, SecretError>;
}

#[derive(Clone, Debug)]
pub struct DpapiKeySource {
    path: PathBuf,
}

impl DpapiKeySource {
    pub fn new(path: impl AsRef<Path>) -> Self {
        Self {
            path: path.as_ref().to_path_buf(),
        }
    }
}

impl KeySource for DpapiKeySource {
    fn load_or_create(&self) -> Result<MasterKey, SecretError> {
        dpapi::load_or_create(&self.path)
    }
}

#[cfg(feature = "test-utils")]
#[derive(Clone, Zeroize, ZeroizeOnDrop)]
pub struct TestKeySource {
    key: [u8; MASTER_KEY_LENGTH],
}

#[cfg(feature = "test-utils")]
impl TestKeySource {
    pub fn new(key: [u8; MASTER_KEY_LENGTH]) -> Self {
        Self { key }
    }
}

#[cfg(feature = "test-utils")]
impl fmt::Debug for TestKeySource {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("TestKeySource(REDACTED)")
    }
}

#[cfg(feature = "test-utils")]
impl KeySource for TestKeySource {
    fn load_or_create(&self) -> Result<MasterKey, SecretError> {
        Ok(MasterKey::from_bytes(self.key))
    }
}
