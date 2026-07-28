ALTER TABLE memory_l2_scenes ADD COLUMN rebuild_status TEXT NOT NULL DEFAULT 'ready'
    CHECK(rebuild_status IN ('ready', 'rebuilding'));
ALTER TABLE memory_l3_profiles ADD COLUMN rebuild_status TEXT NOT NULL DEFAULT 'ready'
    CHECK(rebuild_status IN ('ready', 'rebuilding'));

ALTER TABLE memory_rebuild_jobs RENAME TO memory_rebuild_jobs_v1;

CREATE TABLE memory_rebuild_jobs (
    rebuild_job_id TEXT NOT NULL PRIMARY KEY,
    subject_id TEXT NOT NULL CHECK(length(subject_id) BETWEEN 1 AND 256),
    status TEXT NOT NULL CHECK(status IN ('running', 'completed', 'pending_remediation')),
    source_generation INTEGER NOT NULL CHECK(source_generation > 0),
    input_watermark TEXT NOT NULL CHECK(length(input_watermark) BETWEEN 1 AND 512),
    model_version TEXT NOT NULL CHECK(length(model_version) BETWEEN 1 AND 256),
    prompt_sha256 TEXT NOT NULL CHECK(length(prompt_sha256) = 64),
    output_sha256 TEXT NOT NULL CHECK(length(output_sha256) = 64),
    request_id TEXT NOT NULL UNIQUE,
    payload_sha256 TEXT NOT NULL CHECK(length(payload_sha256) = 64),
    created_at TEXT NOT NULL,
    completed_at TEXT,
    UNIQUE(rebuild_job_id, subject_id)
);

CREATE TABLE memory_rebuild_targets (
    subject_id TEXT NOT NULL CHECK(length(subject_id) BETWEEN 1 AND 256),
    source_segment_id TEXT NOT NULL,
    target_kind TEXT NOT NULL CHECK(target_kind IN ('l2_scene', 'l3_profile')),
    target_id TEXT NOT NULL,
    status TEXT NOT NULL CHECK(status = 'rebuilding'),
    request_id TEXT NOT NULL,
    created_at TEXT NOT NULL,
    PRIMARY KEY(subject_id, source_segment_id, target_kind, target_id)
);

INSERT INTO memory_rebuild_jobs(
    rebuild_job_id, subject_id, status, source_generation, input_watermark,
    model_version, prompt_sha256, output_sha256, request_id, payload_sha256,
    created_at, completed_at
)
SELECT
    rebuild_job_id,
    subject_id,
    CASE
        WHEN status IN ('running', 'completed', 'pending_remediation') THEN status
        ELSE 'pending_remediation'
    END,
    source_generation,
    'legacy-untracked',
    'legacy-untracked',
    '0000000000000000000000000000000000000000000000000000000000000000',
    payload_sha256,
    request_id,
    payload_sha256,
    created_at,
    CASE WHEN status = 'completed' THEN created_at ELSE NULL END
FROM memory_rebuild_jobs_v1;

DROP TABLE memory_rebuild_jobs_v1;

CREATE INDEX idx_memory_scenes_subject_rebuild ON memory_l2_scenes(subject_id, rebuild_status);
CREATE INDEX idx_memory_profiles_subject_rebuild ON memory_l3_profiles(subject_id, rebuild_status);
CREATE INDEX idx_memory_rebuild_jobs_subject_status ON memory_rebuild_jobs(subject_id, status, created_at);
CREATE INDEX idx_memory_rebuild_targets_subject_source
    ON memory_rebuild_targets(subject_id, source_segment_id, target_kind);

PRAGMA user_version = 4;
