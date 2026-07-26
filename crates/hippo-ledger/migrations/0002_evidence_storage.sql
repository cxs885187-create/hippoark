CREATE TABLE evidence_store_binding (
    binding_id INTEGER NOT NULL PRIMARY KEY CHECK(binding_id = 1),
    store_id TEXT NOT NULL CHECK(
        length(store_id) = 32
        AND store_id NOT GLOB '*[^0-9a-f]*'
    ),
    canonical_root_fingerprint TEXT NOT NULL CHECK(
        length(canonical_root_fingerprint) = 64
        AND canonical_root_fingerprint NOT GLOB '*[^0-9a-f]*'
    ),
    key_fingerprint TEXT NOT NULL CHECK(
        length(key_fingerprint) = 64
        AND key_fingerprint NOT GLOB '*[^0-9a-f]*'
    ),
    created_at TEXT NOT NULL
);

CREATE TRIGGER trg_evidence_store_binding_block_update
BEFORE UPDATE ON evidence_store_binding
BEGIN
    SELECT RAISE(ABORT, 'evidence_store_binding is immutable');
END;

CREATE TRIGGER trg_evidence_store_binding_block_delete
BEFORE DELETE ON evidence_store_binding
BEGIN
    SELECT RAISE(ABORT, 'evidence_store_binding is immutable');
END;
