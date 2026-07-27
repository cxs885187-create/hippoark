use hippo_domain::SubjectId;
use rusqlite::{OptionalExtension, Transaction, params};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::{MemoryError, map_write_error, schema, validate_subject};

const MAX_REASON_CODE_BYTES: usize = 64;
const TARGET_KIND: &str = "l0_turn";

#[derive(Clone, Eq, PartialEq)]
pub(crate) struct PurgeReceipt {
    tombstone_id: Uuid,
    subject_id: SubjectId,
    l0_id: Uuid,
    request_id: Uuid,
    reason_code: String,
}

impl std::fmt::Debug for PurgeReceipt {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PurgeReceipt")
            .field("tombstone_id", &"REDACTED")
            .field("subject_id", &"REDACTED")
            .field("l0_id", &"REDACTED")
            .field("request_id", &"REDACTED")
            .field("reason_code", &self.reason_code)
            .finish()
    }
}

pub(crate) fn purge_l0(
    transaction: &Transaction<'_>,
    subject_id: &SubjectId,
    l0_id: Uuid,
    request_id: Uuid,
    reason_code: &str,
) -> Result<PurgeReceipt, MemoryError> {
    validate_subject(subject_id)?;
    if l0_id.is_nil() || request_id.is_nil() || !valid_reason_code(reason_code) {
        return Err(MemoryError::InvalidRequest);
    }
    let payload_digest = purge_payload_digest(subject_id, l0_id, reason_code);
    if let Some(stored) = find_replay(transaction, request_id)? {
        if stored.subject_id != subject_id.as_str()
            || stored.target_kind != TARGET_KIND
            || stored.target_id != l0_id.to_string()
            || stored.reason_code != reason_code
            || stored.request_id != request_id.to_string()
            || stored.payload_digest != payload_digest
        {
            return Err(MemoryError::IdempotencyConflict);
        }
        return Ok(PurgeReceipt {
            tombstone_id: parse_uuid(stored.tombstone_id).map_err(|_| MemoryError::Database)?,
            subject_id: subject_id.clone(),
            l0_id,
            request_id,
            reason_code: reason_code.to_owned(),
        });
    }
    let exists = transaction
        .query_row(
            "SELECT EXISTS(
                SELECT 1 FROM memory_l0_turns WHERE subject_id = ?1 AND l0_id = ?2
             )",
            params![subject_id.as_str(), l0_id.to_string()],
            |row| row.get::<_, i64>(0),
        )
        .map_err(|_| MemoryError::Database)?;
    if exists != 1 {
        return Err(MemoryError::NotFound);
    }

    let receipt = PurgeReceipt {
        tombstone_id: Uuid::new_v4(),
        subject_id: subject_id.clone(),
        l0_id,
        request_id,
        reason_code: reason_code.to_owned(),
    };
    transaction
        .execute(
            "INSERT INTO memory_tombstones(
                tombstone_id, subject_id, target_kind, target_id, reason_code,
                request_id, payload_sha256, created_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                receipt.tombstone_id.to_string(),
                subject_id.as_str(),
                TARGET_KIND,
                l0_id.to_string(),
                reason_code,
                request_id.to_string(),
                payload_digest,
                chrono::Utc::now().to_rfc3339(),
            ],
        )
        .map_err(map_write_error)?;
    transaction
        .execute(
            "DELETE FROM memory_embeddings WHERE subject_id = ?1 AND atom_id IN (
                SELECT atom_id FROM memory_l1_atoms WHERE subject_id = ?1 AND l0_id = ?2
             )",
            params![subject_id.as_str(), l0_id.to_string()],
        )
        .map_err(map_write_error)?;
    transaction
        .execute(
            "DELETE FROM memory_source_links WHERE subject_id = ?1 AND l0_id = ?2",
            params![subject_id.as_str(), l0_id.to_string()],
        )
        .map_err(map_write_error)?;
    transaction
        .execute(
            "DELETE FROM memory_l1_atoms WHERE subject_id = ?1 AND l0_id = ?2",
            params![subject_id.as_str(), l0_id.to_string()],
        )
        .map_err(map_write_error)?;
    let deleted = transaction
        .execute(
            "DELETE FROM memory_l0_turns WHERE subject_id = ?1 AND l0_id = ?2",
            params![subject_id.as_str(), l0_id.to_string()],
        )
        .map_err(map_write_error)?;
    if deleted != 1 {
        return Err(MemoryError::Database);
    }
    Ok(receipt)
}

