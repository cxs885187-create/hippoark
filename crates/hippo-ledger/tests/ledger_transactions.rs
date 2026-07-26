mod support;

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use hippo_domain::{ConsentScope, SubjectId};
use hippo_ledger::{FieldEvidence, Ledger, LedgerError};
use hippo_secrets::TestKeySource;
use rusqlite::types::Value;
use rusqlite::{OptionalExtension, params, params_from_iter};
use sha2::{Digest, Sha256};
use support::{TestLedger, open_raw_connection, test_master_key};

const CORE_TABLES: [&str; 30] = [
    "subjects",
    "evidence_store_binding",
    "subject_aliases",
    "research_protocols",
    "session_conditions",
    "consent_versions",
    "consent_scope_events",
    "field_sessions",
    "recording_sessions",
    "recording_chunks",
    "media_objects",
    "transcript_segments",
    "transcript_revisions",
    "redaction_findings",
    "redaction_revisions",
    "dialogue_turns",
    "feedback_events",
    "agent_runs",
    "agent_plans",
    "tool_calls",
    "safety_decisions",
    "human_takeovers",
    "asset_claims",
    "asset_source_links",
    "asset_reviews",
    "language_feature_observations",
    "personal_baselines",
    "export_jobs",
    "withdrawal_jobs",
    "audit_events",
];

const SUBJECT_FACT_TABLES: [&str; 27] = [
    "subject_aliases",
    "session_conditions",
    "consent_versions",
    "consent_scope_events",
    "field_sessions",
    "recording_sessions",
    "recording_chunks",
    "media_objects",
    "transcript_segments",
    "transcript_revisions",
    "redaction_findings",
    "redaction_revisions",
    "dialogue_turns",
    "feedback_events",
    "agent_runs",
    "agent_plans",
    "tool_calls",
    "safety_decisions",
    "human_takeovers",
    "asset_claims",
    "asset_source_links",
    "asset_reviews",
    "language_feature_observations",
    "personal_baselines",
    "export_jobs",
    "withdrawal_jobs",
    "audit_events",
];

const IMMUTABLE_FACT_TABLES: [&str; 19] = [
    "research_protocols",
    "consent_versions",
    "consent_scope_events",
    "recording_chunks",
    "transcript_segments",
    "transcript_revisions",
    "redaction_findings",
    "redaction_revisions",
    "dialogue_turns",
    "feedback_events",
    "agent_plans",
    "safety_decisions",
    "human_takeovers",
    "asset_claims",
    "asset_source_links",
    "asset_reviews",
    "language_feature_observations",
    "personal_baselines",
    "audit_events",
];

const TASK4_V1_CHECKSUM: &str = "60657032c4ef5e296faeaeb07cf98c6bd41c6c2cf240a25be7243284a4411d4a";
const TASK4_V1_MIGRATION: &str = include_str!("../migrations/0001_core.sql");
const MIGRATION_TABLE: &str = "CREATE TABLE schema_migrations (
    version INTEGER NOT NULL PRIMARY KEY,
    checksum TEXT NOT NULL,
    applied_at TEXT NOT NULL
);";

#[test]
fn consent_change_and_audit_event_commit_together() {
    let ledger = TestLedger::new();
    let subject = ledger.insert_subject("subject-a");

    let version = ledger
        .confirm_consent(&subject, &[ConsentScope::AudioRecording], "confirm-a-1")
        .unwrap();

    assert_eq!(version, 1);
    assert_eq!(ledger.consent_version_count(&subject), 1);
    assert_eq!(ledger.scope_event_count(&subject), 1);
    assert_eq!(ledger.audit_count(&subject, "consent_confirmed"), 1);
}

#[test]
fn consent_audit_payload_is_a_structured_object_with_canonical_scopes() {
    let ledger = TestLedger::new();
    let subject = ledger.insert_subject("subject-a");
    ledger
        .confirm_consent(
            &subject,
            &[
                ConsentScope::Transcription,
                ConsentScope::AudioRecording,
                ConsentScope::Transcription,
            ],
            "confirm-a-1",
        )
        .unwrap();
    let connection = ledger.raw_connection();

    let consent_scopes = connection
        .query_row(
            "SELECT scopes_json FROM consent_versions WHERE request_id = ?1",
            ["confirm-a-1"],
            |row| row.get::<_, String>(0),
        )
        .unwrap();
    let scope_events = connection
        .prepare(
            "SELECT scope FROM consent_scope_events
             WHERE request_id = ?1 ORDER BY scope",
        )
        .unwrap()
        .query_map(["confirm-a-1"], |row| row.get::<_, String>(0))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    let (audit_payload, is_valid, payload_type) = connection
        .query_row(
            "SELECT payload_json, json_valid(payload_json), json_type(payload_json)
             FROM audit_events WHERE request_id = ?1",
            ["confirm-a-1"],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, String>(2)?,
                ))
            },
        )
        .unwrap();

    let expected_scopes = serde_json::json!(["audio_recording", "transcription"]);
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&consent_scopes).unwrap(),
        expected_scopes
    );
    assert_eq!(is_valid, 1);
    assert_eq!(payload_type, "object");
    let audit_payload = serde_json::from_str::<serde_json::Value>(&audit_payload).unwrap();
    assert_eq!(audit_payload["scopes"], expected_scopes);
    assert_eq!(
        scope_events,
        vec!["audio_recording".to_owned(), "transcription".to_owned()]
    );
}

#[test]
fn audit_counts_are_always_scoped_to_one_subject() {
    let ledger = TestLedger::new();
    let subject_a = ledger.insert_subject("subject-a");
    let subject_b = ledger.insert_subject("subject-b");
    ledger
        .confirm_consent(&subject_a, &[ConsentScope::AudioRecording], "confirm-a-1")
        .unwrap();
    ledger
        .confirm_consent(&subject_b, &[ConsentScope::AudioRecording], "confirm-b-1")
        .unwrap();

    assert_eq!(ledger.audit_count(&subject_a, "consent_confirmed"), 1);
    assert_eq!(ledger.audit_count(&subject_b, "consent_confirmed"), 1);
}

#[test]
fn audit_events_reject_updates_and_deletes_without_changing_the_fact() {
    let ledger = TestLedger::new();
    let subject = ledger.insert_subject("subject-a");
    ledger
        .confirm_consent(&subject, &[ConsentScope::AudioRecording], "confirm-a-1")
        .unwrap();
    let connection = ledger.raw_connection();

    let update_result = connection.execute(
        "UPDATE audit_events SET event_type = ?1 WHERE request_id = ?2",
        params!["tampered", "confirm-a-1"],
    );
    let delete_result = connection.execute(
        "DELETE FROM audit_events WHERE request_id = ?1",
        ["confirm-a-1"],
    );

    assert!(update_result.is_err());
    assert!(delete_result.is_err());
    let stored = connection
        .query_row(
            "SELECT event_type, request_id FROM audit_events WHERE request_id = ?1",
            ["confirm-a-1"],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
        )
        .unwrap();
    assert_eq!(
        stored,
        ("consent_confirmed".to_owned(), "confirm-a-1".to_owned())
    );
    assert_eq!(ledger.audit_count(&subject, "consent_confirmed"), 1);
}

#[test]
fn immutable_fact_tables_have_stable_update_and_delete_triggers() {
    let ledger = TestLedger::new();
    let connection = ledger.raw_connection();
    let trigger_names = connection
        .prepare("SELECT name FROM sqlite_schema WHERE type = 'trigger'")
        .unwrap()
        .query_map([], |row| row.get::<_, String>(0))
        .unwrap()
        .collect::<Result<BTreeSet<_>, _>>()
        .unwrap();

    for table in IMMUTABLE_FACT_TABLES {
        for operation in ["update", "delete"] {
            let expected = format!("trg_{table}_block_{operation}");
            assert!(
                trigger_names.contains(&expected),
                "missing required append-only trigger {expected}"
            );
        }
    }
}

