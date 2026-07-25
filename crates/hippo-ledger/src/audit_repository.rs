use hippo_domain::SubjectId;
use rusqlite::{Connection, Transaction, params};

use crate::LedgerError;

pub(crate) struct AuditRepository;

impl AuditRepository {
    pub(crate) fn append_in_transaction(
        transaction: &Transaction<'_>,
        subject: &SubjectId,
        event_type: &str,
        request_id: &str,
        payload: &serde_json::Value,
    ) -> Result<(), LedgerError> {
        append(transaction, subject, event_type, request_id, payload)
    }

    pub(crate) fn count_by_event_type(
        connection: &Connection,
        subject: &SubjectId,
        event_type: &str,
    ) -> Result<i64, LedgerError> {
        connection
            .query_row(
                "SELECT COUNT(*) FROM audit_events WHERE subject_id = ?1 AND event_type = ?2",
                params![subject.as_str(), event_type],
                |row| row.get(0),
            )
            .map_err(|_| LedgerError::Database)
    }
}

fn append(
    connection: &Connection,
    subject: &SubjectId,
    event_type: &str,
    request_id: &str,
    payload: &serde_json::Value,
) -> Result<(), LedgerError> {
    if event_type.trim().is_empty() || request_id.trim().is_empty() {
        return Err(LedgerError::InvalidRequest);
    }
    let payload_json = serde_json::to_string(payload).map_err(|_| LedgerError::InvalidRequest)?;
    connection
        .execute(
            "INSERT INTO audit_events(
                 audit_id, subject_id, event_type, request_id, payload_json, created_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                uuid::Uuid::new_v4().to_string(),
                subject.as_str(),
                event_type,
                request_id,
                payload_json,
                chrono::Utc::now().to_rfc3339()
            ],
        )
        .map_err(|_| LedgerError::Database)?;
    Ok(())
}
