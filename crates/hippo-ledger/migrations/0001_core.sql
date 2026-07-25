CREATE TABLE subjects (
    subject_id TEXT NOT NULL PRIMARY KEY,
    status TEXT NOT NULL CHECK(length(trim(status, char(9) || char(10) || char(11) || char(12) || char(13) || char(32))) > 0),
    created_at TEXT NOT NULL
);

CREATE TABLE subject_aliases (
    alias_id TEXT NOT NULL PRIMARY KEY,
    subject_id TEXT NOT NULL,
    alias TEXT NOT NULL,
    request_id TEXT NOT NULL CHECK(length(trim(request_id, char(9) || char(10) || char(11) || char(12) || char(13) || char(32))) > 0),
    payload_json TEXT NOT NULL CHECK(json_valid(payload_json)),
    created_at TEXT NOT NULL,
    FOREIGN KEY(subject_id) REFERENCES subjects(subject_id)
);

CREATE TABLE research_protocols (
    protocol_version_id TEXT NOT NULL PRIMARY KEY,
    protocol_id TEXT NOT NULL,
    version INTEGER NOT NULL CHECK(typeof(version) = 'integer' AND version > 0),
    status TEXT NOT NULL CHECK(length(trim(status, char(9) || char(10) || char(11) || char(12) || char(13) || char(32))) > 0),
    request_id TEXT NOT NULL CHECK(length(trim(request_id, char(9) || char(10) || char(11) || char(12) || char(13) || char(32))) > 0),
    payload_json TEXT NOT NULL CHECK(json_valid(payload_json)),
    created_at TEXT NOT NULL,
    UNIQUE(protocol_id, version)
);

CREATE TABLE session_conditions (
    condition_id TEXT NOT NULL PRIMARY KEY,
    subject_id TEXT NOT NULL,
    status TEXT NOT NULL CHECK(length(trim(status, char(9) || char(10) || char(11) || char(12) || char(13) || char(32))) > 0),
    request_id TEXT NOT NULL CHECK(length(trim(request_id, char(9) || char(10) || char(11) || char(12) || char(13) || char(32))) > 0),
    payload_json TEXT NOT NULL CHECK(json_valid(payload_json)),
    created_at TEXT NOT NULL,
    FOREIGN KEY(subject_id) REFERENCES subjects(subject_id)
);

CREATE TABLE consent_versions (
    consent_version_id INTEGER PRIMARY KEY AUTOINCREMENT,
    subject_id TEXT NOT NULL,
    version INTEGER NOT NULL CHECK(typeof(version) = 'integer' AND version > 0),
    status TEXT NOT NULL CHECK(length(trim(status, char(9) || char(10) || char(11) || char(12) || char(13) || char(32))) > 0),
    scopes_json TEXT NOT NULL CHECK(json_valid(scopes_json) AND json_type(scopes_json) = 'array'),
    request_id TEXT NOT NULL CHECK(length(trim(request_id, char(9) || char(10) || char(11) || char(12) || char(13) || char(32))) > 0),
    created_at TEXT NOT NULL,
    UNIQUE(subject_id, version),
    UNIQUE(consent_version_id, subject_id),
    FOREIGN KEY(subject_id) REFERENCES subjects(subject_id)
);

CREATE TABLE consent_scope_events (
    scope_event_id TEXT NOT NULL PRIMARY KEY,
    consent_version_id INTEGER NOT NULL,
    subject_id TEXT NOT NULL,
    scope TEXT NOT NULL CHECK(scope IN (
        'audio_recording',
        'transcription',
        'local_agent_use',
        'external_model',
        'research_use',
        'family_authorization'
    )),
    action TEXT NOT NULL CHECK(action IN ('granted', 'revoked')),
    request_id TEXT NOT NULL CHECK(length(trim(request_id, char(9) || char(10) || char(11) || char(12) || char(13) || char(32))) > 0),
    payload_json TEXT NOT NULL CHECK(json_valid(payload_json)),
    created_at TEXT NOT NULL,
    UNIQUE(consent_version_id, scope),
    FOREIGN KEY(consent_version_id, subject_id)
        REFERENCES consent_versions(consent_version_id, subject_id),
    FOREIGN KEY(subject_id) REFERENCES subjects(subject_id)
);

CREATE TABLE field_sessions (
    session_id TEXT NOT NULL PRIMARY KEY,
    subject_id TEXT NOT NULL,
    status TEXT NOT NULL CHECK(length(trim(status, char(9) || char(10) || char(11) || char(12) || char(13) || char(32))) > 0),
    request_id TEXT NOT NULL CHECK(length(trim(request_id, char(9) || char(10) || char(11) || char(12) || char(13) || char(32))) > 0),
    payload_json TEXT NOT NULL CHECK(json_valid(payload_json)),
    created_at TEXT NOT NULL,
    UNIQUE(session_id, subject_id),
    FOREIGN KEY(subject_id) REFERENCES subjects(subject_id)
);