#[test]
fn consent_versions_reject_updates_and_deletes_without_changing_the_fact() {
    let ledger = TestLedger::new();
    let subject = ledger.insert_subject("subject-a");
    ledger
        .confirm_consent(&subject, &[ConsentScope::AudioRecording], "confirm-a-1")
        .unwrap();
    let connection = ledger.raw_connection();

    let update_result = connection.execute(
        "UPDATE consent_versions SET status = 'tampered' WHERE request_id = ?1",
        ["confirm-a-1"],
    );
    let delete_result = connection.execute(
        "DELETE FROM consent_versions WHERE request_id = ?1",
        ["confirm-a-1"],
    );

    assert!(update_result.is_err());
    assert!(delete_result.is_err());
    let stored = connection
        .query_row(
            "SELECT version, status, scopes_json FROM consent_versions WHERE request_id = ?1",
            ["confirm-a-1"],
            |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                ))
            },
        )
        .unwrap();
    assert_eq!(
        stored,
        (
            1,
            "confirmed".to_owned(),
            "[\"audio_recording\"]".to_owned()
        )
    );
}

#[test]
fn transcript_revisions_reject_updates_and_deletes_without_changing_the_fact() {
    let ledger = TestLedger::new();
    let subject = ledger.insert_subject("subject-a");
    let connection = ledger.raw_connection();
    connection
        .execute(
            "INSERT INTO transcript_segments(
                 segment_id, subject_id, recording_session_id, sequence_number, status,
                 request_id, payload_json, created_at
             ) VALUES ('segment-a', ?1, NULL, 0, 'created', 'segment-a', '{}',
                       '2026-01-01T00:00:00Z')",
            [subject.as_str()],
        )
        .unwrap();
    connection
        .execute(
            "INSERT INTO transcript_revisions(
                 revision_id, subject_id, source_segment_id, version, status,
                 request_id, payload_json, created_at
             ) VALUES ('revision-a', ?1, 'segment-a', 1, 'created', 'revision-a',
                       '{\"text\":\"original\"}', '2026-01-01T00:00:00Z')",
            [subject.as_str()],
        )
        .unwrap();

    let update_result = connection.execute(
        "UPDATE transcript_revisions SET payload_json = '{\"text\":\"tampered\"}'
         WHERE revision_id = 'revision-a'",
        [],
    );
    let delete_result = connection.execute(
        "DELETE FROM transcript_revisions WHERE revision_id = 'revision-a'",
        [],
    );

    assert!(update_result.is_err());
    assert!(delete_result.is_err());
    let stored: (i64, String, String) = connection
        .query_row(
            "SELECT version, status, payload_json
             FROM transcript_revisions WHERE revision_id = 'revision-a'",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap();
    assert_eq!(
        stored,
        (
            1,
            "created".to_owned(),
            "{\"text\":\"original\"}".to_owned()
        )
    );
}

#[test]
fn semantic_checks_cover_every_relevant_schema_column() {
    let ledger = TestLedger::new();
    let connection = ledger.raw_connection();

    for table in CORE_TABLES {
        let columns = pragma_rows(&connection, "table_info", table, |row| {
            row.get::<_, String>(1)
        })
        .into_iter()
        .collect::<BTreeSet<_>>();
        let sql = connection
            .query_row(
                "SELECT sql FROM sqlite_schema WHERE type = 'table' AND name = ?1",
                [table],
                |row| row.get::<_, String>(0),
            )
            .unwrap()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");

        let required_checks = [
            (
                "payload_json",
                "payload_json TEXT NOT NULL CHECK(json_valid(payload_json))",
            ),
            (
                "scopes_json",
                "scopes_json TEXT NOT NULL CHECK(json_valid(scopes_json) AND json_type(scopes_json) = 'array')",
            ),
            (
                "version",
                "version INTEGER NOT NULL CHECK(typeof(version) = 'integer' AND version > 0)",
            ),
            (
                "sequence_number",
                "sequence_number INTEGER NOT NULL CHECK(typeof(sequence_number) = 'integer' AND sequence_number >= 0)",
            ),
            (
                "request_id",
                "request_id TEXT NOT NULL CHECK(length(trim(request_id,",
            ),
            ("status", "status TEXT NOT NULL CHECK(length(trim(status,"),
            (
                "event_type",
                "event_type TEXT NOT NULL CHECK(length(trim(event_type,",
            ),
            (
                "action",
                "action TEXT NOT NULL CHECK(action IN ('granted', 'revoked'))",
            ),
            (
                "scope",
                "scope TEXT NOT NULL CHECK(scope IN ( 'audio_recording', 'transcription', 'local_agent_use', 'external_model', 'research_use', 'family_authorization' ))",
            ),
        ];

        for (column, required_sql) in required_checks {
            if columns.contains(column) {
                assert!(
                    sql.contains(required_sql),
                    "{table}.{column} is missing its required semantic CHECK"
                );
            }
        }
    }
}

#[test]
fn semantic_checks_reject_invalid_fact_rows() {
    let ledger = TestLedger::new();
    let subject = ledger.insert_subject("subject-a");
    let connection = ledger.raw_connection();
    connection
        .execute(
            "INSERT INTO consent_versions(
                 consent_version_id, subject_id, version, status, scopes_json,
                 request_id, created_at
             ) VALUES (101, ?1, 1, 'confirmed', json_array('audio_recording'), 'valid-consent',
                       '2026-01-01T00:00:00Z')",
            [subject.as_str()],
        )
        .unwrap();

    let invalid_inserts = [
        (
            "malformed payload_json",
            "INSERT INTO session_conditions(
                 condition_id, subject_id, status, request_id, payload_json, created_at
             ) VALUES ('bad-payload', 'subject-a', 'created', 'bad-payload', '{',
                       '2026-01-01T00:00:00Z')",
        ),
        (
            "malformed scopes_json",
            "INSERT INTO consent_versions(
                 subject_id, version, status, scopes_json, request_id, created_at
             ) VALUES ('subject-a', 2, 'confirmed', 'not-json', 'bad-scopes-json',
                       '2026-01-01T00:00:00Z')",
        ),
        (
            "non-array scopes_json",
            "INSERT INTO consent_versions(
                 subject_id, version, status, scopes_json, request_id, created_at
             ) VALUES ('subject-a', 3, 'confirmed', '{}', 'bad-scopes-shape',
                       '2026-01-01T00:00:00Z')",
        ),
        (
            "empty scopes_json",
            "INSERT INTO consent_versions(
                 subject_id, version, status, scopes_json, request_id, created_at
             ) VALUES ('subject-a', 2, 'confirmed', '[]', 'empty-scopes',
                       '2026-01-01T00:00:00Z')",
        ),
        (
            "unknown consent scope",
            "INSERT INTO consent_versions(
                 subject_id, version, status, scopes_json, request_id, created_at
             ) VALUES ('subject-a', 3, 'confirmed', json_array('unknown_scope'), 'unknown-scope',
                       '2026-01-01T00:00:00Z')",
        ),
        (
            "zero version",
            "INSERT INTO consent_versions(
                 subject_id, version, status, scopes_json, request_id, created_at
             ) VALUES ('subject-a', 0, 'confirmed', json_array('audio_recording'), 'bad-version',
                       '2026-01-01T00:00:00Z')",
        ),
        (
            "negative sequence_number",
            "INSERT INTO transcript_segments(
                 segment_id, subject_id, recording_session_id, sequence_number, status,
                 request_id, payload_json, created_at
             ) VALUES ('bad-sequence', 'subject-a', NULL, -1, 'created', 'bad-sequence', '{}',
                       '2026-01-01T00:00:00Z')",
        ),
        (
            "invalid consent action",
            "INSERT INTO consent_scope_events(
                 scope_event_id, consent_version_id, subject_id, scope, action,
                 request_id, payload_json, created_at
             ) VALUES ('bad-action', 101, 'subject-a', 'audio_recording', 'changed',
                       'bad-action', '{}', '2026-01-01T00:00:00Z')",
        ),
        (
            "invalid consent scope event",
            "INSERT INTO consent_scope_events(
                 scope_event_id, consent_version_id, subject_id, scope, action,
                 request_id, payload_json, created_at
             ) VALUES ('bad-scope', 101, 'subject-a', 'unknown_scope', 'granted',
                       'bad-scope', '{}', '2026-01-01T00:00:00Z')",
        ),
        (
            "blank request_id",
            "INSERT INTO field_sessions(
                 session_id, subject_id, status, request_id, payload_json, created_at
             ) VALUES ('blank-request', 'subject-a', 'created', '   ', '{}',
                       '2026-01-01T00:00:00Z')",
        ),
        (
            "whitespace-only status",
            "INSERT INTO feedback_events(
                 feedback_id, subject_id, status, request_id, payload_json, created_at
             ) VALUES ('blank-status', 'subject-a', char(9), 'blank-status', '{}',
                       '2026-01-01T00:00:00Z')",
        ),
        (
            "blank audit event_type",
            "INSERT INTO audit_events(
                 audit_id, subject_id, event_type, request_id, payload_json, created_at
             ) VALUES ('blank-event', 'subject-a', char(10), 'blank-event', '{}',
                       '2026-01-01T00:00:00Z')",
        ),
    ];

    let mut accepted = Vec::new();
    let mut wrong_errors = Vec::new();
    for (name, sql) in invalid_inserts {
        match connection.execute(sql, []) {
            Ok(_) => accepted.push(name),
            Err(error) if is_semantic_constraint(&error) => {}
            Err(error) => wrong_errors.push(format!("{name}: {error:?}")),
        }
    }

    assert!(
        wrong_errors.is_empty(),
        "invalid rows failed for the wrong reason: {wrong_errors:?}"
    );
    assert!(
        accepted.is_empty(),
        "semantic CHECK constraints accepted invalid rows: {accepted:?}"
    );
}

