ALTER TABLE memory_conflicts ADD COLUMN conflict_kind TEXT NOT NULL DEFAULT 'unspecified'
    CHECK(length(conflict_kind) BETWEEN 1 AND 128);
ALTER TABLE memory_conflicts ADD COLUMN resolved_atom_id TEXT;

CREATE TABLE memory_conflict_members (
    conflict_member_id TEXT NOT NULL PRIMARY KEY,
    subject_id TEXT NOT NULL CHECK(length(subject_id) BETWEEN 1 AND 256),
    conflict_group_id TEXT NOT NULL,
    atom_id TEXT NOT NULL,
    payload_sha256 TEXT NOT NULL CHECK(length(payload_sha256) = 64),
    created_at TEXT NOT NULL,
    UNIQUE(subject_id, conflict_group_id, atom_id),
    FOREIGN KEY(atom_id, subject_id) REFERENCES memory_l1_atoms(atom_id, subject_id)
);

ALTER TABLE memory_l2_scenes ADD COLUMN scene_kind TEXT NOT NULL DEFAULT 'life_event'
    CHECK(scene_kind IN ('life_event', 'work_memory', 'relationship_memory', 'conversation_cue'));
ALTER TABLE memory_l2_scenes ADD COLUMN starts_at TEXT;
ALTER TABLE memory_l2_scenes ADD COLUMN ends_at TEXT;
ALTER TABLE memory_l2_scenes ADD COLUMN revision INTEGER NOT NULL DEFAULT 1 CHECK(revision > 0);
ALTER TABLE memory_l2_scenes ADD COLUMN lineage_id TEXT;
ALTER TABLE memory_l2_scenes ADD COLUMN parent_scene_id TEXT;
ALTER TABLE memory_l2_scenes ADD COLUMN revision_reason TEXT NOT NULL DEFAULT 'initial_draft'
    CHECK(revision_reason IN ('initial_draft', 'human_merge', 'human_split', 'human_freeze', 'model_regeneration'));
ALTER TABLE memory_l2_scenes ADD COLUMN frozen INTEGER NOT NULL DEFAULT 0 CHECK(frozen IN (0, 1));

CREATE TABLE memory_l3_profile_fields (
    field_id TEXT NOT NULL PRIMARY KEY,
    profile_id TEXT NOT NULL,
    subject_id TEXT NOT NULL CHECK(length(subject_id) BETWEEN 1 AND 256),
    field_kind TEXT NOT NULL CHECK(field_kind IN (
        'preferred_name',
        'language_or_dialect',
        'communication_pace',
        'interest_entry',
        'sensitive_boundary',
        'narrative_theme',
        'completed_theme',
        'unfinished_theme'
    )),
    field_value TEXT NOT NULL CHECK(length(field_value) > 0),
    confidence REAL NOT NULL CHECK(confidence >= 0.0 AND confidence <= 1.0),
    request_id TEXT NOT NULL UNIQUE,
    payload_sha256 TEXT NOT NULL CHECK(length(payload_sha256) = 64),
    created_at TEXT NOT NULL,
    FOREIGN KEY(profile_id, subject_id) REFERENCES memory_l3_profiles(profile_id, subject_id)
);

CREATE TABLE memory_l3_profile_field_sources (
    field_source_id TEXT NOT NULL PRIMARY KEY,
    field_id TEXT NOT NULL,
    subject_id TEXT NOT NULL CHECK(length(subject_id) BETWEEN 1 AND 256),
    atom_id TEXT NOT NULL,
    payload_sha256 TEXT NOT NULL CHECK(length(payload_sha256) = 64),
    created_at TEXT NOT NULL,
    UNIQUE(field_id, atom_id),
    FOREIGN KEY(field_id) REFERENCES memory_l3_profile_fields(field_id),
    FOREIGN KEY(atom_id, subject_id) REFERENCES memory_l1_atoms(atom_id, subject_id)
);

UPDATE memory_l2_scenes SET lineage_id = scene_id WHERE lineage_id IS NULL;

CREATE INDEX idx_memory_conflict_members_subject_atom ON memory_conflict_members(subject_id, atom_id);
CREATE INDEX idx_memory_l2_scenes_subject_lineage ON memory_l2_scenes(subject_id, lineage_id, revision);
CREATE INDEX idx_memory_l3_profile_fields_profile ON memory_l3_profile_fields(subject_id, profile_id);
CREATE INDEX idx_memory_l3_profile_field_sources_atom ON memory_l3_profile_field_sources(subject_id, atom_id);

CREATE TRIGGER trg_memory_conflict_members_block_update
BEFORE UPDATE ON memory_conflict_members BEGIN SELECT RAISE(ABORT, 'memory_conflict_members is append-only'); END;
CREATE TRIGGER trg_memory_l3_profile_fields_block_update
BEFORE UPDATE ON memory_l3_profile_fields BEGIN SELECT RAISE(ABORT, 'memory_l3_profile_fields is append-only'); END;
CREATE TRIGGER trg_memory_l3_profile_field_sources_block_update
BEFORE UPDATE ON memory_l3_profile_field_sources BEGIN SELECT RAISE(ABORT, 'memory_l3_profile_field_sources is append-only'); END;

PRAGMA user_version = 3;