CREATE TABLE recording_sessions (
    recording_session_id TEXT NOT NULL PRIMARY KEY,
    subject_id TEXT NOT NULL,
    field_session_id TEXT,
    status TEXT NOT NULL CHECK(length(trim(status, char(9) || char(10) || char(11) || char(12) || char(13) || char(32))) > 0),
    request_id TEXT NOT NULL CHECK(length(trim(request_id, char(9) || char(10) || char(11) || char(12) || char(13) || char(32))) > 0),
    payload_json TEXT NOT NULL CHECK(json_valid(payload_json)),
    created_at TEXT NOT NULL,
    UNIQUE(recording_session_id, subject_id),
    FOREIGN KEY(subject_id) REFERENCES subjects(subject_id),
    FOREIGN KEY(field_session_id, subject_id)
        REFERENCES field_sessions(session_id, subject_id)
);

CREATE TABLE recording_chunks (
    chunk_id TEXT NOT NULL PRIMARY KEY,
    subject_id TEXT NOT NULL,
    recording_session_id TEXT NOT NULL,
    sequence_number INTEGER NOT NULL CHECK(typeof(sequence_number) = 'integer' AND sequence_number >= 0),
    status TEXT NOT NULL CHECK(length(trim(status, char(9) || char(10) || char(11) || char(12) || char(13) || char(32))) > 0),
    request_id TEXT NOT NULL CHECK(length(trim(request_id, char(9) || char(10) || char(11) || char(12) || char(13) || char(32))) > 0),
    payload_json TEXT NOT NULL CHECK(json_valid(payload_json)),
    created_at TEXT NOT NULL,
    UNIQUE(recording_session_id, sequence_number),
    FOREIGN KEY(subject_id) REFERENCES subjects(subject_id),
    FOREIGN KEY(recording_session_id, subject_id)
        REFERENCES recording_sessions(recording_session_id, subject_id)
);

CREATE TABLE media_objects (
    media_object_id TEXT NOT NULL PRIMARY KEY,
    subject_id TEXT NOT NULL,
    status TEXT NOT NULL CHECK(length(trim(status, char(9) || char(10) || char(11) || char(12) || char(13) || char(32))) > 0),
    request_id TEXT NOT NULL CHECK(length(trim(request_id, char(9) || char(10) || char(11) || char(12) || char(13) || char(32))) > 0),
    payload_json TEXT NOT NULL CHECK(json_valid(payload_json)),
    created_at TEXT NOT NULL,
    FOREIGN KEY(subject_id) REFERENCES subjects(subject_id)
);

CREATE TABLE transcript_segments (
    segment_id TEXT NOT NULL PRIMARY KEY,
    subject_id TEXT NOT NULL,
    recording_session_id TEXT,
    sequence_number INTEGER NOT NULL CHECK(typeof(sequence_number) = 'integer' AND sequence_number >= 0),
    status TEXT NOT NULL CHECK(length(trim(status, char(9) || char(10) || char(11) || char(12) || char(13) || char(32))) > 0),
    request_id TEXT NOT NULL CHECK(length(trim(request_id, char(9) || char(10) || char(11) || char(12) || char(13) || char(32))) > 0),
    payload_json TEXT NOT NULL CHECK(json_valid(payload_json)),
    created_at TEXT NOT NULL,
    UNIQUE(segment_id, subject_id),
    FOREIGN KEY(subject_id) REFERENCES subjects(subject_id),
    FOREIGN KEY(recording_session_id, subject_id)
        REFERENCES recording_sessions(recording_session_id, subject_id)
);

CREATE TABLE transcript_revisions (
    revision_id TEXT NOT NULL PRIMARY KEY,
    subject_id TEXT NOT NULL,
    source_segment_id TEXT NOT NULL,
    version INTEGER NOT NULL CHECK(typeof(version) = 'integer' AND version > 0),
    status TEXT NOT NULL CHECK(length(trim(status, char(9) || char(10) || char(11) || char(12) || char(13) || char(32))) > 0),
    request_id TEXT NOT NULL CHECK(length(trim(request_id, char(9) || char(10) || char(11) || char(12) || char(13) || char(32))) > 0),
    payload_json TEXT NOT NULL CHECK(json_valid(payload_json)),
    created_at TEXT NOT NULL,
    UNIQUE(source_segment_id, version),
    FOREIGN KEY(subject_id) REFERENCES subjects(subject_id),
    FOREIGN KEY(source_segment_id, subject_id)
        REFERENCES transcript_segments(segment_id, subject_id)
);