#[test]
fn numeric_fact_columns_reject_nonnumeric_text() {
    let ledger = TestLedger::new();
    ledger.insert_subject("subject-a");
    let connection = ledger.raw_connection();
    connection
        .execute_batch(
            "INSERT INTO recording_sessions(
                 recording_session_id, subject_id, field_session_id, status,
                 request_id, payload_json, created_at
             ) VALUES ('recording-parent', 'subject-a', NULL, 'created',
                       'recording-parent', '{}', '2026-01-01T00:00:00Z');
             INSERT INTO transcript_segments(
                 segment_id, subject_id, recording_session_id, sequence_number, status,
                 request_id, payload_json, created_at
             ) VALUES ('segment-parent', 'subject-a', NULL, 0, 'created',
                       'segment-parent', '{}', '2026-01-01T00:00:00Z');
             INSERT INTO redaction_findings(
                 finding_id, subject_id, source_segment_id, status, request_id,
                 payload_json, created_at
             ) VALUES ('finding-parent', 'subject-a', 'segment-parent', 'created',
                       'finding-parent', '{}', '2026-01-01T00:00:00Z');
             INSERT INTO asset_claims(
                 claim_id, subject_id, source_segment_id, status, request_id,
                 payload_json, created_at
             ) VALUES ('claim-parent', 'subject-a', NULL, 'created', 'claim-parent',
                       '{}', '2026-01-01T00:00:00Z');",
        )
        .unwrap();

    let invalid_inserts = [
        (
            "research_protocols.version",
            "INSERT INTO research_protocols(
                 protocol_version_id, protocol_id, version, status, request_id,
                 payload_json, created_at
             ) VALUES ('protocol-row-text-version', 'protocol-text-version',
                       'not-an-integer', 'created', 'protocol-text-version', '{}',
                       '2026-01-01T00:00:00Z')",
        ),
        (
            "consent_versions.version",
            "INSERT INTO consent_versions(
                 subject_id, version, status, scopes_json, request_id, created_at
             ) VALUES ('subject-a', 'not-an-integer', 'confirmed', json_array('audio_recording'),
                       'consent-text-version', '2026-01-01T00:00:00Z')",
        ),
        (
            "transcript_revisions.version",
            "INSERT INTO transcript_revisions(
                 revision_id, subject_id, source_segment_id, version, status,
                 request_id, payload_json, created_at
             ) VALUES ('transcript-text-version', 'subject-a', 'segment-parent',
                       'not-an-integer', 'created', 'transcript-text-version', '{}',
                       '2026-01-01T00:00:00Z')",
        ),
        (
            "redaction_revisions.version",
            "INSERT INTO redaction_revisions(
                 redaction_revision_id, subject_id, finding_id, version, status,
                 request_id, payload_json, created_at
             ) VALUES ('redaction-text-version', 'subject-a', 'finding-parent',
                       'not-an-integer', 'created', 'redaction-text-version', '{}',
                       '2026-01-01T00:00:00Z')",
        ),
        (
            "agent_plans.version",
            "INSERT INTO agent_plans(
                 plan_id, plan_lineage_id, subject_id, agent_run_id, version, status,
                 request_id, payload_json, created_at
             ) VALUES ('plan-text-version', 'plan-text-version', 'subject-a', NULL,
                       'not-an-integer', 'created', 'plan-text-version', '{}',
                       '2026-01-01T00:00:00Z')",
        ),
        (
            "asset_reviews.version",
            "INSERT INTO asset_reviews(
                 review_id, subject_id, claim_id, version, status,
                 request_id, payload_json, created_at
             ) VALUES ('review-text-version', 'subject-a', 'claim-parent',
                       'not-an-integer', 'created', 'review-text-version', '{}',
                       '2026-01-01T00:00:00Z')",
        ),
        (
            "personal_baselines.version",
            "INSERT INTO personal_baselines(
                 baseline_id, subject_id, version, status, request_id, payload_json, created_at
             ) VALUES ('baseline-text-version', 'subject-a', 'not-an-integer', 'created',
                       'baseline-text-version', '{}', '2026-01-01T00:00:00Z')",
        ),
        (
            "recording_chunks.sequence_number",
            "INSERT INTO recording_chunks(
                 chunk_id, subject_id, recording_session_id, sequence_number, status,
                 request_id, payload_json, created_at
             ) VALUES ('chunk-text-sequence', 'subject-a', 'recording-parent',
                       'not-an-integer', 'created', 'chunk-text-sequence', '{}',
                       '2026-01-01T00:00:00Z')",
        ),
        (
            "transcript_segments.sequence_number",
            "INSERT INTO transcript_segments(
                 segment_id, subject_id, recording_session_id, sequence_number, status,
                 request_id, payload_json, created_at
             ) VALUES ('segment-text-sequence', 'subject-a', NULL, 'not-an-integer',
                       'created', 'segment-text-sequence', '{}', '2026-01-01T00:00:00Z')",
        ),
        (
            "dialogue_turns.sequence_number",
            "INSERT INTO dialogue_turns(
                 turn_id, subject_id, source_segment_id, sequence_number, status,
                 request_id, payload_json, created_at
             ) VALUES ('turn-text-sequence', 'subject-a', NULL, 'not-an-integer',
                       'created', 'turn-text-sequence', '{}', '2026-01-01T00:00:00Z')",
        ),
    ];

    let accepted = invalid_inserts
        .iter()
        .filter_map(|(column, sql)| match connection.execute(sql, []) {
            Ok(_) => Some(*column),
            Err(error) if is_check_constraint(&error) => None,
            Err(error) => panic!("{column} failed for the wrong reason: {error:?}"),
        })
        .collect::<Vec<_>>();

    assert!(
        accepted.is_empty(),
        "numeric columns accepted nonnumeric TEXT: {accepted:?}"
    );
}

