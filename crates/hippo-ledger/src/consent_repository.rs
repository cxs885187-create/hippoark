use std::collections::BTreeSet;

use hippo_domain::{ConsentScope, SubjectId};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};

use crate::{AuditRepository, LedgerError};

pub(crate) struct ConsentRepository;

impl ConsentRepository {
    pub(crate) fn confirm_consent(
        connection: &mut Connection,
        subject: &SubjectId,
        scopes: &[ConsentScope],
        request_id: &str,
    ) -> Result<i64, LedgerError> {
        if request_id.trim().is_empty() || scopes.is_empty() {
            return Err(LedgerError::InvalidRequest);
        }

        let canonical_scopes = scopes.iter().copied().collect::<BTreeSet<_>>();
        let scopes_json =
            serde_json::to_string(&canonical_scopes).map_err(|_| LedgerError::InvalidRequest)?;
        let transaction = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|_| LedgerError::Database)?;

        let existing = transaction
            .query_row(
                "SELECT version, subject_id, scopes_json
                 FROM consent_versions
                 WHERE request_id = ?1",
                [request_id],
                |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                    ))
                },
            )
            .optional()
            .map_err(|_| LedgerError::Database)?;
        if let Some((version, stored_subject, stored_scopes)) = existing {
            if stored_subject == subject.as_str() && stored_scopes == scopes_json {
                transaction.commit().map_err(|_| LedgerError::Database)?;
                return Ok(version);
            }
            return Err(LedgerError::IdempotencyConflict);
        }

        let version = transaction
            .query_row(
                "SELECT COALESCE(MAX(version), 0) + 1
                 FROM consent_versions
                 WHERE subject_id = ?1",
                [subject.as_str()],
                |row| row.get::<_, i64>(0),
            )
            .map_err(|_| LedgerError::Database)?;
        let now = chrono::Utc::now().to_rfc3339();
        transaction
            .execute(
                "INSERT INTO consent_versions(
                     subject_id, version, status, scopes_json, request_id, created_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    subject.as_str(),
                    version,
                    "confirmed",
                    scopes_json,
                    request_id,
                    now
                ],
            )
            .map_err(|_| LedgerError::Database)?;
        let consent_version_id = transaction.last_insert_rowid();

        for scope in &canonical_scopes {
            let scope_value =
                serde_json::to_value(scope).map_err(|_| LedgerError::InvalidRequest)?;
            let scope_name = scope_value.as_str().ok_or(LedgerError::InvalidRequest)?;
            transaction
                .execute(
                    "INSERT INTO consent_scope_events(
                         scope_event_id, consent_version_id, subject_id, scope, action,
                         request_id, payload_json, created_at
                     ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                    params![
                        uuid::Uuid::new_v4().to_string(),
                        consent_version_id,
                        subject.as_str(),
                        scope_name,
                        "granted",
                        request_id,
                        "{}",
                        now
                    ],
                )
                .map_err(|_| LedgerError::Database)?;
        }

        let audit_payload = serde_json::json!({ "scopes": &canonical_scopes });
        AuditRepository::append_in_transaction(
            &transaction,
            subject,
            "consent_confirmed",
            request_id,
            &audit_payload,
        )?;
        transaction.commit().map_err(|_| LedgerError::Database)?;
        Ok(version)
    }

    pub(crate) fn version_count(
        connection: &Connection,
        subject: &SubjectId,
    ) -> Result<i64, LedgerError> {
        connection
            .query_row(
                "SELECT COUNT(*) FROM consent_versions WHERE subject_id = ?1",
                [subject.as_str()],
                |row| row.get(0),
            )
            .map_err(|_| LedgerError::Database)
    }

    pub(crate) fn scope_event_count(
        connection: &Connection,
        subject: &SubjectId,
    ) -> Result<i64, LedgerError> {
        connection
            .query_row(
                "SELECT COUNT(*) FROM consent_scope_events WHERE subject_id = ?1",
                [subject.as_str()],
                |row| row.get(0),
            )
            .map_err(|_| LedgerError::Database)
    }
}