CREATE TABLE redaction_findings (
    finding_id TEXT NOT NULL PRIMARY KEY,
    subject_id TEXT NOT NULL,
    source_segment_id TEXT NOT NULL,
    status TEXT NOT NULL CHECK(length(trim(status, char(9) || char(10) || char(11) || char(12) || char(13) || char(32))) > 0),
    request_id TEXT NOT NULL CHECK(length(trim(request_id, char(9) || char(10) || char(11) || char(12) || char(13) || char(32))) > 0),
    payload_json TEXT NOT NULL CHECK(json_valid(payload_json)),
    created_at TEXT NOT NULL,
    UNIQUE(finding_id, subject_id),
    FOREIGN KEY(subject_id) REFERENCES subjects(subject_id),
    FOREIGN KEY(source_segment_id, subject_id)
        REFERENCES transcript_segments(segment_id, subject_id)
);

CREATE TABLE redaction_revisions (
    redaction_revision_id TEXT NOT NULL PRIMARY KEY,
    subject_id TEXT NOT NULL,
    finding_id TEXT NOT NULL,
    version INTEGER NOT NULL CHECK(typeof(version) = 'integer' AND version > 0),
    status TEXT NOT NULL CHECK(length(trim(status, char(9) || char(10) || char(11) || char(12) || char(13) || char(32))) > 0),
    request_id TEXT NOT NULL CHECK(length(trim(request_id, char(9) || char(10) || char(11) || char(12) || char(13) || char(32))) > 0),
    payload_json TEXT NOT NULL CHECK(json_valid(payload_json)),
    created_at TEXT NOT NULL,
    UNIQUE(finding_id, version),
    FOREIGN KEY(subject_id) REFERENCES subjects(subject_id),
    FOREIGN KEY(finding_id, subject_id)
        REFERENCES redaction_findings(finding_id, subject_id)
);

CREATE TABLE dialogue_turns (
    turn_id TEXT NOT NULL PRIMARY KEY,
    subject_id TEXT NOT NULL,
    source_segment_id TEXT,
    sequence_number INTEGER NOT NULL CHECK(typeof(sequence_number) = 'integer' AND sequence_number >= 0),
    status TEXT NOT NULL CHECK(length(trim(status, char(9) || char(10) || char(11) || char(12) || char(13) || char(32))) > 0),
    request_id TEXT NOT NULL CHECK(length(trim(request_id, char(9) || char(10) || char(11) || char(12) || char(13) || char(32))) > 0),
    payload_json TEXT NOT NULL CHECK(json_valid(payload_json)),
    created_at TEXT NOT NULL,
    FOREIGN KEY(subject_id) REFERENCES subjects(subject_id),
    FOREIGN KEY(source_segment_id, subject_id)
        REFERENCES transcript_segments(segment_id, subject_id)
);

CREATE TABLE feedback_events (
    feedback_id TEXT NOT NULL PRIMARY KEY,
    subject_id TEXT NOT NULL,
    status TEXT NOT NULL CHECK(length(trim(status, char(9) || char(10) || char(11) || char(12) || char(13) || char(32))) > 0),
    request_id TEXT NOT NULL CHECK(length(trim(request_id, char(9) || char(10) || char(11) || char(12) || char(13) || char(32))) > 0),
    payload_json TEXT NOT NULL CHECK(json_valid(payload_json)),
    created_at TEXT NOT NULL,
    FOREIGN KEY(subject_id) REFERENCES subjects(subject_id)
);

CREATE TABLE agent_runs (
    agent_run_id TEXT NOT NULL PRIMARY KEY,
    subject_id TEXT NOT NULL,
    status TEXT NOT NULL CHECK(length(trim(status, char(9) || char(10) || char(11) || char(12) || char(13) || char(32))) > 0),
    request_id TEXT NOT NULL CHECK(length(trim(request_id, char(9) || char(10) || char(11) || char(12) || char(13) || char(32))) > 0),
    payload_json TEXT NOT NULL CHECK(json_valid(payload_json)),
    created_at TEXT NOT NULL,
    UNIQUE(agent_run_id, subject_id),
    FOREIGN KEY(subject_id) REFERENCES subjects(subject_id)
);

CREATE TABLE agent_plans (
    plan_id TEXT NOT NULL PRIMARY KEY,
    plan_lineage_id TEXT NOT NULL,
    subject_id TEXT NOT NULL,
    agent_run_id TEXT,
    version INTEGER NOT NULL CHECK(typeof(version) = 'integer' AND version > 0),
    status TEXT NOT NULL CHECK(length(trim(status, char(9) || char(10) || char(11) || char(12) || char(13) || char(32))) > 0),
    request_id TEXT NOT NULL CHECK(length(trim(request_id, char(9) || char(10) || char(11) || char(12) || char(13) || char(32))) > 0),
    payload_json TEXT NOT NULL CHECK(json_valid(payload_json)),
    created_at TEXT NOT NULL,
    UNIQUE(plan_lineage_id, version),
    FOREIGN KEY(subject_id) REFERENCES subjects(subject_id),
    FOREIGN KEY(agent_run_id, subject_id)
        REFERENCES agent_runs(agent_run_id, subject_id)
);