#[test]
fn versioned_fact_lineages_reject_duplicate_versions() {
    let ledger = TestLedger::new();
    ledger.insert_subject("subject-a");
    let connection = ledger.raw_connection();
    connection
        .execute_batch(
            "INSERT INTO transcript_segments(
                 segment_id, subject_id, recording_session_id, sequence_number, status,
                 request_id, payload_json, created_at
             ) VALUES ('segment-a', 'subject-a', NULL, 0, 'created', 'segment-a', '{}',
                       '2026-01-01T00:00:00Z');
             INSERT INTO redaction_findings(
                 finding_id, subject_id, source_segment_id, status, request_id,
                 payload_json, created_at
             ) VALUES ('finding-a', 'subject-a', 'segment-a', 'created', 'finding-a',
                       '{}', '2026-01-01T00:00:00Z');
             INSERT INTO redaction_findings(
                 finding_id, subject_id, source_segment_id, status, request_id,
                 payload_json, created_at
             ) VALUES ('finding-a-sibling', 'subject-a', 'segment-a', 'created',
                       'finding-a-sibling', '{}', '2026-01-01T00:00:00Z');
             INSERT INTO asset_claims(
                 claim_id, subject_id, source_segment_id, status, request_id,
                 payload_json, created_at
             ) VALUES ('claim-a', 'subject-a', NULL, 'created', 'claim-a', '{}',
                       '2026-01-01T00:00:00Z');",
        )
        .unwrap();

    let cases = [
        (
            "research_protocols(protocol_id, version)",
            "INSERT INTO research_protocols(
                 protocol_version_id, protocol_id, version, status, request_id,
                 payload_json, created_at
             ) VALUES ('protocol-row-1', 'protocol-lineage', 1, 'created',
                       'protocol-request-1', '{}', '2026-01-01T00:00:00Z')",
            "INSERT INTO research_protocols(
                 protocol_version_id, protocol_id, version, status, request_id,
                 payload_json, created_at
             ) VALUES ('protocol-row-2', 'protocol-lineage', 1, 'created',
                       'protocol-request-2', '{}', '2026-01-01T00:00:00Z')",
        ),
        (
            "consent_versions(subject_id, version)",
            "INSERT INTO consent_versions(
                 consent_version_id, subject_id, version, status, scopes_json,
                 request_id, created_at
             ) VALUES (201, 'subject-a', 1, 'confirmed', json_array('audio_recording'),
                       'consent-request-1', '2026-01-01T00:00:00Z')",
            "INSERT INTO consent_versions(
                 consent_version_id, subject_id, version, status, scopes_json,
                 request_id, created_at
             ) VALUES (202, 'subject-a', 1, 'confirmed', json_array('audio_recording'),
                       'consent-request-2', '2026-01-01T00:00:00Z')",
        ),
        (
            "transcript_revisions(source_segment_id, version)",
            "INSERT INTO transcript_revisions(
                 revision_id, subject_id, source_segment_id, version, status,
                 request_id, payload_json, created_at
             ) VALUES ('transcript-row-1', 'subject-a', 'segment-a', 1, 'created',
                       'transcript-request-1', '{}', '2026-01-01T00:00:00Z')",
            "INSERT INTO transcript_revisions(
                 revision_id, subject_id, source_segment_id, version, status,
                 request_id, payload_json, created_at
             ) VALUES ('transcript-row-2', 'subject-a', 'segment-a', 1, 'created',
                       'transcript-request-2', '{}', '2026-01-01T00:00:00Z')",
        ),
        (
            "redaction_revisions(finding_id, version)",
            "INSERT INTO redaction_revisions(
                 redaction_revision_id, subject_id, finding_id, version, status,
                 request_id, payload_json, created_at
             ) VALUES ('redaction-row-1', 'subject-a', 'finding-a', 1, 'created',
                       'redaction-request-1', '{}', '2026-01-01T00:00:00Z')",
            "INSERT INTO redaction_revisions(
                 redaction_revision_id, subject_id, finding_id, version, status,
                 request_id, payload_json, created_at
             ) VALUES ('redaction-row-2', 'subject-a', 'finding-a', 1, 'created',
                       'redaction-request-2', '{}', '2026-01-01T00:00:00Z')",
        ),
        (
            "agent_plans(plan_lineage_id, version)",
            "INSERT INTO agent_plans(
                 plan_id, plan_lineage_id, subject_id, agent_run_id, version, status,
                 request_id, payload_json, created_at
             ) VALUES ('plan-row-1', 'plan-lineage', 'subject-a', NULL, 1, 'created',
                       'plan-request-1', '{}', '2026-01-01T00:00:00Z')",
            "INSERT INTO agent_plans(
                 plan_id, plan_lineage_id, subject_id, agent_run_id, version, status,
                 request_id, payload_json, created_at
             ) VALUES ('plan-row-2', 'plan-lineage', 'subject-a', NULL, 1, 'created',
                       'plan-request-2', '{}', '2026-01-01T00:00:00Z')",
        ),
        (
            "asset_reviews(claim_id, version)",
            "INSERT INTO asset_reviews(
                 review_id, subject_id, claim_id, version, status, request_id,
                 payload_json, created_at
             ) VALUES ('review-row-1', 'subject-a', 'claim-a', 1, 'created',
                       'review-request-1', '{}', '2026-01-01T00:00:00Z')",
            "INSERT INTO asset_reviews(
                 review_id, subject_id, claim_id, version, status, request_id,
                 payload_json, created_at
             ) VALUES ('review-row-2', 'subject-a', 'claim-a', 1, 'created',
                       'review-request-2', '{}', '2026-01-01T00:00:00Z')",
        ),
        (
            "personal_baselines(subject_id, version)",
            "INSERT INTO personal_baselines(
                 baseline_id, subject_id, version, status, request_id, payload_json, created_at
             ) VALUES ('baseline-row-1', 'subject-a', 1, 'created', 'baseline-request-1',
                       '{}', '2026-01-01T00:00:00Z')",
            "INSERT INTO personal_baselines(
                 baseline_id, subject_id, version, status, request_id, payload_json, created_at
             ) VALUES ('baseline-row-2', 'subject-a', 1, 'created', 'baseline-request-2',
                       '{}', '2026-01-01T00:00:00Z')",
        ),
    ];

    let mut failures = Vec::new();
    for (lineage, first, duplicate) in cases {
        if let Err(error) = connection.execute(first, []) {
            failures.push(format!("{lineage} rejected its initial version: {error:?}"));
            continue;
        }
        match connection.execute(duplicate, []) {
            Ok(_) => failures.push(format!("{lineage} accepted a duplicate version")),
            Err(error) if is_unique_constraint(&error) => {}
            Err(error) => failures.push(format!(
                "{lineage} rejected a duplicate for the wrong reason: {error:?}"
            )),
        }
    }

    match connection.execute(
        "INSERT INTO redaction_revisions(
             redaction_revision_id, subject_id, finding_id, version, status,
             request_id, payload_json, created_at
         ) VALUES ('redaction-sibling-row', 'subject-a', 'finding-a-sibling', 1,
                   'created', 'redaction-sibling-request', '{}',
                   '2026-01-01T00:00:00Z')",
        [],
    ) {
        Ok(_) => {}
        Err(error) => failures.push(format!(
            "different findings on one segment could not each start at version 1: {error:?}"
        )),
    }

    assert!(
        failures.is_empty(),
        "version lineage constraints are incomplete: {failures:?}"
    );
}

#[test]
fn personal_baselines_reject_updates_and_deletes_without_changing_facts() {
    let ledger = TestLedger::new();
    ledger.insert_subject("subject-a");
    let connection = ledger.raw_connection();
    connection
        .execute(
            "INSERT INTO personal_baselines(
                 baseline_id, subject_id, version, status, request_id, payload_json, created_at
             ) VALUES ('baseline-a', 'subject-a', 1, 'created', 'baseline-a', '{}',
                       '2026-01-01T00:00:00Z')",
            [],
        )
        .unwrap();

    let update_result = connection.execute(
        "UPDATE personal_baselines SET status = 'tampered' WHERE baseline_id = 'baseline-a'",
        [],
    );
    let delete_result = connection.execute(
        "DELETE FROM personal_baselines WHERE baseline_id = 'baseline-a'",
        [],
    );
    let stored: Option<(String, String)> = connection
        .query_row(
            "SELECT status, payload_json FROM personal_baselines WHERE baseline_id = 'baseline-a'",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .unwrap();

    assert!(update_result.is_err(), "personal_baselines allowed UPDATE");
    assert!(delete_result.is_err(), "personal_baselines allowed DELETE");
    assert_eq!(stored, Some(("created".to_owned(), "{}".to_owned())));
}

#[test]
fn audit_failure_rolls_back_the_entire_consent_transaction() {
    let ledger = TestLedger::new();
    let subject = ledger.insert_subject("subject-a");
    let connection = ledger.raw_connection();
    connection
        .execute(
            "INSERT INTO audit_events(
                 audit_id, subject_id, event_type, request_id, payload_json, created_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                "preexisting-audit",
                subject.as_str(),
                "preexisting_event",
                "confirm-a-1",
                "{}",
                "2026-01-01T00:00:00Z"
            ],
        )
        .unwrap();

    drop(connection);
    let result = ledger.confirm_consent(&subject, &[ConsentScope::AudioRecording], "confirm-a-1");

    assert!(result.is_err());
    assert_eq!(ledger.consent_version_count(&subject), 0);
    assert_eq!(ledger.scope_event_count(&subject), 0);
    assert_eq!(ledger.audit_count(&subject, "consent_confirmed"), 0);
}

