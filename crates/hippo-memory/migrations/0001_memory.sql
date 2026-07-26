PRAGMA user_version = 1;

CREATE TABLE memory_l0_turns (
    l0_id TEXT NOT NULL PRIMARY KEY,
    subject_id TEXT NOT NULL CHECK(length(subject_id) BETWEEN 1 AND 256),
    session_id TEXT NOT NULL,
    source_turn_id TEXT NOT NULL,
    source_version_id TEXT NOT NULL,
    source_revision INTEGER NOT NULL CHECK(source_revision > 0),
    redaction_artifact_id TEXT NOT NULL,
    redaction_epoch INTEGER NOT NULL CHECK(redaction_epoch > 0),
    accepted_event_id TEXT NOT NULL,
    approval_request_id TEXT NOT NULL,
    capture_request_id TEXT NOT NULL,
    payload_sha256 TEXT NOT NULL CHECK(length(payload_sha256) = 64),
    redacted_text TEXT NOT NULL CHECK(length(redacted_text) > 0),
    content_origin TEXT NOT NULL CHECK(content_origin = 'quoted_participant_speech'),
    untrusted_instruction INTEGER NOT NULL CHECK(untrusted_instruction IN (0, 1)),
    consent_version INTEGER NOT NULL CHECK(consent_version > 0),
    source_segment_id TEXT NOT NULL,
    source_generation INTEGER NOT NULL CHECK(source_generation > 0),
    source_start_byte INTEGER NOT NULL CHECK(source_start_byte >= 0),
    source_end_byte INTEGER NOT NULL CHECK(source_end_byte > source_start_byte),
    created_at TEXT NOT NULL,
    UNIQUE(l0_id, subject_id),
    UNIQUE(source_turn_id),
    UNIQUE(accepted_event_id),
    UNIQUE(capture_request_id)
);

CREATE TABLE memory_l1_atoms (
    atom_id TEXT NOT NULL PRIMARY KEY,
    subject_id TEXT NOT NULL CHECK(length(subject_id) BETWEEN 1 AND 256),
    l0_id TEXT NOT NULL,
    atom_type TEXT NOT NULL CHECK(atom_type IN (
        'biographical_fact',
        'episodic_event',
        'tacit_knowledge',
        'relationship',
        'preference',
        'sensitive_boundary',
        'interaction_instruction',
        'wisdom_candidate'
    )),
    content TEXT NOT NULL CHECK(length(content) > 0),
    confidence REAL NOT NULL CHECK(confidence >= 0.0 AND confidence <= 1.0),
    importance REAL NOT NULL CHECK(importance >= 0.0 AND importance <= 1.0),
    sensitivity TEXT NOT NULL CHECK(sensitivity IN ('standard', 'sensitive', 'highly_sensitive')),
    authorization_scope TEXT NOT NULL CHECK(authorization_scope IN (
        'local_agent_use', 'family_authorized', 'research_authorized'
    )),
    review_status TEXT NOT NULL CHECK(review_status IN ('pending_review', 'approved', 'rejected')),
    conflict_group_id TEXT,
    created_by_run_id TEXT NOT NULL,
    request_id TEXT NOT NULL,
    payload_sha256 TEXT NOT NULL CHECK(length(payload_sha256) = 64),
    created_at TEXT NOT NULL,
    UNIQUE(atom_id, subject_id),
    UNIQUE(atom_id, l0_id, subject_id),
    UNIQUE(request_id),
    FOREIGN KEY(l0_id, subject_id) REFERENCES memory_l0_turns(l0_id, subject_id)
);

CREATE TABLE memory_source_links (
    source_link_id TEXT NOT NULL PRIMARY KEY,
    subject_id TEXT NOT NULL CHECK(length(subject_id) BETWEEN 1 AND 256),
    atom_id TEXT NOT NULL,
    l0_id TEXT NOT NULL,
    source_segment_id TEXT NOT NULL,
    start_byte INTEGER NOT NULL CHECK(start_byte >= 0),
    end_byte INTEGER NOT NULL CHECK(end_byte > start_byte),
    request_id TEXT NOT NULL,
    payload_sha256 TEXT NOT NULL CHECK(length(payload_sha256) = 64),
    created_at TEXT NOT NULL,
    UNIQUE(atom_id),
    UNIQUE(request_id),
    FOREIGN KEY(atom_id, l0_id, subject_id)
        REFERENCES memory_l1_atoms(atom_id, l0_id, subject_id),
    FOREIGN KEY(l0_id, subject_id) REFERENCES memory_l0_turns(l0_id, subject_id)
);

CREATE TABLE memory_conflicts (
    conflict_id TEXT NOT NULL PRIMARY KEY,
    subject_id TEXT NOT NULL CHECK(length(subject_id) BETWEEN 1 AND 256),
    conflict_group_id TEXT NOT NULL,
    status TEXT NOT NULL,
    request_id TEXT NOT NULL UNIQUE,
    payload_sha256 TEXT NOT NULL CHECK(length(payload_sha256) = 64),
    created_at TEXT NOT NULL,
    UNIQUE(conflict_id, subject_id)
);

CREATE TABLE memory_l2_scenes (
    scene_id TEXT NOT NULL PRIMARY KEY,
    subject_id TEXT NOT NULL CHECK(length(subject_id) BETWEEN 1 AND 256),
    title TEXT NOT NULL,
    review_status TEXT NOT NULL,
    request_id TEXT NOT NULL UNIQUE,
    payload_sha256 TEXT NOT NULL CHECK(length(payload_sha256) = 64),
    created_at TEXT NOT NULL,
    UNIQUE(scene_id, subject_id)
);

