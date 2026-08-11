use aes_gcm::aead::{Aead, Payload};
use aes_gcm::{Aes256Gcm, KeyInit, Nonce};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{ExportError, sha256_hex};

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct BackupArchive {
    pub encrypted: bool,
    pub schema_version: String,
    pub manifest: BackupManifest,
    pub ciphertext: Vec<u8>,
    pub nonce: [u8; 12],
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct BackupManifest {
    pub version: String,
    pub files: Vec<BackupFileManifest>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct BackupFileManifest {
    pub path: String,
    pub size: usize,
    pub sha256: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BackupService {
    ledger_path: String,
    ledger_snapshot: Vec<u8>,
    evidence_files: Vec<(String, Vec<u8>)>,
}

impl BackupService {
    pub fn new(
        ledger_path: impl Into<String>,
        ledger_snapshot: &[u8],
        evidence_files: Vec<(&str, &[u8])>,
    ) -> Self {
        Self {
            ledger_path: ledger_path.into(),
            ledger_snapshot: ledger_snapshot.to_vec(),
            evidence_files: evidence_files
                .into_iter()
                .map(|(path, bytes)| (path.to_owned(), bytes.to_vec()))
                .collect(),
        }
    }

    pub fn create_backup(&self, password: &str) -> Result<BackupArchive, ExportError> {
        if password.is_empty() {
            return Err(ExportError::EmptyBackupPassword);
        }

        let plaintext = self.plaintext_payload();
        let manifest = BackupManifest {
            version: "hippo-backup-v1".to_owned(),
            files: plaintext
                .files
                .iter()
                .map(|file| BackupFileManifest {
                    path: file.path.clone(),
                    size: file.bytes.len(),
                    sha256: sha256_hex(&file.bytes),
                })
                .collect(),
        };
        let plaintext_json =
            serde_json::to_vec(&plaintext).map_err(|_| ExportError::InvalidBackupArchive)?;
        let manifest_json =
            serde_json::to_vec(&manifest).map_err(|_| ExportError::InvalidBackupArchive)?;
        let nonce = random_nonce()?;
        let ciphertext = cipher_for(password)?
            .encrypt(
                Nonce::from_slice(&nonce),
                Payload {
                    msg: &plaintext_json,
                    aad: manifest_json.as_slice(),
                },
            )
            .map_err(|_| ExportError::EncryptionFailed)?;

        Ok(BackupArchive {
            encrypted: true,
            schema_version: "hippo-backup-archive-v1".to_owned(),
            manifest,
            ciphertext,
            nonce,
        })
    }

    fn plaintext_payload(&self) -> BackupPlaintext {
        let mut files = vec![BackupFileContent {
            path: self.ledger_path.clone(),
            bytes: self.ledger_snapshot.clone(),
        }];
        files.extend(
            self.evidence_files
                .iter()
                .map(|(path, bytes)| BackupFileContent {
                    path: path.clone(),
                    bytes: bytes.clone(),
                }),
        );

        BackupPlaintext { files }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct BackupPlaintext {
    pub files: Vec<BackupFileContent>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct BackupFileContent {
    pub path: String,
    pub bytes: Vec<u8>,
}

pub(crate) fn decrypt_backup(
    archive: &BackupArchive,
    password: &str,
) -> Result<BackupPlaintext, ExportError> {
    if password.is_empty() {
        return Err(ExportError::EmptyBackupPassword);
    }

    let manifest_json =
        serde_json::to_vec(&archive.manifest).map_err(|_| ExportError::InvalidBackupArchive)?;
    let plaintext = cipher_for(password)?
        .decrypt(
            Nonce::from_slice(&archive.nonce),
            Payload {
                msg: archive.ciphertext.as_slice(),
                aad: manifest_json.as_slice(),
            },
        )
        .map_err(|_| ExportError::InvalidBackupPassword)?;

    serde_json::from_slice(&plaintext).map_err(|_| ExportError::InvalidBackupArchive)
}

fn cipher_for(password: &str) -> Result<Aes256Gcm, ExportError> {
    Aes256Gcm::new_from_slice(&Sha256::digest(password.as_bytes()))
        .map_err(|_| ExportError::EncryptionFailed)
}

fn random_nonce() -> Result<[u8; 12], ExportError> {
    let mut nonce = [0_u8; 12];
    getrandom::fill(&mut nonce).map_err(|_| ExportError::EncryptionFailed)?;
    Ok(nonce)
}