CREATE TABLE tool_calls (
    tool_call_id TEXT NOT NULL PRIMARY KEY,
    subject_id TEXT NOT NULL,
    agent_run_id TEXT,
    status TEXT NOT NULL CHECK(length(trim(status, char(9) || char(10) || char(11) || char(12) || char(13) || char(32))) > 0),
    request_id TEXT NOT NULL CHECK(length(trim(request_id, char(9) || char(10) || char(11) || char(12) || char(13) || char(32))) > 0),
    payload_json TEXT NOT NULL CHECK(json_valid(payload_json)),
    created_at TEXT NOT NULL,
    FOREIGN KEY(subject_id) REFERENCES subjects(subject_id),
    FOREIGN KEY(agent_run_id, subject_id)
        REFERENCES agent_runs(agent_run_id, subject_id)
);

CREATE TABLE safety_decisions (
    safety_decision_id TEXT NOT NULL PRIMARY KEY,
    subject_id TEXT NOT NULL,
    status TEXT NOT NULL CHECK(length(trim(status, char(9) || char(10) || char(11) || char(12) || char(13) || char(32))) > 0),
    request_id TEXT NOT NULL CHECK(length(trim(request_id, char(9) || char(10) || char(11) || char(12) || char(13) || char(32))) > 0),
    payload_json TEXT NOT NULL CHECK(json_valid(payload_json)),
    created_at TEXT NOT NULL,
    FOREIGN KEY(subject_id) REFERENCES subjects(subject_id)
);

CREATE TABLE human_takeovers (
    takeover_id TEXT NOT NULL PRIMARY KEY,
    subject_id TEXT NOT NULL,
    status TEXT NOT NULL CHECK(length(trim(status, char(9) || char(10) || char(11) || char(12) || char(13) || char(32))) > 0),
    request_id TEXT NOT NULL CHECK(length(trim(request_id, char(9) || char(10) || char(11) || char(12) || char(13) || char(32))) > 0),
    payload_json TEXT NOT NULL CHECK(json_valid(payload_json)),
    created_at TEXT NOT NULL,
    FOREIGN KEY(subject_id) REFERENCES subjects(subject_id)
);

CREATE TABLE asset_claims (
    claim_id TEXT NOT NULL PRIMARY KEY,
    subject_id TEXT NOT NULL,
    source_segment_id TEXT,
    status TEXT NOT NULL CHECK(length(trim(status, char(9) || char(10) || char(11) || char(12) || char(13) || char(32))) > 0),
    request_id TEXT NOT NULL CHECK(length(trim(request_id, char(9) || char(10) || char(11) || char(12) || char(13) || char(32))) > 0),
    payload_json TEXT NOT NULL CHECK(json_valid(payload_json)),
    created_at TEXT NOT NULL,
    UNIQUE(claim_id, subject_id),
    FOREIGN KEY(subject_id) REFERENCES subjects(subject_id),
    FOREIGN KEY(source_segment_id, subject_id)
        REFERENCES transcript_segments(segment_id, subject_id)
);

CREATE TABLE asset_source_links (
    source_link_id TEXT NOT NULL PRIMARY KEY,
    subject_id TEXT NOT NULL,
    claim_id TEXT NOT NULL,
    source_segment_id TEXT,
    status TEXT NOT NULL CHECK(length(trim(status, char(9) || char(10) || char(11) || char(12) || char(13) || char(32))) > 0),
    request_id TEXT NOT NULL CHECK(length(trim(request_id, char(9) || char(10) || char(11) || char(12) || char(13) || char(32))) > 0),
    payload_json TEXT NOT NULL CHECK(json_valid(payload_json)),
    created_at TEXT NOT NULL,
    FOREIGN KEY(subject_id) REFERENCES subjects(subject_id),
    FOREIGN KEY(claim_id, subject_id)
        REFERENCES asset_claims(claim_id, subject_id),
    FOREIGN KEY(source_segment_id, subject_id)
        REFERENCES transcript_segments(segment_id, subject_id)
);

CREATE TABLE asset_reviews (
    review_id TEXT NOT NULL PRIMARY KEY,
    subject_id TEXT NOT NULL,
    claim_id TEXT NOT NULL,
    version INTEGER NOT NULL CHECK(typeof(version) = 'integer' AND version > 0),
    status TEXT NOT NULL CHECK(length(trim(status, char(9) || char(10) || char(11) || char(12) || char(13) || char(32))) > 0),
    request_id TEXT NOT NULL CHECK(length(trim(request_id, char(9) || char(10) || char(11) || char(12) || char(13) || char(32))) > 0),
    payload_json TEXT NOT NULL CHECK(json_valid(payload_json)),
    created_at TEXT NOT NULL,
    UNIQUE(claim_id, version),
    FOREIGN KEY(subject_id) REFERENCES subjects(subject_id),
    FOREIGN KEY(claim_id, subject_id)
        REFERENCES asset_claims(claim_id, subject_id)
);

