use std::fmt;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ChunkStatus {
    Committed,
}

#[derive(Clone, Deserialize, Eq, PartialEq, Serialize)]
pub struct RecordingManifest {
    pub plaintext_size: u64,
    pub ciphertext_size: u64,
    pub plaintext_sha256: String,
    pub committed_at: String,
    pub status: ChunkStatus,
}

impl fmt::Debug for RecordingManifest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("RecordingManifest")
            .field("plaintext_size", &self.plaintext_size)
            .field("ciphertext_size", &self.ciphertext_size)
            .field("plaintext_sha256", &"REDACTED")
            .field("committed_at", &self.committed_at)
            .field("status", &self.status)
            .finish()
    }
}

#[derive(Clone, Eq, PartialEq)]
pub struct CommitReceipt {
    pub manifest: RecordingManifest,
}

impl fmt::Debug for CommitReceipt {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("CommitReceipt")
            .field("manifest", &self.manifest)
            .finish()
    }
}
