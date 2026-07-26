use hkdf::Hkdf;
use sha2::Sha256;
use zeroize::Zeroize;

use crate::{
    DerivedKey, MASTER_KEY_LENGTH, MasterKey, MemoryDatabaseKey, RedactedArtifactStorageKey,
    RestrictedRawKey, ReviewApprovalStorageKey, SecretError,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum KeyPurpose {
    Ledger,
    Memory,
    Evidence,
}

impl KeyPurpose {
    pub const fn context(self) -> &'static [u8] {
        match self {
            Self::Ledger => b"hippo-ledger-v1",
            Self::Memory => b"hippo-memory-v1",
            Self::Evidence => b"hippo-evidence-v1",
        }
    }
}

impl TryFrom<&str> for KeyPurpose {
    type Error = SecretError;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        match value.as_bytes() {
            b"hippo-ledger-v1" => Ok(Self::Ledger),
            b"hippo-memory-v1" => Ok(Self::Memory),
            b"hippo-evidence-v1" => Ok(Self::Evidence),
            _ => Err(SecretError::InvalidPurpose),
        }
    }
}

pub fn derive_key(master_key: &MasterKey, purpose: KeyPurpose) -> Result<DerivedKey, SecretError> {
    let mut output = derive_material(master_key, purpose.context())?;
    let derived_key = DerivedKey::new(output);
    output.zeroize();
    Ok(derived_key)
}

pub fn derive_restricted_raw_key(master_key: &MasterKey) -> Result<RestrictedRawKey, SecretError> {
    let mut output = derive_material(master_key, RestrictedRawKey::context())?;
    let key = RestrictedRawKey::new(output);
    output.zeroize();
    Ok(key)
}

pub fn derive_memory_database_key(
    master_key: &MasterKey,
) -> Result<MemoryDatabaseKey, SecretError> {
    let mut output = derive_material(master_key, MemoryDatabaseKey::context())?;
    let key = MemoryDatabaseKey::new(output);
    output.zeroize();
    Ok(key)
}

pub fn derive_redacted_artifact_storage_key(
    master_key: &MasterKey,
) -> Result<RedactedArtifactStorageKey, SecretError> {
    let mut output = derive_material(master_key, RedactedArtifactStorageKey::context())?;
    let key = RedactedArtifactStorageKey::new(output);
    output.zeroize();
    Ok(key)
}

pub fn derive_review_approval_storage_key(
    master_key: &MasterKey,
) -> Result<ReviewApprovalStorageKey, SecretError> {
    let mut output = derive_material(master_key, ReviewApprovalStorageKey::context())?;
    let key = ReviewApprovalStorageKey::new(output);
    output.zeroize();
    Ok(key)
}

fn derive_material(
    master_key: &MasterKey,
    context: &[u8],
) -> Result<[u8; MASTER_KEY_LENGTH], SecretError> {
    let hkdf = Hkdf::<Sha256>::new(None, master_key.as_bytes());
    let mut output = [0_u8; MASTER_KEY_LENGTH];
    hkdf.expand(context, &mut output)
        .map_err(|_| SecretError::InvalidPurpose)?;
    Ok(output)
}