CREATE TABLE language_feature_observations (
    observation_id TEXT NOT NULL PRIMARY KEY,
    subject_id TEXT NOT NULL,
    source_segment_id TEXT NOT NULL,
    status TEXT NOT NULL CHECK(length(trim(status, char(9) || char(10) || char(11) || char(12) || char(13) || char(32))) > 0),
    request_id TEXT NOT NULL CHECK(length(trim(request_id, char(9) || char(10) || char(11) || char(12) || char(13) || char(32))) > 0),
    payload_json TEXT NOT NULL CHECK(json_valid(payload_json)),
    created_at TEXT NOT NULL,
    FOREIGN KEY(subject_id) REFERENCES subjects(subject_id),
    FOREIGN KEY(source_segment_id, subject_id)
        REFERENCES transcript_segments(segment_id, subject_id)
);

CREATE TABLE personal_baselines (
    baseline_id TEXT NOT NULL PRIMARY KEY,
    subject_id TEXT NOT NULL,
    version INTEGER NOT NULL CHECK(typeof(version) = 'integer' AND version > 0),
    status TEXT NOT NULL CHECK(length(trim(status, char(9) || char(10) || char(11) || char(12) || char(13) || char(32))) > 0),
    request_id TEXT NOT NULL CHECK(length(trim(request_id, char(9) || char(10) || char(11) || char(12) || char(13) || char(32))) > 0),
    payload_json TEXT NOT NULL CHECK(json_valid(payload_json)),
    created_at TEXT NOT NULL,
    UNIQUE(subject_id, version),
    FOREIGN KEY(subject_id) REFERENCES subjects(subject_id)
);

CREATE TABLE export_jobs (
    export_job_id TEXT NOT NULL PRIMARY KEY,
    subject_id TEXT NOT NULL,
    status TEXT NOT NULL CHECK(length(trim(status, char(9) || char(10) || char(11) || char(12) || char(13) || char(32))) > 0),
    request_id TEXT NOT NULL CHECK(length(trim(request_id, char(9) || char(10) || char(11) || char(12) || char(13) || char(32))) > 0),
    payload_json TEXT NOT NULL CHECK(json_valid(payload_json)),
    created_at TEXT NOT NULL,
    FOREIGN KEY(subject_id) REFERENCES subjects(subject_id)
);

CREATE TABLE withdrawal_jobs (
    withdrawal_job_id TEXT NOT NULL PRIMARY KEY,
    subject_id TEXT NOT NULL,
    status TEXT NOT NULL CHECK(length(trim(status, char(9) || char(10) || char(11) || char(12) || char(13) || char(32))) > 0),
    request_id TEXT NOT NULL CHECK(length(trim(request_id, char(9) || char(10) || char(11) || char(12) || char(13) || char(32))) > 0),
    payload_json TEXT NOT NULL CHECK(json_valid(payload_json)),
    created_at TEXT NOT NULL,
    FOREIGN KEY(subject_id) REFERENCES subjects(subject_id)
);

CREATE TABLE audit_events (
    audit_id TEXT NOT NULL PRIMARY KEY,
    subject_id TEXT NOT NULL,
    event_type TEXT NOT NULL CHECK(length(trim(event_type, char(9) || char(10) || char(11) || char(12) || char(13) || char(32))) > 0),
    request_id TEXT NOT NULL CHECK(length(trim(request_id, char(9) || char(10) || char(11) || char(12) || char(13) || char(32))) > 0),
    payload_json TEXT NOT NULL CHECK(json_valid(payload_json)),
    created_at TEXT NOT NULL,
    FOREIGN KEY(subject_id) REFERENCES subjects(subject_id)
);

CREATE TRIGGER IF NOT EXISTS trg_research_protocols_block_update
BEFORE UPDATE ON research_protocols
BEGIN
    SELECT RAISE(ABORT, 'research_protocols is append-only');
END;

CREATE TRIGGER IF NOT EXISTS trg_research_protocols_block_delete
BEFORE DELETE ON research_protocols
BEGIN
    SELECT RAISE(ABORT, 'research_protocols is append-only');
END;

CREATE TRIGGER IF NOT EXISTS trg_consent_versions_block_update
BEFORE UPDATE ON consent_versions
BEGIN
    SELECT RAISE(ABORT, 'consent_versions is append-only');
END;

CREATE TRIGGER IF NOT EXISTS trg_consent_versions_block_delete
BEFORE DELETE ON consent_versions
BEGIN
    SELECT RAISE(ABORT, 'consent_versions is append-only');
END;