#[test]
fn exact_request_replay_returns_the_existing_version_without_duplicate_facts() {
    let ledger = TestLedger::new();
    let subject = ledger.insert_subject("subject-a");
    let scopes = [ConsentScope::AudioRecording, ConsentScope::Transcription];

    let first = ledger
        .confirm_consent(&subject, &scopes, "confirm-a-1")
        .unwrap();
    let replay = ledger
        .confirm_consent(&subject, &scopes, "confirm-a-1")
        .unwrap();

    assert_eq!(first, replay);
    assert_eq!(ledger.consent_version_count(&subject), 1);
    assert_eq!(ledger.scope_event_count(&subject), 2);
    assert_eq!(ledger.audit_count(&subject, "consent_confirmed"), 1);
}

#[test]
fn request_replay_with_different_payload_is_an_idempotency_conflict() {
    let ledger = TestLedger::new();
    let subject = ledger.insert_subject("subject-a");
    ledger
        .confirm_consent(&subject, &[ConsentScope::AudioRecording], "confirm-a-1")
        .unwrap();

    let error = ledger
        .confirm_consent(&subject, &[ConsentScope::Transcription], "confirm-a-1")
        .unwrap_err();

    assert!(matches!(error, LedgerError::IdempotencyConflict));
    assert_eq!(ledger.consent_version_count(&subject), 1);
    assert_eq!(ledger.audit_count(&subject, "consent_confirmed"), 1);
}

#[test]
fn request_replay_for_another_subject_is_an_idempotency_conflict() {
    let ledger = TestLedger::new();
    let subject_a = ledger.insert_subject("subject-a");
    let subject_b = ledger.insert_subject("subject-b");
    ledger
        .confirm_consent(
            &subject_a,
            &[ConsentScope::AudioRecording],
            "shared-request",
        )
        .unwrap();

    let error = ledger
        .confirm_consent(
            &subject_b,
            &[ConsentScope::AudioRecording],
            "shared-request",
        )
        .unwrap_err();

    assert!(matches!(error, LedgerError::IdempotencyConflict));
    assert_eq!(ledger.consent_version_count(&subject_b), 0);
}

#[test]
fn empty_request_id_is_rejected_before_any_fact_is_written() {
    let ledger = TestLedger::new();
    let subject = ledger.insert_subject("subject-a");

    let error = ledger
        .confirm_consent(&subject, &[ConsentScope::AudioRecording], "  ")
        .unwrap_err();

    assert!(matches!(error, LedgerError::InvalidRequest));
    assert_eq!(ledger.consent_version_count(&subject), 0);
}

#[test]
fn repository_never_returns_another_subjects_sessions() {
    let ledger = TestLedger::new();
    let subject_a = ledger.insert_subject("subject-a");
    let subject_b = ledger.insert_subject("subject-b");
    let session_a = ledger.insert_session(&subject_a, "session-a-1");
    let session_b = ledger.insert_session(&subject_b, "session-b-1");

    let a_sessions = ledger.list_sessions(&subject_a);

    assert_eq!(a_sessions, vec![session_a]);
    assert!(!a_sessions.contains(&session_b));
    assert_eq!(ledger.list_sessions(&subject_b), vec![session_b]);
}

#[test]
fn subject_owned_parent_child_relationships_reject_cross_subject_references() {
    let ledger = TestLedger::new();
    ledger.insert_subject("subject-a");
    ledger.insert_subject("subject-b");
    let connection = ledger.raw_connection();
    insert_relationship_parents(&connection);
    let cases = relationship_cases();

    let invalid_results = cases
        .iter()
        .filter_map(|case| {
            match connection.execute(case.sql, params_from_iter(case.cross_subject.iter())) {
                Ok(_) => Some(format!("{} was accepted", case.name)),
                Err(error) if is_foreign_key_constraint(&error) => None,
                Err(error) => Some(format!("{} returned {error:?}", case.name)),
            }
        })
        .collect::<Vec<_>>();
    assert!(
        invalid_results.is_empty(),
        "cross-subject references were not rejected: {invalid_results:?}"
    );

    for case in &cases {
        connection
            .execute(case.sql, params_from_iter(case.same_subject.iter()))
            .unwrap_or_else(|error| {
                panic!("{} rejected a valid relationship: {error:?}", case.name)
            });
    }
    let mut check = connection.prepare("PRAGMA foreign_key_check").unwrap();
    assert!(check.query([]).unwrap().next().unwrap().is_none());
}

#[test]
fn core_migration_creates_all_tables_once() {
    let ledger = TestLedger::new();
    ledger.reopen().unwrap();
    let connection = ledger.raw_connection();
    let actual = connection
        .prepare("SELECT name FROM sqlite_schema WHERE type = 'table'")
        .unwrap()
        .query_map([], |row| row.get::<_, String>(0))
        .unwrap()
        .collect::<Result<BTreeSet<_>, _>>()
        .unwrap();
    let migration_count: i64 = connection
        .query_row("SELECT COUNT(*) FROM schema_migrations", [], |row| {
            row.get(0)
        })
        .unwrap();

    for expected in CORE_TABLES {
        assert!(actual.contains(expected), "missing table {expected}");
    }
    assert_eq!(migration_count, 2);
}

#[test]
fn v1_migration_source_is_byte_identical_to_the_task4_release() {
    assert_eq!(migration_checksum(TASK4_V1_MIGRATION), TASK4_V1_CHECKSUM);
}

#[test]
fn a_real_task4_sqlcipher_database_upgrades_to_v2_without_losing_facts() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("task4-v1.db");
    let connection = create_task4_database(&path);
    let identities = [
        ("老人-01", "field session one", "recording session one"),
        ("subject a", "field/session/two", "recording/session/two"),
        ("a/b", "现场 会话/三", "录音 会话/三"),
    ];
    for (index, (subject, field_session, recording_session)) in identities.iter().enumerate() {
        connection
            .execute(
                "INSERT INTO subjects(subject_id, status, created_at)
                 VALUES (?1, 'active', '2026-01-01T00:00:00Z')",
                [subject],
            )
            .unwrap();
        connection
            .execute(
                "INSERT INTO field_sessions(
                     session_id, subject_id, status, request_id, payload_json, created_at
                 ) VALUES (?1, ?2, 'created', ?3, '{}', '2026-01-01T00:00:00Z')",
                params![field_session, subject, format!("field-request-{index}")],
            )
            .unwrap();
        connection
            .execute(
                "INSERT INTO recording_sessions(
                     recording_session_id, subject_id, field_session_id, status,
                     request_id, payload_json, created_at
                 ) VALUES (?1, ?2, ?3, 'created', ?4, '{}', '2026-01-01T00:00:00Z')",
                params![
                    recording_session,
                    subject,
                    field_session,
                    format!("recording-request-{index}")
                ],
            )
            .unwrap();
    }
    drop(connection);

    let ledger = Ledger::open(&path, &TestKeySource::new(test_master_key())).unwrap();

    for (index, (raw_subject, field_session, recording_session)) in identities.iter().enumerate() {
        let subject = SubjectId::parse(*raw_subject).unwrap();
        let sessions = ledger.list_sessions(&subject).unwrap();
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].session_id, *field_session);
        assert_eq!(sessions[0].subject_id, subject);
        let recording = ledger
            .start_recording_session(
                &subject,
                recording_session,
                &format!("recording-request-{index}"),
            )
            .unwrap();
        assert_eq!(recording.recording_session_id, *recording_session);
        assert_eq!(recording.subject_id, subject);
    }

    let root = FieldEvidence::bootstrap_evidence_root(directory.path(), "evidence").unwrap();
    let evidence_root = root.path().to_path_buf();
    let field = FieldEvidence::open(&path, root, &TestKeySource::new(test_master_key())).unwrap();
    for (index, (raw_subject, _, recording_session)) in identities.iter().enumerate() {
        let subject = SubjectId::parse(*raw_subject).unwrap();
        let sequence_number = u64::try_from(index).unwrap();
        let audio = format!("legacy-compatible-audio-{index}");
        field
            .commit_recording_chunk(
                &subject,
                recording_session,
                sequence_number,
                audio.as_bytes(),
            )
            .unwrap();
        let stored = field
            .read_recording_chunk(&subject, recording_session, sequence_number)
            .unwrap();
        assert_eq!(stored.plaintext(), audio.as_bytes());

        let record = field
            .find_recording_chunk(&subject, recording_session, sequence_number)
            .unwrap()
            .unwrap();
        assert!(!record.object_name.contains(raw_subject));
        assert!(!record.object_name.contains(recording_session));
        assert!(evidence_root.join(&record.object_name).is_file());
        assert_strict_derived_object_name(&record.object_name, sequence_number);
    }

    let connection = open_raw_connection(&path);
    let subject_count: i64 = connection
        .query_row("SELECT COUNT(*) FROM subjects", [], |row| row.get(0))
        .unwrap();
    let versions = connection
        .prepare("SELECT version FROM schema_migrations ORDER BY version")
        .unwrap()
        .query_map([], |row| row.get::<_, i64>(0))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(subject_count, 3);
    assert_eq!(versions, vec![1, 2]);
}

