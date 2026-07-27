ALTER TABLE memory_l1_atoms ADD COLUMN expires_at TEXT;

ALTER TABLE memory_embeddings ADD COLUMN dimension INTEGER
    CHECK(dimension IS NULL OR dimension BETWEEN 1 AND 4096);
ALTER TABLE memory_embeddings ADD COLUMN generation INTEGER
    CHECK(generation IS NULL OR generation > 0);

CREATE TABLE memory_embedding_metadata (
    singleton_id INTEGER NOT NULL PRIMARY KEY CHECK(singleton_id = 1),
    model_id TEXT NOT NULL CHECK(length(model_id) BETWEEN 1 AND 256),
    dimension INTEGER NOT NULL CHECK(dimension BETWEEN 1 AND 4096),
    generation INTEGER NOT NULL CHECK(generation > 0),
    status TEXT NOT NULL CHECK(status IN ('ready', 'rebuild_required')),
    updated_at TEXT NOT NULL
);

CREATE TABLE memory_embedding_requests (
    request_id TEXT NOT NULL PRIMARY KEY,
    embedding_id TEXT NOT NULL,
    subject_id TEXT NOT NULL CHECK(length(subject_id) BETWEEN 1 AND 256),
    atom_id TEXT NOT NULL,
    model_id TEXT NOT NULL CHECK(length(model_id) BETWEEN 1 AND 256),
    dimension INTEGER NOT NULL CHECK(dimension BETWEEN 1 AND 4096),
    generation INTEGER NOT NULL CHECK(generation > 0),
    payload_sha256 TEXT NOT NULL CHECK(length(payload_sha256) = 64),
    created_at TEXT NOT NULL,
    UNIQUE(embedding_id)
);

CREATE TABLE memory_embedding_transitions (
    request_id TEXT NOT NULL PRIMARY KEY,
    action TEXT NOT NULL CHECK(action IN ('begin', 'complete')),
    model_id TEXT NOT NULL CHECK(length(model_id) BETWEEN 1 AND 256),
    dimension INTEGER NOT NULL CHECK(dimension BETWEEN 1 AND 4096),
    generation INTEGER NOT NULL CHECK(generation > 0),
    payload_sha256 TEXT NOT NULL CHECK(length(payload_sha256) = 64),
    created_at TEXT NOT NULL
);

CREATE VIRTUAL TABLE memory_l1_fts USING fts5(
    atom_id UNINDEXED,
    subject_id UNINDEXED,
    content,
    tokenize = 'unicode61 remove_diacritics 2'
);

INSERT INTO memory_l1_fts(atom_id, subject_id, content)
SELECT atom_id, subject_id, content FROM memory_l1_atoms;

CREATE TRIGGER trg_memory_l1_fts_insert
AFTER INSERT ON memory_l1_atoms
BEGIN
    INSERT INTO memory_l1_fts(atom_id, subject_id, content)
    VALUES (NEW.atom_id, NEW.subject_id, NEW.content);
END;

CREATE TRIGGER trg_memory_l1_fts_delete
AFTER DELETE ON memory_l1_atoms
BEGIN
    DELETE FROM memory_l1_fts
    WHERE atom_id = OLD.atom_id AND subject_id = OLD.subject_id;
END;

CREATE INDEX idx_memory_l1_retrieval_eligibility ON memory_l1_atoms(
    subject_id, review_status, authorization_scope, sensitivity, expires_at, created_at
);
CREATE UNIQUE INDEX idx_memory_embeddings_generation_atom ON memory_embeddings(
    subject_id, atom_id, model_id, generation
);
CREATE INDEX idx_memory_embedding_requests_subject_atom ON memory_embedding_requests(
    subject_id, atom_id
);

PRAGMA user_version = 2;