fn find_replay(
    transaction: &Transaction<'_>,
    request_id: Uuid,
) -> Result<Option<StoredTombstone>, MemoryError> {
    transaction
        .query_row(
            "SELECT tombstone_id, subject_id, target_kind, target_id, reason_code,
                    request_id, payload_sha256
             FROM memory_tombstones WHERE request_id = ?1",
            [request_id.to_string()],
            |row| {
                Ok(StoredTombstone {
                    tombstone_id: row.get(0)?,
                    subject_id: row.get(1)?,
                    target_kind: row.get(2)?,
                    target_id: row.get(3)?,
                    reason_code: row.get(4)?,
                    request_id: row.get(5)?,
                    payload_digest: row.get(6)?,
                })
            },
        )
        .optional()
        .map_err(|_| MemoryError::Database)
}

struct StoredTombstone {
    tombstone_id: String,
    subject_id: String,
    target_kind: String,
    target_id: String,
    reason_code: String,
    request_id: String,
    payload_digest: String,
}

fn valid_reason_code(reason_code: &str) -> bool {
    !reason_code.is_empty()
        && reason_code.len() <= MAX_REASON_CODE_BYTES
        && reason_code
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
}

fn purge_payload_digest(subject_id: &SubjectId, l0_id: Uuid, reason_code: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"hippo/memory-purge-l0/v1");
    update_digest(&mut hasher, subject_id.as_str().as_bytes());
    update_digest(&mut hasher, l0_id.as_bytes());
    update_digest(&mut hasher, reason_code.as_bytes());
    schema::hex(hasher.finalize().as_slice())
}

fn update_digest(hasher: &mut Sha256, value: &[u8]) {
    hasher.update((value.len() as u64).to_be_bytes());
    hasher.update(value);
}

fn parse_uuid(value: String) -> rusqlite::Result<Uuid> {
    Uuid::parse_str(&value).map_err(|_| rusqlite::Error::InvalidQuery)
}

#[cfg(test)]
mod tests {
    use hippo_domain::SubjectId;
    use rusqlite::{Connection, TransactionBehavior, params};
    use uuid::Uuid;

    use super::purge_l0;
    use crate::{MemoryError, schema};

    const SUBJECT: &str = "synthetic-purge-subject";
    const L0_MARKER: &str = "synthetic purge L0 payload marker";
    const L1_MARKER: &str = "synthetic purge L1 payload marker";