fn assert_strict_derived_object_name(object_name: &str, index: u64) {
    let components = object_name.split('/').collect::<Vec<_>>();
    assert_eq!(components.len(), 4);
    assert_eq!(components[0], "objects");
    for component in &components[1..=2] {
        assert_eq!(component.len(), 64);
        assert!(
            component
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        );
    }
    assert_eq!(components[3], format!("{index:020}.hpae"));
}

#[test]
fn v2_checksum_mismatch_is_rejected() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("bad-v2-checksum.db");
    drop(Ledger::open(&path, &TestKeySource::new(test_master_key())).unwrap());
    let connection = open_raw_connection(&path);
    connection
        .execute(
            "UPDATE schema_migrations SET checksum = 'tampered' WHERE version = 2",
            [],
        )
        .unwrap();
    drop(connection);

    assert!(matches!(
        Ledger::open(&path, &TestKeySource::new(test_master_key())),
        Err(LedgerError::Migration)
    ));
}

#[test]
fn partial_v2_schema_is_rejected_without_recording_a_half_migration() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("partial-v2.db");
    let connection = create_task4_database(&path);
    connection
        .execute_batch("CREATE TABLE evidence_store_binding(poison TEXT NOT NULL);")
        .unwrap();
    drop(connection);

    assert!(matches!(
        Ledger::open(&path, &TestKeySource::new(test_master_key())),
        Err(LedgerError::Migration)
    ));

    let connection = open_raw_connection(&path);
    let versions = connection
        .prepare("SELECT version FROM schema_migrations ORDER BY version")
        .unwrap()
        .query_map([], |row| row.get::<_, i64>(0))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    let poison_columns: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM pragma_table_info('evidence_store_binding')
             WHERE name = 'poison'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(versions, vec![1]);
    assert_eq!(poison_columns, 1);
}

#[test]
fn future_migration_versions_are_rejected() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("future-version.db");
    drop(Ledger::open(&path, &TestKeySource::new(test_master_key())).unwrap());
    let connection = open_raw_connection(&path);
    connection
        .execute(
            "INSERT INTO schema_migrations(version, checksum, applied_at)
             VALUES (3, 'future', '2026-01-01T00:00:00Z')",
            [],
        )
        .unwrap();
    drop(connection);

    assert!(matches!(
        Ledger::open(&path, &TestKeySource::new(test_master_key())),
        Err(LedgerError::Migration)
    ));
}

#[test]
fn schema_drift_from_a_missing_required_trigger_is_rejected() {
    let ledger = TestLedger::new();
    ledger
        .raw_connection()
        .execute_batch("DROP TRIGGER trg_audit_events_block_delete;")
        .unwrap();

    assert!(matches!(ledger.reopen(), Err(LedgerError::Migration)));
}

#[test]
fn schema_drift_from_a_missing_required_index_is_rejected() {
    let ledger = TestLedger::new();
    ledger
        .raw_connection()
        .execute_batch("DROP INDEX idx_recording_sessions_subject_created;")
        .unwrap();

    assert!(matches!(ledger.reopen(), Err(LedgerError::Migration)));
}

#[test]
fn validated_ledger_operations_do_not_repeat_schema_validation() {
    let ledger = TestLedger::new();
    let subject = ledger.insert_subject("subject-a");
    ledger
        .raw_connection()
        .execute_batch("DROP INDEX idx_consent_versions_subject_created;")
        .unwrap();

    let ordinary_read = ledger.ledger().consent_version_count(&subject);
    let explicit_reopen = ledger.reopen();

    assert_eq!(ordinary_read, Ok(0));
    assert!(matches!(explicit_reopen, Err(LedgerError::Migration)));
}

#[test]
fn validated_ledger_reads_do_not_request_a_writer_reservation() {
    let ledger = TestLedger::new();
    let subject = ledger.insert_subject("subject-a");
    let writer = ledger.raw_connection();
    writer.execute_batch("BEGIN IMMEDIATE;").unwrap();

    let started = Instant::now();
    let read = ledger.ledger().consent_version_count(&subject);
    let elapsed = started.elapsed();
    writer.execute_batch("ROLLBACK;").unwrap();

    assert_eq!(read, Ok(0));
    assert!(
        elapsed < Duration::from_secs(1),
        "read waited {elapsed:?} behind an unrelated writer reservation"
    );
}

#[test]
fn schema_migration_source_checksum_mismatch_is_rejected() {
    let ledger = TestLedger::new();
    let connection = ledger.raw_connection();
    let has_checksum = pragma_rows(&connection, "table_info", "schema_migrations", |row| {
        row.get::<_, String>(1)
    })
    .iter()
    .any(|column| column == "checksum");
    if !has_checksum {
        connection
            .execute_batch(
                "ALTER TABLE schema_migrations
                 ADD COLUMN checksum TEXT NOT NULL DEFAULT 'tampered';",
            )
            .unwrap();
    }
    connection
        .execute(
            "UPDATE schema_migrations SET checksum = ?1 WHERE version = 1",
            ["tampered"],
        )
        .unwrap();
    drop(connection);

    assert!(matches!(ledger.reopen(), Err(LedgerError::Migration)));
}

#[test]
fn version_row_with_correct_checksum_but_missing_schema_objects_is_rejected() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("incomplete.db");
    let connection = open_raw_connection(&path);
    connection
        .execute_batch(
            "CREATE TABLE schema_migrations (
                 version INTEGER NOT NULL PRIMARY KEY,
                 checksum TEXT NOT NULL,
                 applied_at TEXT NOT NULL
             );",
        )
        .unwrap();
    connection
        .execute(
            "INSERT INTO schema_migrations(version, checksum, applied_at)
             VALUES (1, ?1, '2026-01-01T00:00:00Z')",
            [migration_source_checksum()],
        )
        .unwrap();
    drop(connection);

    let result = Ledger::open(&path, &TestKeySource::new(test_master_key()));
    assert!(matches!(result, Err(LedgerError::Migration)));
}

#[test]
fn every_subject_fact_table_has_a_required_subject_foreign_key_and_time_index() {
    let ledger = TestLedger::new();
    let connection = ledger.raw_connection();

    for table in SUBJECT_FACT_TABLES {
        let columns = pragma_rows(&connection, "table_info", table, |row| {
            Ok((row.get::<_, String>(1)?, row.get::<_, i64>(3)?))
        });
        assert!(
            columns
                .iter()
                .any(|(name, not_null)| name == "subject_id" && *not_null == 1),
            "{table}.subject_id must be NOT NULL"
        );

        let foreign_keys = pragma_rows(&connection, "foreign_key_list", table, |row| {
            Ok((row.get::<_, String>(2)?, row.get::<_, String>(3)?))
        });
        assert!(
            foreign_keys
                .iter()
                .any(|(target, from)| target == "subjects" && from == "subject_id"),
            "{table}.subject_id must reference subjects"
        );

        assert!(
            has_index_columns(&connection, table, &["subject_id", "created_at"]),
            "{table} must index (subject_id, created_at)"
        );
    }
}

#[test]
fn request_and_source_segment_columns_are_indexed() {
    let ledger = TestLedger::new();
    let connection = ledger.raw_connection();

    for table in CORE_TABLES {
        let columns = pragma_rows(&connection, "table_info", table, |row| {
            row.get::<_, String>(1)
        });
        if columns.iter().any(|name| name == "request_id") {
            assert!(
                has_index_prefix(&connection, table, "request_id"),
                "{table}.request_id must be indexed"
            );
        }
        if columns.iter().any(|name| name == "source_segment_id") {
            assert!(
                has_index_prefix(&connection, table, "source_segment_id"),
                "{table}.source_segment_id must be indexed"
            );
        }
    }
}

