mod support;

use hippo_export::{ExportScope, WithdrawalAction, WithdrawalStatus};

#[test]
fn family_export_contains_only_family_approved_claims() {
    let export = support::seeded_export_service()
        .export("subject-a", ExportScope::Family)
        .unwrap();

    assert!(export.encrypted);
    assert!(export.claims.iter().all(|claim| claim.approved_for_family));
    assert!(
        export
            .files
            .iter()
            .all(|file| !file.path.contains("raw-audio"))
    );
    assert!(
        export
            .files
            .iter()
            .all(|file| !file.path.contains("prompt"))
    );
    assert!(export.generation_audit_id.starts_with("audit-export-"));
    assert_eq!(export.schema_version, "hippo-export-v1");
    assert_eq!(export.consent_version, "synthetic-consent-v1");
}

#[test]
fn competition_export_excludes_internal_prompts_raw_logs_and_third_party_material() {
    let export = support::seeded_export_service()
        .export("subject-a", ExportScope::Competition)
        .unwrap();

    let manifest = export.object_manifest.join("\n");
    assert!(manifest.contains("claim-competition-1"));
    assert!(!manifest.contains("claim-research-1"));
    assert!(!manifest.contains("api-key"));
    assert!(!manifest.contains("internal/prompt-log"));
    assert!(export.forbidden_materials_detected.is_empty());
}

#[test]
fn withdrawal_success_writes_bodyless_completion_record_after_all_steps() {
    let report = support::seeded_withdrawal_service()
        .withdraw_subject("subject-a")
        .unwrap();

    assert_eq!(report.status, WithdrawalStatus::Completed);
    assert_eq!(report.subject_visibility, "hidden");
    assert_eq!(report.completion_record_body, None);
    assert_eq!(
        report
            .steps
            .iter()
            .map(|step| step.action)
            .collect::<Vec<_>>(),
        vec![
            WithdrawalAction::FreezeExternalAccess,
            WithdrawalAction::RetractFactObjects,
            WithdrawalAction::ClearEvidenceFiles,
            WithdrawalAction::ClearMemoryIndexes,
            WithdrawalAction::RebuildScenePersona,
            WithdrawalAction::RevokeExportPackages,
            WithdrawalAction::ScanCachesAndLogs,
            WithdrawalAction::WriteBodylessCompletionRecord,
        ],
    );
}

#[test]
fn withdrawal_failure_keeps_subject_invisible_and_enters_manual_remediation() {
    let report = support::seeded_failing_withdrawal_service()
        .withdraw_subject("subject-a")
        .unwrap();

    assert_eq!(report.status, WithdrawalStatus::ManualRemediation);
    assert_eq!(report.subject_visibility, "hidden");
    assert_eq!(
        report.failed_action,
        Some(WithdrawalAction::ClearEvidenceFiles)
    );
    assert_eq!(report.completion_record_body, None);
}
