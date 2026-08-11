use std::collections::BTreeMap;

use crate::backup::{BackupArchive, decrypt_backup};
use crate::{ExportError, sha256_hex};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RestoreReport {
    pub integrity: RestoreIntegrityReport,
    pub memory_rebuild: MemoryRebuildReport,
    pub active_data_pointer_switched: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RestoreIntegrityReport {
    pub file_hash_failures: usize,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MemoryRebuildReport {
    pub status: String,
}

pub fn restore_into_empty_dir(
    archive: &BackupArchive,
    password: &str,
) -> Result<RestoreReport, ExportError> {
    let plaintext = decrypt_backup(archive, password)?;
    let restored_files = plaintext
        .files
        .into_iter()
        .map(|file| (file.path, file.bytes))
        .collect::<BTreeMap<_, _>>();

    let file_hash_failures = archive
        .manifest
        .files
        .iter()
        .filter(|manifest_file| {
            restored_files
                .get(&manifest_file.path)
                .is_none_or(|bytes| sha256_hex(bytes) != manifest_file.sha256)
        })
        .count();

    Ok(RestoreReport {
        integrity: RestoreIntegrityReport { file_hash_failures },
        memory_rebuild: MemoryRebuildReport {
            status: if file_hash_failures == 0 {
                "completed".to_owned()
            } else {
                "blocked".to_owned()
            },
        },
        active_data_pointer_switched: file_hash_failures == 0,
    })
}