#[test]
fn connection_enforces_required_safety_pragmas() {
    let ledger = TestLedger::new();
    let connection = ledger.raw_connection();

    let foreign_keys: i64 = connection
        .pragma_query_value(None, "foreign_keys", |row| row.get(0))
        .unwrap();
    let journal_mode: String = connection
        .pragma_query_value(None, "journal_mode", |row| row.get(0))
        .unwrap();
    let synchronous: i64 = connection
        .pragma_query_value(None, "synchronous", |row| row.get(0))
        .unwrap();
    let busy_timeout: i64 = connection
        .pragma_query_value(None, "busy_timeout", |row| row.get(0))
        .unwrap();

    assert_eq!(foreign_keys, 1);
    assert_eq!(journal_mode.to_ascii_lowercase(), "wal");
    assert_eq!(synchronous, 2);
    assert_eq!(busy_timeout, 5_000);
}

fn pragma_rows<T>(
    connection: &rusqlite::Connection,
    pragma: &str,
    table: &str,
    map: impl FnMut(&rusqlite::Row<'_>) -> rusqlite::Result<T>,
) -> Vec<T> {
    let sql = format!("PRAGMA {pragma}('{table}')");
    connection
        .prepare(&sql)
        .unwrap()
        .query_map([], map)
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap()
}

fn has_index_prefix(connection: &rusqlite::Connection, table: &str, column: &str) -> bool {
    pragma_rows(connection, "index_list", table, |row| {
        row.get::<_, String>(1)
    })
    .iter()
    .any(|index| {
        pragma_rows(connection, "index_info", index, |row| {
            row.get::<_, String>(2)
        })
        .first()
        .is_some_and(|indexed| indexed == column)
    })
}

fn has_index_columns(connection: &rusqlite::Connection, table: &str, columns: &[&str]) -> bool {
    pragma_rows(connection, "index_list", table, |row| {
        row.get::<_, String>(1)
    })
    .iter()
    .any(|index| {
        let indexed = pragma_rows(connection, "index_info", index, |row| {
            row.get::<_, String>(2)
        });
        indexed == columns
    })
}

#[allow(dead_code)]
fn optional_scalar(
    connection: &rusqlite::Connection,
    sql: &str,
) -> rusqlite::Result<Option<String>> {
    connection.query_row(sql, [], |row| row.get(0)).optional()
}

struct RelationshipCase {
    name: &'static str,
    sql: &'static str,
    cross_subject: Vec<Value>,
    same_subject: Vec<Value>,
}

fn insert_relationship_parents(connection: &rusqlite::Connection) {
    for (suffix, subject, consent_id) in [("a", "subject-a", 101_i64), ("b", "subject-b", 202_i64)]
    {
        connection
            .execute(
                "INSERT INTO consent_versions(
                     consent_version_id, subject_id, version, status, scopes_json,
                     request_id, created_at
                 ) VALUES (?1, ?2, 1, 'confirmed', json_array('audio_recording'), ?3,
                           '2026-01-01T00:00:00Z')",
                params![consent_id, subject, format!("parent-consent-{suffix}")],
            )
            .unwrap();
        connection
            .execute(
                "INSERT INTO field_sessions(
                     session_id, subject_id, status, request_id, payload_json, created_at
                 ) VALUES (?1, ?2, 'created', ?3, '{}', '2026-01-01T00:00:00Z')",
                params![
                    format!("field-{suffix}"),
                    subject,
                    format!("parent-field-{suffix}")
                ],
            )
            .unwrap();
        connection
            .execute(
                "INSERT INTO recording_sessions(
                     recording_session_id, subject_id, field_session_id, status,
                     request_id, payload_json, created_at
                 ) VALUES (?1, ?2, NULL, 'created', ?3, '{}', '2026-01-01T00:00:00Z')",
                params![
                    format!("recording-{suffix}"),
                    subject,
                    format!("parent-recording-{suffix}")
                ],
            )
            .unwrap();
        connection
            .execute(
                "INSERT INTO transcript_segments(
                     segment_id, subject_id, recording_session_id, sequence_number, status,
                     request_id, payload_json, created_at
                 ) VALUES (?1, ?2, NULL, 1, 'created', ?3, '{}', '2026-01-01T00:00:00Z')",
                params![
                    format!("segment-{suffix}"),
                    subject,
                    format!("parent-segment-{suffix}")
                ],
            )
            .unwrap();
        connection
            .execute(
                "INSERT INTO redaction_findings(
                     finding_id, subject_id, source_segment_id, status, request_id,
                     payload_json, created_at
                 ) VALUES (?1, ?2, ?3, 'created', ?4, '{}',
                           '2026-01-01T00:00:00Z')",
                params![
                    format!("finding-{suffix}"),
                    subject,
                    format!("segment-{suffix}"),
                    format!("parent-finding-{suffix}")
                ],
            )
            .unwrap();
        connection
            .execute(
                "INSERT INTO agent_runs(
                     agent_run_id, subject_id, status, request_id, payload_json, created_at
                 ) VALUES (?1, ?2, 'created', ?3, '{}', '2026-01-01T00:00:00Z')",
                params![
                    format!("agent-{suffix}"),
                    subject,
                    format!("parent-agent-{suffix}")
                ],
            )
            .unwrap();
        connection
            .execute(
                "INSERT INTO asset_claims(
                     claim_id, subject_id, source_segment_id, status, request_id,
                     payload_json, created_at
                 ) VALUES (?1, ?2, NULL, 'created', ?3, '{}', '2026-01-01T00:00:00Z')",
                params![
                    format!("claim-{suffix}"),
                    subject,
                    format!("parent-claim-{suffix}")
                ],
            )
            .unwrap();
    }
}