    fn seed_memory() -> (Connection, SubjectId, Uuid) {
        let mut connection = Connection::open_in_memory().unwrap();
        connection
            .pragma_update(None, "foreign_keys", "ON")
            .unwrap();
        schema::apply(&mut connection).unwrap();
        let subject_id = SubjectId::parse(SUBJECT).unwrap();
        let l0_id = Uuid::new_v4();
        let atom_id = Uuid::new_v4();
        let source_segment_id = Uuid::new_v4();
        connection
            .execute(
                "INSERT INTO memory_l0_turns(
                    l0_id, subject_id, session_id, source_turn_id, source_version_id,
                    source_revision, redaction_artifact_id, redaction_epoch, accepted_event_id,
                    approval_request_id, capture_request_id, payload_sha256, redacted_text,
                    content_origin, untrusted_instruction, consent_version, source_segment_id,
                    source_generation, source_start_byte, source_end_byte, created_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, 1, ?6, 1, ?7, ?8, ?9, ?10, ?11,
                           'quoted_participant_speech', 0, 1, ?12, 1, 0, 32, ?13)",
                params![
                    l0_id.to_string(),
                    subject_id.as_str(),
                    Uuid::new_v4().to_string(),
                    Uuid::new_v4().to_string(),
                    Uuid::new_v4().to_string(),
                    Uuid::new_v4().to_string(),
                    Uuid::new_v4().to_string(),
                    Uuid::new_v4().to_string(),
                    Uuid::new_v4().to_string(),
                    "a".repeat(64),
                    L0_MARKER,
                    source_segment_id.to_string(),
                    chrono::Utc::now().to_rfc3339(),
                ],
            )
            .unwrap();
        connection
            .execute(
                "INSERT INTO memory_l1_atoms(
                    atom_id, subject_id, l0_id, atom_type, content, confidence, importance,
                    sensitivity, authorization_scope, review_status, conflict_group_id,
                    created_by_run_id, request_id, payload_sha256, created_at
                 ) VALUES (?1, ?2, ?3, 'preference', ?4, 0.5, 0.5, 'standard',
                           'local_agent_use', 'pending_review', NULL, ?5, ?6, ?7, ?8)",
                params![
                    atom_id.to_string(),
                    subject_id.as_str(),
                    l0_id.to_string(),
                    L1_MARKER,
                    Uuid::new_v4().to_string(),
                    Uuid::new_v4().to_string(),
                    "b".repeat(64),
                    chrono::Utc::now().to_rfc3339(),
                ],
            )
            .unwrap();
        connection
            .execute(
                "INSERT INTO memory_source_links(
                    source_link_id, subject_id, atom_id, l0_id, source_segment_id,
                    start_byte, end_byte, request_id, payload_sha256, created_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, 0, 8, ?6, ?7, ?8)",
                params![
                    Uuid::new_v4().to_string(),
                    subject_id.as_str(),
                    atom_id.to_string(),
                    l0_id.to_string(),
                    source_segment_id.to_string(),
                    Uuid::new_v4().to_string(),
                    "c".repeat(64),
                    chrono::Utc::now().to_rfc3339(),
                ],
            )
            .unwrap();
        let embedding_id = Uuid::new_v4();
        let embedding_request_id = Uuid::new_v4();
        connection
            .execute(
                "INSERT INTO memory_embeddings(
                    embedding_id, subject_id, atom_id, model_id, vector, request_id,
                    payload_sha256, created_at, dimension, generation
                 ) VALUES (?1, ?2, ?3, 'synthetic-local-v1', ?4, ?5, ?6, ?7, 2, 1)",
                params![
                    embedding_id.to_string(),
                    subject_id.as_str(),
                    atom_id.to_string(),
                    [0_u8; 8].as_slice(),
                    embedding_request_id.to_string(),
                    "d".repeat(64),
                    chrono::Utc::now().to_rfc3339(),
                ],
            )
            .unwrap();
        connection
            .execute(
                "INSERT INTO memory_embedding_requests(
                    request_id, embedding_id, subject_id, atom_id, model_id, dimension,
                    generation, payload_sha256, created_at
                 ) VALUES (?1, ?2, ?3, ?4, 'synthetic-local-v1', 2, 1, ?5, ?6)",
                params![
                    embedding_request_id.to_string(),
                    embedding_id.to_string(),
                    subject_id.as_str(),
                    atom_id.to_string(),
                    "d".repeat(64),
                    chrono::Utc::now().to_rfc3339(),
                ],
            )
            .unwrap();
        (connection, subject_id, l0_id)
    }

    fn count(connection: &Connection, table: &str) -> i64 {
        let query = match table {
            "memory_l0_turns" => "SELECT COUNT(*) FROM memory_l0_turns",
            "memory_l1_atoms" => "SELECT COUNT(*) FROM memory_l1_atoms",
            "memory_source_links" => "SELECT COUNT(*) FROM memory_source_links",
            "memory_tombstones" => "SELECT COUNT(*) FROM memory_tombstones",
            "memory_embeddings" => "SELECT COUNT(*) FROM memory_embeddings",
            "memory_embedding_requests" => "SELECT COUNT(*) FROM memory_embedding_requests",
            "memory_l1_fts" => "SELECT COUNT(*) FROM memory_l1_fts",
            _ => panic!("unexpected test table"),
        };
        connection
            .query_row(query, [], |row| row.get::<_, i64>(0))
            .unwrap()
    }

    #[test]
    fn purge_removes_l0_l1_and_source_payloads_but_keeps_a_no_body_tombstone() {
        let (mut connection, subject_id, l0_id) = seed_memory();
        let request_id = Uuid::new_v4();
        let transaction = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .unwrap();

        let receipt = purge_l0(
            &transaction,
            &subject_id,
            l0_id,
            request_id,
            "consent_withdrawn",
        )
        .unwrap();
        transaction.commit().unwrap();

        assert_eq!(receipt.subject_id, subject_id);
        assert_eq!(receipt.l0_id, l0_id);
        assert_eq!(receipt.request_id, request_id);
        let receipt_debug = format!("{receipt:?}");
        assert!(!receipt_debug.contains(subject_id.as_str()));
        assert!(!receipt_debug.contains(&l0_id.to_string()));
        assert!(!receipt_debug.contains(&request_id.to_string()));
        assert_eq!(count(&connection, "memory_source_links"), 0);
        assert_eq!(count(&connection, "memory_embeddings"), 0);
        assert_eq!(count(&connection, "memory_l1_fts"), 0);
        assert_eq!(count(&connection, "memory_l1_atoms"), 0);
        assert_eq!(count(&connection, "memory_l0_turns"), 0);
        assert_eq!(count(&connection, "memory_tombstones"), 1);
        assert_eq!(count(&connection, "memory_embedding_requests"), 1);
        let tombstone = connection
            .query_row(
                "SELECT target_kind, target_id, reason_code FROM memory_tombstones",
                [],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                    ))
                },
            )
            .unwrap();
        assert_eq!(
            tombstone,
            (
                "l0_turn".to_owned(),
                l0_id.to_string(),
                "consent_withdrawn".to_owned()
            )
        );
    }

    #[test]
    fn exact_purge_replay_returns_the_original_receipt() {
        let (mut connection, subject_id, l0_id) = seed_memory();
        let request_id = Uuid::new_v4();
        let first = {
            let transaction = connection
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .unwrap();
            let receipt = purge_l0(
                &transaction,
                &subject_id,
                l0_id,
                request_id,
                "consent_withdrawn",
            )
            .unwrap();
            transaction.commit().unwrap();
            receipt
        };

        let replay = {
            let transaction = connection
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .unwrap();
            let receipt = purge_l0(
                &transaction,
                &subject_id,
                l0_id,
                request_id,
                "consent_withdrawn",
            )
            .unwrap();
            transaction.commit().unwrap();
            receipt
        };

        assert_eq!(replay, first);
        assert_eq!(count(&connection, "memory_tombstones"), 1);
    }

    #[test]
    fn purge_request_replay_conflicts_when_target_or_reason_changes() {
        let (mut connection, subject_id, l0_id) = seed_memory();
        let request_id = Uuid::new_v4();
        let transaction = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .unwrap();
        purge_l0(
            &transaction,
            &subject_id,
            l0_id,
            request_id,
            "consent_withdrawn",
        )
        .unwrap();
        transaction.commit().unwrap();

        for (changed_l0_id, changed_reason) in [
            (l0_id, "reviewer_revoked"),
            (Uuid::new_v4(), "consent_withdrawn"),
        ] {
            let transaction = connection
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .unwrap();
            assert_eq!(
                purge_l0(
                    &transaction,
                    &subject_id,
                    changed_l0_id,
                    request_id,
                    changed_reason,
                )
                .unwrap_err(),
                MemoryError::IdempotencyConflict
            );
        }
    }

    #[test]
    fn purge_request_collision_with_another_target_kind_conflicts() {
        let (mut connection, subject_id, l0_id) = seed_memory();
        let request_id = Uuid::new_v4();
        connection
            .execute(
                "INSERT INTO memory_tombstones(
                    tombstone_id, subject_id, target_kind, target_id, reason_code,
                    request_id, payload_sha256, created_at
                 ) VALUES (?1, ?2, 'source_segment', ?3, 'consent_withdrawn', ?4, ?5, ?6)",
                params![
                    Uuid::new_v4().to_string(),
                    subject_id.as_str(),
                    Uuid::new_v4().to_string(),
                    request_id.to_string(),
                    "d".repeat(64),
                    chrono::Utc::now().to_rfc3339(),
                ],
            )
            .unwrap();
        let transaction = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .unwrap();

        assert_eq!(
            purge_l0(
                &transaction,
                &subject_id,
                l0_id,
                request_id,
                "consent_withdrawn",
            )
            .unwrap_err(),
            MemoryError::IdempotencyConflict
        );
    }

    #[test]
    fn failed_payload_delete_rolls_back_the_tombstone_and_prior_link_delete() {
        let (mut connection, subject_id, l0_id) = seed_memory();
        connection
            .execute_batch(
                "CREATE TRIGGER synthetic_reject_atom_purge
                 BEFORE DELETE ON memory_l1_atoms
                 BEGIN SELECT RAISE(ABORT, 'synthetic atom purge failure'); END;",
            )
            .unwrap();
        {
            let transaction = connection
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .unwrap();
            assert_eq!(
                purge_l0(
                    &transaction,
                    &subject_id,
                    l0_id,
                    Uuid::new_v4(),
                    "consent_withdrawn",
                )
                .unwrap_err(),
                MemoryError::Database
            );
        }

        assert_eq!(count(&connection, "memory_tombstones"), 0);
        assert_eq!(count(&connection, "memory_source_links"), 1);
        assert_eq!(count(&connection, "memory_embeddings"), 1);
        assert_eq!(count(&connection, "memory_l1_fts"), 1);
        assert_eq!(count(&connection, "memory_l1_atoms"), 1);
        assert_eq!(count(&connection, "memory_l0_turns"), 1);
    }
}