CREATE TRIGGER IF NOT EXISTS trg_consent_versions_validate_scopes
BEFORE INSERT ON consent_versions
WHEN CASE
    WHEN json_valid(NEW.scopes_json) AND json_type(NEW.scopes_json) = 'array' THEN
        json_array_length(NEW.scopes_json) = 0
        OR EXISTS (
            SELECT 1
            FROM json_each(NEW.scopes_json)
            WHERE type <> 'text'
               OR value NOT IN (
                    'audio_recording',
                    'transcription',
                    'local_agent_use',
                    'external_model',
                    'research_use',
                    'family_authorization'
               )
        )
    ELSE 0
END
BEGIN
    SELECT RAISE(ABORT, 'consent_versions.scopes_json contains invalid consent scopes');
END;

CREATE TRIGGER IF NOT EXISTS trg_consent_scope_events_block_update
BEFORE UPDATE ON consent_scope_events
BEGIN
    SELECT RAISE(ABORT, 'consent_scope_events is append-only');
END;

CREATE TRIGGER IF NOT EXISTS trg_consent_scope_events_block_delete
BEFORE DELETE ON consent_scope_events
BEGIN
    SELECT RAISE(ABORT, 'consent_scope_events is append-only');
END;

CREATE TRIGGER IF NOT EXISTS trg_recording_chunks_block_update
BEFORE UPDATE ON recording_chunks
BEGIN
    SELECT RAISE(ABORT, 'recording_chunks is append-only');
END;

CREATE TRIGGER IF NOT EXISTS trg_recording_chunks_block_delete
BEFORE DELETE ON recording_chunks
BEGIN
    SELECT RAISE(ABORT, 'recording_chunks is append-only');
END;

CREATE TRIGGER IF NOT EXISTS trg_transcript_segments_block_update
BEFORE UPDATE ON transcript_segments
BEGIN
    SELECT RAISE(ABORT, 'transcript_segments is append-only');
END;

CREATE TRIGGER IF NOT EXISTS trg_transcript_segments_block_delete
BEFORE DELETE ON transcript_segments
BEGIN
    SELECT RAISE(ABORT, 'transcript_segments is append-only');
END;

CREATE TRIGGER IF NOT EXISTS trg_transcript_revisions_block_update
BEFORE UPDATE ON transcript_revisions
BEGIN
    SELECT RAISE(ABORT, 'transcript_revisions is append-only');
END;

CREATE TRIGGER IF NOT EXISTS trg_transcript_revisions_block_delete
BEFORE DELETE ON transcript_revisions
BEGIN
    SELECT RAISE(ABORT, 'transcript_revisions is append-only');
END;

CREATE TRIGGER IF NOT EXISTS trg_redaction_findings_block_update
BEFORE UPDATE ON redaction_findings
BEGIN
    SELECT RAISE(ABORT, 'redaction_findings is append-only');
END;

CREATE TRIGGER IF NOT EXISTS trg_redaction_findings_block_delete
BEFORE DELETE ON redaction_findings
BEGIN
    SELECT RAISE(ABORT, 'redaction_findings is append-only');
END;

CREATE TRIGGER IF NOT EXISTS trg_redaction_revisions_block_update
BEFORE UPDATE ON redaction_revisions
BEGIN
    SELECT RAISE(ABORT, 'redaction_revisions is append-only');
END;

CREATE TRIGGER IF NOT EXISTS trg_redaction_revisions_block_delete
BEFORE DELETE ON redaction_revisions
BEGIN
    SELECT RAISE(ABORT, 'redaction_revisions is append-only');
END;

CREATE TRIGGER IF NOT EXISTS trg_dialogue_turns_block_update
BEFORE UPDATE ON dialogue_turns
BEGIN
    SELECT RAISE(ABORT, 'dialogue_turns is append-only');
END;

CREATE TRIGGER IF NOT EXISTS trg_dialogue_turns_block_delete
BEFORE DELETE ON dialogue_turns
BEGIN
    SELECT RAISE(ABORT, 'dialogue_turns is append-only');
END;

CREATE TRIGGER IF NOT EXISTS trg_feedback_events_block_update
BEFORE UPDATE ON feedback_events
BEGIN
    SELECT RAISE(ABORT, 'feedback_events is append-only');
END;

CREATE TRIGGER IF NOT EXISTS trg_feedback_events_block_delete
BEFORE DELETE ON feedback_events
BEGIN
    SELECT RAISE(ABORT, 'feedback_events is append-only');
END;

CREATE TRIGGER IF NOT EXISTS trg_agent_plans_block_update
BEFORE UPDATE ON agent_plans
BEGIN
    SELECT RAISE(ABORT, 'agent_plans is append-only');
END;

CREATE TRIGGER IF NOT EXISTS trg_agent_plans_block_delete
BEFORE DELETE ON agent_plans
BEGIN
    SELECT RAISE(ABORT, 'agent_plans is append-only');
END;

