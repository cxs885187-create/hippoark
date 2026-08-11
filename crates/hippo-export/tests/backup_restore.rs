mod support;

use hippo_export::{ExportError, restore_into_empty_dir};

#[test]
fn encrypted_backup_restores_ledger_and_rebuilds_memory() {
    let service = support::seeded_backup_service();
    let archive = service.create_backup("backup-password").unwrap();

    assert!(archive.encrypted);
    assert!(
        archive
            .manifest
            .files
            .iter()
            .any(|file| file.path == "hippo.db")
    );
    assert!(
        !archive
            .manifest
            .files
            .iter()
            .any(|file| file.path == "memory.db")
    );
    assert!(archive.ciphertext.len() > 16);

    let restored = restore_into_empty_dir(&archive, "backup-password").unwrap();

    assert_eq!(restored.integrity.file_hash_failures, 0);
    assert_eq!(restored.memory_rebuild.status, "completed");
    assert!(restored.active_data_pointer_switched);
}

#[test]
fn restore_rejects_wrong_password_before_switching_active_data_pointer() {
    let archive = support::seeded_backup_service()
        .create_backup("backup-password")
        .unwrap();

    let result = restore_into_empty_dir(&archive, "wrong-password");

    assert!(matches!(result, Err(ExportError::InvalidBackupPassword)));
}