fn relationship_cases() -> Vec<RelationshipCase> {
    vec![
        RelationshipCase {
            name: "consent_versions -> consent_scope_events",
            sql: "INSERT INTO consent_scope_events(
                      scope_event_id, consent_version_id, subject_id, scope, action,
                      request_id, payload_json, created_at
                  ) VALUES (?1, ?2, 'subject-a', 'audio_recording', 'granted', ?3, '{}',
                            '2026-01-02T00:00:00Z')",
            cross_subject: vec![
                text("scope-cross"),
                Value::Integer(202),
                text("scope-cross"),
            ],
            same_subject: vec![
                text("scope-valid"),
                Value::Integer(101),
                text("scope-valid"),
            ],
        },
        RelationshipCase {
            name: "field_sessions -> recording_sessions",
            sql: "INSERT INTO recording_sessions(
                      recording_session_id, subject_id, field_session_id, status,
                      request_id, payload_json, created_at
                  ) VALUES (?1, 'subject-a', ?2, 'created', ?3, '{}',
                            '2026-01-02T00:00:00Z')",
            cross_subject: values(&["recording-field-cross", "field-b", "recording-field-cross"]),
            same_subject: values(&["recording-field-valid", "field-a", "recording-field-valid"]),
        },
        RelationshipCase {
            name: "recording_sessions -> recording_chunks",
            sql: "INSERT INTO recording_chunks(
                      chunk_id, subject_id, recording_session_id, sequence_number, status,
                      request_id, payload_json, created_at
                  ) VALUES (?1, 'subject-a', ?2, 1, 'created', ?3, '{}',
                            '2026-01-02T00:00:00Z')",
            cross_subject: values(&["chunk-cross", "recording-b", "chunk-cross"]),
            same_subject: values(&["chunk-valid", "recording-a", "chunk-valid"]),
        },
        RelationshipCase {
            name: "recording_sessions -> transcript_segments",
            sql: "INSERT INTO transcript_segments(
                      segment_id, subject_id, recording_session_id, sequence_number, status,
                      request_id, payload_json, created_at
                  ) VALUES (?1, 'subject-a', ?2, 2, 'created', ?3, '{}',
                            '2026-01-02T00:00:00Z')",
            cross_subject: values(&[
                "segment-recording-cross",
                "recording-b",
                "segment-recording-cross",
            ]),
            same_subject: values(&[
                "segment-recording-valid",
                "recording-a",
                "segment-recording-valid",
            ]),
        },
        RelationshipCase {
            name: "transcript_segments -> transcript_revisions",
            sql: "INSERT INTO transcript_revisions(
                      revision_id, subject_id, source_segment_id, version, status,
                      request_id, payload_json, created_at
                  ) VALUES (?1, 'subject-a', ?2, 1, 'created', ?3, '{}',
                            '2026-01-02T00:00:00Z')",
            cross_subject: values(&["revision-cross", "segment-b", "revision-cross"]),
            same_subject: values(&["revision-valid", "segment-a", "revision-valid"]),
        },
        RelationshipCase {
            name: "transcript_segments -> redaction_findings",
            sql: "INSERT INTO redaction_findings(
                      finding_id, subject_id, source_segment_id, status, request_id,
                      payload_json, created_at
                  ) VALUES (?1, 'subject-a', ?2, 'created', ?3, '{}',
                            '2026-01-02T00:00:00Z')",
            cross_subject: values(&["finding-cross", "segment-b", "finding-cross"]),
            same_subject: values(&["finding-valid", "segment-a", "finding-valid"]),
        },
        RelationshipCase {
            name: "redaction_findings -> redaction_revisions",
            sql: "INSERT INTO redaction_revisions(
                      redaction_revision_id, subject_id, finding_id, version, status,
                      request_id, payload_json, created_at
                  ) VALUES (?1, 'subject-a', ?2, 1, 'created', ?3, '{}',
                            '2026-01-02T00:00:00Z')",
            cross_subject: values(&["redaction-cross", "finding-b", "redaction-cross"]),
            same_subject: values(&["redaction-valid", "finding-a", "redaction-valid"]),
        },
        RelationshipCase {
            name: "transcript_segments -> dialogue_turns",
            sql: "INSERT INTO dialogue_turns(
                      turn_id, subject_id, source_segment_id, sequence_number, status,
                      request_id, payload_json, created_at
                  ) VALUES (?1, 'subject-a', ?2, 1, 'created', ?3, '{}',
                            '2026-01-02T00:00:00Z')",
            cross_subject: values(&["turn-cross", "segment-b", "turn-cross"]),
            same_subject: values(&["turn-valid", "segment-a", "turn-valid"]),
        },
        RelationshipCase {
            name: "transcript_segments -> asset_claims",
            sql: "INSERT INTO asset_claims(
                      claim_id, subject_id, source_segment_id, status, request_id,
                      payload_json, created_at
                  ) VALUES (?1, 'subject-a', ?2, 'created', ?3, '{}',
                            '2026-01-02T00:00:00Z')",
            cross_subject: values(&["claim-segment-cross", "segment-b", "claim-segment-cross"]),
            same_subject: values(&["claim-segment-valid", "segment-a", "claim-segment-valid"]),
        },
        RelationshipCase {
            name: "transcript_segments -> asset_source_links",
            sql: "INSERT INTO asset_source_links(
                      source_link_id, subject_id, claim_id, source_segment_id, status,
                      request_id, payload_json, created_at
                  ) VALUES (?1, 'subject-a', 'claim-a', ?2, 'created', ?3, '{}',
                            '2026-01-02T00:00:00Z')",
            cross_subject: values(&["link-segment-cross", "segment-b", "link-segment-cross"]),
            same_subject: values(&["link-segment-valid", "segment-a", "link-segment-valid"]),
        },
        RelationshipCase {
            name: "transcript_segments -> language_feature_observations",
            sql: "INSERT INTO language_feature_observations(
                      observation_id, subject_id, source_segment_id, status, request_id,
                      payload_json, created_at
                  ) VALUES (?1, 'subject-a', ?2, 'created', ?3, '{}',
                            '2026-01-02T00:00:00Z')",
            cross_subject: values(&["language-cross", "segment-b", "language-cross"]),
            same_subject: values(&["language-valid", "segment-a", "language-valid"]),
        },
        RelationshipCase {
            name: "agent_runs -> agent_plans",
            sql: "INSERT INTO agent_plans(
                      plan_id, plan_lineage_id, subject_id, agent_run_id, version, status, request_id,
                      payload_json, created_at
                  ) VALUES (?1, ?1, 'subject-a', ?2, 1, 'created', ?3, '{}',
                            '2026-01-02T00:00:00Z')",
            cross_subject: values(&["plan-cross", "agent-b", "plan-cross"]),
            same_subject: values(&["plan-valid", "agent-a", "plan-valid"]),
        },
        RelationshipCase {
            name: "agent_runs -> tool_calls",
            sql: "INSERT INTO tool_calls(
                      tool_call_id, subject_id, agent_run_id, status, request_id,
                      payload_json, created_at
                  ) VALUES (?1, 'subject-a', ?2, 'created', ?3, '{}',
                            '2026-01-02T00:00:00Z')",
            cross_subject: values(&["tool-cross", "agent-b", "tool-cross"]),
            same_subject: values(&["tool-valid", "agent-a", "tool-valid"]),
        },
        RelationshipCase {
            name: "asset_claims -> asset_source_links",
            sql: "INSERT INTO asset_source_links(
                      source_link_id, subject_id, claim_id, source_segment_id, status,
                      request_id, payload_json, created_at
                  ) VALUES (?1, 'subject-a', ?2, 'segment-a', 'created', ?3, '{}',
                            '2026-01-02T00:00:00Z')",
            cross_subject: values(&["link-claim-cross", "claim-b", "link-claim-cross"]),
            same_subject: values(&["link-claim-valid", "claim-a", "link-claim-valid"]),
        },
        RelationshipCase {
            name: "asset_claims -> asset_reviews",
            sql: "INSERT INTO asset_reviews(
                      review_id, subject_id, claim_id, version, status, request_id,
                      payload_json, created_at
                  ) VALUES (?1, 'subject-a', ?2, 1, 'created', ?3, '{}',
                            '2026-01-02T00:00:00Z')",
            cross_subject: values(&["review-cross", "claim-b", "review-cross"]),
            same_subject: values(&["review-valid", "claim-a", "review-valid"]),
        },
    ]
}

fn values(values: &[&str]) -> Vec<Value> {
    values.iter().map(|value| text(value)).collect()
}

fn text(value: &str) -> Value {
    Value::Text(value.to_owned())
}

fn is_foreign_key_constraint(error: &rusqlite::Error) -> bool {
    matches!(
        error,
        rusqlite::Error::SqliteFailure(code, _)
            if code.extended_code == rusqlite::ffi::SQLITE_CONSTRAINT_FOREIGNKEY
    )
}

fn is_check_constraint(error: &rusqlite::Error) -> bool {
    matches!(
        error,
        rusqlite::Error::SqliteFailure(code, _)
            if code.extended_code == rusqlite::ffi::SQLITE_CONSTRAINT_CHECK
    )
}

fn is_unique_constraint(error: &rusqlite::Error) -> bool {
    matches!(
        error,
        rusqlite::Error::SqliteFailure(code, _)
            if code.extended_code == rusqlite::ffi::SQLITE_CONSTRAINT_UNIQUE
                || code.extended_code == rusqlite::ffi::SQLITE_CONSTRAINT_PRIMARYKEY
    )
}

fn is_semantic_constraint(error: &rusqlite::Error) -> bool {
    is_check_constraint(error)
        || matches!(
            error,
            rusqlite::Error::SqliteFailure(code, _)
                if code.extended_code == rusqlite::ffi::SQLITE_CONSTRAINT_TRIGGER
        )
}

fn migration_source_checksum() -> String {
    migration_checksum(include_str!("../migrations/0001_core.sql"))
}

fn migration_checksum(source: &str) -> String {
    let digest = Sha256::digest(source.as_bytes());
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn create_task4_database(path: &std::path::Path) -> rusqlite::Connection {
    let connection = open_raw_connection(path);
    connection.execute_batch(MIGRATION_TABLE).unwrap();
    connection.execute_batch(TASK4_V1_MIGRATION).unwrap();
    connection
        .execute(
            "INSERT INTO schema_migrations(version, checksum, applied_at)
             VALUES (1, ?1, '2026-01-01T00:00:00Z')",
            [TASK4_V1_CHECKSUM],
        )
        .unwrap();
    connection
}