CREATE TRIGGER IF NOT EXISTS trg_safety_decisions_block_update
BEFORE UPDATE ON safety_decisions
BEGIN
    SELECT RAISE(ABORT, 'safety_decisions is append-only');
END;

CREATE TRIGGER IF NOT EXISTS trg_safety_decisions_block_delete
BEFORE DELETE ON safety_decisions
BEGIN
    SELECT RAISE(ABORT, 'safety_decisions is append-only');
END;

CREATE TRIGGER IF NOT EXISTS trg_human_takeovers_block_update
BEFORE UPDATE ON human_takeovers
BEGIN
    SELECT RAISE(ABORT, 'human_takeovers is append-only');
END;

CREATE TRIGGER IF NOT EXISTS trg_human_takeovers_block_delete
BEFORE DELETE ON human_takeovers
BEGIN
    SELECT RAISE(ABORT, 'human_takeovers is append-only');
END;

CREATE TRIGGER IF NOT EXISTS trg_asset_claims_block_update
BEFORE UPDATE ON asset_claims
BEGIN
    SELECT RAISE(ABORT, 'asset_claims is append-only');
END;

CREATE TRIGGER IF NOT EXISTS trg_asset_claims_block_delete
BEFORE DELETE ON asset_claims
BEGIN
    SELECT RAISE(ABORT, 'asset_claims is append-only');
END;

CREATE TRIGGER IF NOT EXISTS trg_asset_source_links_block_update
BEFORE UPDATE ON asset_source_links
BEGIN
    SELECT RAISE(ABORT, 'asset_source_links is append-only');
END;

CREATE TRIGGER IF NOT EXISTS trg_asset_source_links_block_delete
BEFORE DELETE ON asset_source_links
BEGIN
    SELECT RAISE(ABORT, 'asset_source_links is append-only');
END;

CREATE TRIGGER IF NOT EXISTS trg_asset_reviews_block_update
BEFORE UPDATE ON asset_reviews
BEGIN
    SELECT RAISE(ABORT, 'asset_reviews is append-only');
END;

CREATE TRIGGER IF NOT EXISTS trg_asset_reviews_block_delete
BEFORE DELETE ON asset_reviews
BEGIN
    SELECT RAISE(ABORT, 'asset_reviews is append-only');
END;

CREATE TRIGGER IF NOT EXISTS trg_language_feature_observations_block_update
BEFORE UPDATE ON language_feature_observations
BEGIN
    SELECT RAISE(ABORT, 'language_feature_observations is append-only');
END;

CREATE TRIGGER IF NOT EXISTS trg_language_feature_observations_block_delete
BEFORE DELETE ON language_feature_observations
BEGIN
    SELECT RAISE(ABORT, 'language_feature_observations is append-only');
END;

CREATE TRIGGER IF NOT EXISTS trg_personal_baselines_block_update
BEFORE UPDATE ON personal_baselines
BEGIN
    SELECT RAISE(ABORT, 'personal_baselines is append-only');
END;

CREATE TRIGGER IF NOT EXISTS trg_personal_baselines_block_delete
BEFORE DELETE ON personal_baselines
BEGIN
    SELECT RAISE(ABORT, 'personal_baselines is append-only');
END;

CREATE TRIGGER IF NOT EXISTS trg_audit_events_block_update
BEFORE UPDATE ON audit_events
BEGIN
    SELECT RAISE(ABORT, 'audit_events is append-only');
END;

CREATE TRIGGER IF NOT EXISTS trg_audit_events_block_delete
BEFORE DELETE ON audit_events
BEGIN
    SELECT RAISE(ABORT, 'audit_events is append-only');
END;

