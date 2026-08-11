#![allow(dead_code)]

use hippo_export::{
    BackupService, ExportClaim, ExportFile, ExportScope, ExportService, FileKind, WithdrawalAction,
    WithdrawalService,
};

pub fn seeded_export_service() -> ExportService {
    ExportService::new(
        vec![
            ExportClaim::new("subject-a", "claim-family-1", "Synthetic family story")
                .approved_for_family()
                .allow_scopes([ExportScope::Family, ExportScope::FullSubjectCopy]),
            ExportClaim::new(
                "subject-a",
                "claim-research-1",
                "Synthetic research observation",
            )
            .allow_scopes([ExportScope::Research, ExportScope::FullSubjectCopy]),
            ExportClaim::new("subject-a", "claim-competition-1", "Synthetic demo insight")
                .approved_for_family()
                .allow_scopes([ExportScope::Competition]),
        ],
        vec![
            ExportFile::new("derived/family-story.json", FileKind::DerivedAsset)
                .allow_scopes([ExportScope::Family, ExportScope::FullSubjectCopy]),
            ExportFile::new("raw-audio/session-1.wav", FileKind::RawAudio)
                .allow_scopes([ExportScope::Research, ExportScope::FullSubjectCopy]),
            ExportFile::new("internal/prompt-log.json", FileKind::InternalPrompt)
                .allow_scopes([ExportScope::FullSubjectCopy]),
        ],
    )
}

pub fn seeded_withdrawal_service() -> WithdrawalService {
    WithdrawalService::new()
}

pub fn seeded_failing_withdrawal_service() -> WithdrawalService {
    WithdrawalService::new().with_failing_step(WithdrawalAction::ClearEvidenceFiles)
}

pub fn seeded_backup_service() -> BackupService {
    BackupService::new(
        "hippo.db",
        b"synthetic encrypted backup ledger snapshot",
        vec![(
            "evidence/synthetic-asset.json",
            b"synthetic reviewed evidence payload".as_slice(),
        )],
    )
}
