use hippo_domain::SubjectId;
use rusqlite::{Connection, params};

use crate::LedgerError;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SessionRecord {
    pub session_id: String,
    pub subject_id: SubjectId,
    pub request_id: String,
}

pub(crate) struct SubjectRepository;

impl SubjectRepository {
    pub(crate) fn insert(connection: &Connection, subject: &SubjectId) -> Result<(), LedgerError> {
        connection
            .execute(
                "INSERT INTO subjects(subject_id, status, created_at) VALUES (?1, ?2, ?3)",
                params![
                    subject.as_str(),
                    "anonymous",
                    chrono::Utc::now().to_rfc3339()
                ],
            )
            .map_err(|_| LedgerError::Database)?;
        Ok(())
    }

    pub(crate) fn insert_session(
        connection: &Connection,
        subject: &SubjectId,
        request_id: &str,
    ) -> Result<SessionRecord, LedgerError> {
        if request_id.trim().is_empty() {
            return Err(LedgerError::InvalidRequest);
        }
        let session_id = uuid::Uuid::new_v4().to_string();
        connection
            .execute(
                "INSERT INTO field_sessions(
                     session_id, subject_id, status, request_id, payload_json, created_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    session_id,
                    subject.as_str(),
                    "created",
                    request_id,
                    "{}",
                    chrono::Utc::now().to_rfc3339()
                ],
            )
            .map_err(|_| LedgerError::Database)?;
        Ok(SessionRecord {
            session_id,
            subject_id: subject.clone(),
            request_id: request_id.to_owned(),
        })
    }

    pub(crate) fn list_sessions(
        connection: &Connection,
        subject: &SubjectId,
    ) -> Result<Vec<SessionRecord>, LedgerError> {
        let mut statement = connection
            .prepare(
                "SELECT session_id, subject_id, request_id
                 FROM field_sessions
                 WHERE subject_id = ?1
                 ORDER BY created_at, session_id",
            )
            .map_err(|_| LedgerError::Database)?;
        let rows = statement
            .query_map([subject.as_str()], |row| {
                let stored_subject = row.get::<_, String>(1)?;
                let subject_id = SubjectId::parse(stored_subject).map_err(|message| {
                    rusqlite::Error::FromSqlConversionFailure(
                        1,
                        rusqlite::types::Type::Text,
                        message.into(),
                    )
                })?;
                Ok(SessionRecord {
                    session_id: row.get(0)?,
                    subject_id,
                    request_id: row.get(2)?,
                })
            })
            .map_err(|_| LedgerError::Database)?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|_| LedgerError::Database)
    }
}