CREATE INDEX idx_subject_aliases_subject_created ON subject_aliases(subject_id, created_at);
CREATE INDEX idx_session_conditions_subject_created ON session_conditions(subject_id, created_at);
CREATE INDEX idx_consent_versions_subject_created ON consent_versions(subject_id, created_at);
CREATE INDEX idx_consent_scope_events_subject_created ON consent_scope_events(subject_id, created_at);
CREATE INDEX idx_field_sessions_subject_created ON field_sessions(subject_id, created_at);
CREATE INDEX idx_recording_sessions_subject_created ON recording_sessions(subject_id, created_at);
CREATE INDEX idx_recording_chunks_subject_created ON recording_chunks(subject_id, created_at);
CREATE INDEX idx_media_objects_subject_created ON media_objects(subject_id, created_at);
CREATE INDEX idx_transcript_segments_subject_created ON transcript_segments(subject_id, created_at);
CREATE INDEX idx_transcript_revisions_subject_created ON transcript_revisions(subject_id, created_at);
CREATE INDEX idx_redaction_findings_subject_created ON redaction_findings(subject_id, created_at);
CREATE INDEX idx_redaction_revisions_subject_created ON redaction_revisions(subject_id, created_at);
CREATE INDEX idx_dialogue_turns_subject_created ON dialogue_turns(subject_id, created_at);
CREATE INDEX idx_feedback_events_subject_created ON feedback_events(subject_id, created_at);
CREATE INDEX idx_agent_runs_subject_created ON agent_runs(subject_id, created_at);
CREATE INDEX idx_agent_plans_subject_created ON agent_plans(subject_id, created_at);
CREATE INDEX idx_tool_calls_subject_created ON tool_calls(subject_id, created_at);
CREATE INDEX idx_safety_decisions_subject_created ON safety_decisions(subject_id, created_at);
CREATE INDEX idx_human_takeovers_subject_created ON human_takeovers(subject_id, created_at);
CREATE INDEX idx_asset_claims_subject_created ON asset_claims(subject_id, created_at);
CREATE INDEX idx_asset_source_links_subject_created ON asset_source_links(subject_id, created_at);
CREATE INDEX idx_asset_reviews_subject_created ON asset_reviews(subject_id, created_at);
CREATE INDEX idx_language_observations_subject_created ON language_feature_observations(subject_id, created_at);
CREATE INDEX idx_personal_baselines_subject_created ON personal_baselines(subject_id, created_at);
CREATE INDEX idx_export_jobs_subject_created ON export_jobs(subject_id, created_at);
CREATE INDEX idx_withdrawal_jobs_subject_created ON withdrawal_jobs(subject_id, created_at);
CREATE INDEX idx_audit_events_subject_created ON audit_events(subject_id, created_at);

CREATE UNIQUE INDEX idx_subject_aliases_request ON subject_aliases(request_id);
CREATE UNIQUE INDEX idx_research_protocols_request ON research_protocols(request_id);
CREATE UNIQUE INDEX idx_session_conditions_request ON session_conditions(request_id);
CREATE UNIQUE INDEX idx_consent_versions_request ON consent_versions(request_id);
CREATE INDEX idx_consent_scope_events_request ON consent_scope_events(request_id);
CREATE UNIQUE INDEX idx_field_sessions_request ON field_sessions(request_id);
CREATE UNIQUE INDEX idx_recording_sessions_request ON recording_sessions(request_id);
CREATE UNIQUE INDEX idx_recording_chunks_request ON recording_chunks(request_id);
CREATE UNIQUE INDEX idx_media_objects_request ON media_objects(request_id);
CREATE UNIQUE INDEX idx_transcript_segments_request ON transcript_segments(request_id);
CREATE UNIQUE INDEX idx_transcript_revisions_request ON transcript_revisions(request_id);
CREATE UNIQUE INDEX idx_redaction_findings_request ON redaction_findings(request_id);
CREATE UNIQUE INDEX idx_redaction_revisions_request ON redaction_revisions(request_id);
CREATE UNIQUE INDEX idx_dialogue_turns_request ON dialogue_turns(request_id);
CREATE UNIQUE INDEX idx_feedback_events_request ON feedback_events(request_id);
CREATE UNIQUE INDEX idx_agent_runs_request ON agent_runs(request_id);
CREATE UNIQUE INDEX idx_agent_plans_request ON agent_plans(request_id);
CREATE UNIQUE INDEX idx_tool_calls_request ON tool_calls(request_id);
CREATE UNIQUE INDEX idx_safety_decisions_request ON safety_decisions(request_id);
CREATE UNIQUE INDEX idx_human_takeovers_request ON human_takeovers(request_id);
CREATE UNIQUE INDEX idx_asset_claims_request ON asset_claims(request_id);
CREATE UNIQUE INDEX idx_asset_source_links_request ON asset_source_links(request_id);
CREATE UNIQUE INDEX idx_asset_reviews_request ON asset_reviews(request_id);
CREATE UNIQUE INDEX idx_language_observations_request ON language_feature_observations(request_id);
CREATE UNIQUE INDEX idx_personal_baselines_request ON personal_baselines(request_id);
CREATE UNIQUE INDEX idx_export_jobs_request ON export_jobs(request_id);
CREATE UNIQUE INDEX idx_withdrawal_jobs_request ON withdrawal_jobs(request_id);
CREATE UNIQUE INDEX idx_audit_events_request ON audit_events(request_id);

CREATE INDEX idx_transcript_revisions_source_segment ON transcript_revisions(source_segment_id);
CREATE INDEX idx_redaction_findings_source_segment ON redaction_findings(source_segment_id);
CREATE INDEX idx_redaction_revisions_finding ON redaction_revisions(finding_id);
CREATE INDEX idx_dialogue_turns_source_segment ON dialogue_turns(source_segment_id);
CREATE INDEX idx_asset_claims_source_segment ON asset_claims(source_segment_id);
CREATE INDEX idx_asset_source_links_source_segment ON asset_source_links(source_segment_id);
CREATE INDEX idx_language_observations_source_segment ON language_feature_observations(source_segment_id);
