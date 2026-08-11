#![forbid(unsafe_code)]

mod backup;
mod export;
mod restore;
mod withdrawal;

pub use backup::{BackupArchive, BackupFileManifest, BackupManifest, BackupService};
pub use export::{ExportClaim, ExportFile, ExportPackage, ExportScope, ExportService, FileKind};
pub use restore::{
    MemoryRebuildReport, RestoreIntegrityReport, RestoreReport, restore_into_empty_dir,
};
pub use withdrawal::{
    WithdrawalAction, WithdrawalReport, WithdrawalService, WithdrawalStatus, WithdrawalStep,
    WithdrawalStepStatus,
};

#[derive(Debug, Eq, PartialEq, thiserror::Error)]
pub enum ExportError {
    #[error("unknown subject")]
    UnknownSubject,
    #[error("backup password must not be empty")]
    EmptyBackupPassword,
    #[error("failed to encrypt backup archive")]
    EncryptionFailed,
    #[error("invalid backup password")]
    InvalidBackupPassword,
    #[error("invalid backup archive")]
    InvalidBackupArchive,
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};

    format!("{:x}", Sha256::digest(bytes))
}
