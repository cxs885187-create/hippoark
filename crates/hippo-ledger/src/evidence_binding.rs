use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};

use crate::LedgerError;
use crate::evidence_store::EvidenceStoreBinding;

pub(crate) enum EvidenceBindingError {
    Ledger(LedgerError),
    Mismatch,
}

pub(crate) fn bind_or_verify(
    connection: &mut Connection,
    binding: &EvidenceStoreBinding,
) -> Result<(), EvidenceBindingError> {
    let transaction = connection
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| EvidenceBindingError::Ledger(LedgerError::Database))?;
    let existing = transaction
        .query_row(
            "SELECT store_id, canonical_root_fingerprint, key_fingerprint
             FROM evidence_store_binding
             WHERE binding_id = 1",
            [],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                ))
            },
        )
        .optional()
        .map_err(|_| EvidenceBindingError::Ledger(LedgerError::Database))?;

    if let Some((store_id, canonical_root_fingerprint, key_fingerprint)) = existing {
        if store_id != binding.store_id()
            || canonical_root_fingerprint != binding.canonical_root_fingerprint()
            || key_fingerprint != binding.key_fingerprint()
        {
            return Err(EvidenceBindingError::Mismatch);
        }
    } else {
        transaction
            .execute(
                "INSERT INTO evidence_store_binding(
                     binding_id, store_id, canonical_root_fingerprint, key_fingerprint, created_at
                 ) VALUES (1, ?1, ?2, ?3, ?4)",
                params![
                    binding.store_id(),
                    binding.canonical_root_fingerprint(),
                    binding.key_fingerprint(),
                    chrono::Utc::now().to_rfc3339(),
                ],
            )
            .map_err(|_| EvidenceBindingError::Ledger(LedgerError::Database))?;
    }

    transaction
        .commit()
        .map_err(|_| EvidenceBindingError::Ledger(LedgerError::Database))
}