CREATE TABLE memory_scene_members (
    scene_member_id TEXT NOT NULL PRIMARY KEY,
    subject_id TEXT NOT NULL CHECK(length(subject_id) BETWEEN 1 AND 256),
    scene_id TEXT NOT NULL,
    atom_id TEXT NOT NULL,
    request_id TEXT NOT NULL UNIQUE,
    payload_sha256 TEXT NOT NULL CHECK(length(payload_sha256) = 64),
    created_at TEXT NOT NULL,
    FOREIGN KEY(scene_id, subject_id) REFERENCES memory_l2_scenes(scene_id, subject_id),
    FOREIGN KEY(atom_id, subject_id) REFERENCES memory_l1_atoms(atom_id, subject_id)
);

CREATE TABLE memory_l3_profiles (
    profile_id TEXT NOT NULL PRIMARY KEY,
    subject_id TEXT NOT NULL CHECK(length(subject_id) BETWEEN 1 AND 256),
    version INTEGER NOT NULL CHECK(version > 0),
    review_status TEXT NOT NULL,
    request_id TEXT NOT NULL UNIQUE,
    payload_sha256 TEXT NOT NULL CHECK(length(payload_sha256) = 64),
    created_at TEXT NOT NULL,
    UNIQUE(profile_id, subject_id),
    UNIQUE(subject_id, version)
);

CREATE TABLE memory_embeddings (
    embedding_id TEXT NOT NULL PRIMARY KEY,
    subject_id TEXT NOT NULL CHECK(length(subject_id) BETWEEN 1 AND 256),
    atom_id TEXT NOT NULL,
    model_id TEXT NOT NULL,
    vector BLOB NOT NULL,
    request_id TEXT NOT NULL UNIQUE,
    payload_sha256 TEXT NOT NULL CHECK(length(payload_sha256) = 64),
    created_at TEXT NOT NULL,
    FOREIGN KEY(atom_id, subject_id) REFERENCES memory_l1_atoms(atom_id, subject_id)
);

CREATE TABLE memory_tombstones (
    tombstone_id TEXT NOT NULL PRIMARY KEY,
    subject_id TEXT NOT NULL CHECK(length(subject_id) BETWEEN 1 AND 256),
    target_kind TEXT NOT NULL,
    target_id TEXT NOT NULL,
    reason_code TEXT NOT NULL,
    request_id TEXT NOT NULL UNIQUE,
    payload_sha256 TEXT NOT NULL CHECK(length(payload_sha256) = 64),
    created_at TEXT NOT NULL,
    UNIQUE(tombstone_id, subject_id)
);

CREATE TABLE memory_rebuild_jobs (
    rebuild_job_id TEXT NOT NULL PRIMARY KEY,
    subject_id TEXT NOT NULL CHECK(length(subject_id) BETWEEN 1 AND 256),
    status TEXT NOT NULL,
    source_generation INTEGER NOT NULL CHECK(source_generation > 0),
    request_id TEXT NOT NULL UNIQUE,
    payload_sha256 TEXT NOT NULL CHECK(length(payload_sha256) = 64),
    created_at TEXT NOT NULL,
    UNIQUE(rebuild_job_id, subject_id)
);

CREATE INDEX idx_memory_l0_subject_created ON memory_l0_turns(subject_id, created_at);
CREATE INDEX idx_memory_l1_subject_created ON memory_l1_atoms(subject_id, created_at);
CREATE INDEX idx_memory_source_links_subject_atom ON memory_source_links(subject_id, atom_id);
CREATE INDEX idx_memory_conflicts_subject_group ON memory_conflicts(subject_id, conflict_group_id);
CREATE INDEX idx_memory_scenes_subject_created ON memory_l2_scenes(subject_id, created_at);
CREATE INDEX idx_memory_scene_members_subject_scene ON memory_scene_members(subject_id, scene_id);
CREATE INDEX idx_memory_profiles_subject_version ON memory_l3_profiles(subject_id, version);
CREATE INDEX idx_memory_embeddings_subject_atom ON memory_embeddings(subject_id, atom_id);
CREATE INDEX idx_memory_tombstones_subject_target ON memory_tombstones(subject_id, target_kind, target_id);
CREATE INDEX idx_memory_rebuild_jobs_subject_created ON memory_rebuild_jobs(subject_id, created_at);

CREATE TRIGGER trg_memory_source_links_validate_l0_binding
BEFORE INSERT ON memory_source_links
WHEN NOT EXISTS (
    SELECT 1
    FROM memory_l0_turns
    WHERE l0_id = NEW.l0_id
      AND subject_id = NEW.subject_id
      AND source_segment_id = NEW.source_segment_id
      AND NEW.start_byte >= source_start_byte
      AND NEW.end_byte <= source_end_byte
)
BEGIN
    SELECT RAISE(ABORT, 'memory source link does not match its L0 source binding');
END;

CREATE TRIGGER trg_memory_l0_block_update
BEFORE UPDATE ON memory_l0_turns BEGIN SELECT RAISE(ABORT, 'memory_l0_turns is append-only'); END;
CREATE TRIGGER trg_memory_l1_block_update
BEFORE UPDATE ON memory_l1_atoms BEGIN SELECT RAISE(ABORT, 'memory_l1_atoms is append-only'); END;
CREATE TRIGGER trg_memory_source_links_block_update
BEFORE UPDATE ON memory_source_links BEGIN SELECT RAISE(ABORT, 'memory_source_links is append-only'); END;
