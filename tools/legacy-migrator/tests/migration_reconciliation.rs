mod support;

use std::fs;

use legacy_migrator::{InMemoryTarget, migrate_fixture, migrate_legacy_poc, write_reports};

#[test]
fn migration_preserves_counts_hashes_and_source_links() {
    let result = migrate_fixture(support::legacy_fixture_path()).unwrap();

    assert_eq!(result.subjects.source_count, result.subjects.target_count);
    assert_eq!(
        result.interactions.source_count,
        result.interactions.target_count
    );
    assert_eq!(result.audio.missing_files, 0);
    assert_eq!(result.orphan_source_links, 0);
    assert!(result.audio.verified_files >= 1);
    assert_eq!(result.rebuilt_memory_items, 1);
    assert_eq!(result.quarantined_items.len(), 1);
    assert!(
        result
            .quarantined_items
            .iter()
            .any(|item| item.source_id == "memory-orphan-1")
    );
    assert_eq!(result.blocking_issue_count(), 0);
}

#[test]
fn migration_opens_legacy_database_read_only() {
    let fixture = support::legacy_fixture_path();
    let before = support::sha256_file(&fixture);

    let result = migrate_fixture(&fixture).unwrap();

    assert_eq!(result.source_open_mode, "read_only");
    assert_eq!(support::sha256_file(&fixture), before);
}

#[test]
fn repeated_migration_uses_stable_keys_without_duplicates() {
    let fixture = support::legacy_fixture_path();
    let mut target = InMemoryTarget::default();

    let first = migrate_legacy_poc(&fixture, &mut target).unwrap();
    let second = migrate_legacy_poc(&fixture, &mut target).unwrap();

    assert_eq!(target.subject_count(), first.subjects.target_count);
    assert_eq!(
        target.dialogue_turn_count(),
        first.interactions.target_count
    );
    assert_eq!(first.total_target_records(), second.total_target_records());
    assert!(second.duplicates_skipped > 0);
    assert_eq!(second.blocking_issue_count(), 0);
}

#[test]
fn writes_machine_and_human_reconciliation_reports() {
    let report = migrate_fixture(support::legacy_fixture_path()).unwrap();
    let output_dir = tempfile::tempdir().unwrap();

    let files = write_reports(&report, output_dir.path()).unwrap();

    let machine = fs::read_to_string(files.json_path).unwrap();
    let human = fs::read_to_string(files.markdown_path).unwrap();
    let machine_json: serde_json::Value = serde_json::from_str(&machine).unwrap();

    assert_eq!(machine_json["orphan_source_links"], 0);
    assert!(human.contains("迁移核对报告"));
    assert!(human.contains("missing audio: 0"));
}
