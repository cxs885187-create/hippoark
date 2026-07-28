mod support;

use std::fs;
use std::path::Path;

use hippo_memory::{
    AuthorizationScope, L1AtomType, L2SceneKind, MemoryError, MemoryRebuildPlan,
    MemoryRebuildStatus, PersonaFieldKind, RebuildAtom, RebuildPersonaField, RebuildPersonaProfile,
    RebuildScene, RebuildSourceTurn, ReviewStatus, Sensitivity,
};
use hippo_policy::ConsentVersion;
use support::{
    SUBJECT_A, TestMemory, approved_turn, open_raw_memory_connection, source_span, subject,
};
use uuid::Uuid;

const SOURCE_TEXT: &str = "I worked night shifts at Cedar Mill and repaired looms with my friends.";

#[test]
fn fixed_projection_rebuilds_deterministically_after_database_deletion() {
    let memory = TestMemory::new();
    let source_segment_id = Uuid::new_v4();
    let plan = rebuild_plan(source_segment_id, "mill_night_shift");

    let first_job = memory
        .database()
        .rebuild_subject(&subject(SUBJECT_A), Uuid::new_v4(), &plan)
        .unwrap();
    assert_eq!(first_job.status(), MemoryRebuildStatus::Completed);
    let first_digest = memory
        .database()
        .deterministic_digest(&subject(SUBJECT_A))
        .unwrap();

    delete_memory_database(memory.path());
    let rebuilt = memory.reopen().unwrap();
    let second_job = rebuilt
        .rebuild_subject(&subject(SUBJECT_A), Uuid::new_v4(), &plan)
        .unwrap();
    assert_eq!(second_job.status(), MemoryRebuildStatus::Completed);
    let second_digest = rebuilt.deterministic_digest(&subject(SUBJECT_A)).unwrap();

    assert_eq!(second_digest, first_digest);

    let connection = open_raw_memory_connection(memory.path());
    let (status, watermark, model_version, prompt_sha256, output_sha256, completed_at): (
        String,
        String,
        String,
        String,
        String,
        Option<String>,
    ) = connection
        .query_row(
            "SELECT status, input_watermark, model_version, prompt_sha256, output_sha256,
                    completed_at
             FROM memory_rebuild_jobs",
            [],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                ))
            },
        )
        .unwrap();
    assert_eq!(status, "completed");
    assert_eq!(watermark, "ledger:subject-a:approved-through-42");
    assert_eq!(model_version, "fake-memory-model-v1");
    assert_eq!(prompt_sha256, "5a".repeat(32));
    assert_eq!(output_sha256.len(), 64);
    assert!(completed_at.is_some());
}

#[test]
fn invalid_projection_records_pending_remediation_without_partial_memory() {
    let memory = TestMemory::new();
    let plan = rebuild_plan(Uuid::new_v4(), "unknown_atom_key");

    assert_eq!(
        memory
            .database()
            .rebuild_subject(&subject(SUBJECT_A), Uuid::new_v4(), &plan)
            .unwrap_err(),
        MemoryError::InvalidRequest
    );

    let connection = open_raw_memory_connection(memory.path());
    let status: String = connection
        .query_row(
            "SELECT status FROM memory_rebuild_jobs WHERE subject_id = ?1",
            [SUBJECT_A],
            |row| row.get(0),
        )
        .unwrap();
    let l0_count: i64 = connection
        .query_row("SELECT COUNT(*) FROM memory_l0_turns", [], |row| row.get(0))
        .unwrap();
    let l1_count: i64 = connection
        .query_row("SELECT COUNT(*) FROM memory_l1_atoms", [], |row| row.get(0))
        .unwrap();
    assert_eq!(status, "pending_remediation");
    assert_eq!(l0_count, 0);
    assert_eq!(l1_count, 0);
}

fn rebuild_plan(source_segment_id: Uuid, scene_atom_key: &str) -> MemoryRebuildPlan {
    let session_id = Uuid::new_v4();
    let turn_id = Uuid::new_v4();
    let approved = approved_turn(SUBJECT_A, session_id, turn_id, SOURCE_TEXT);
    let accepted_event_id = approved.event().event_id();
    let end_byte = u32::try_from(SOURCE_TEXT.len()).unwrap();

    MemoryRebuildPlan::new(
        "ledger:subject-a:approved-through-42",
        "fake-memory-model-v1",
        [0x5a; 32],
        [RebuildSourceTurn::new(
            approved,
            ConsentVersion::new(1).unwrap(),
            source_segment_id,
            1,
            0,
            end_byte,
        )],
        [RebuildAtom::new(
            "mill_night_shift",
            accepted_event_id,
            L1AtomType::EpisodicEvent,
            "Worked night shifts at Cedar Mill and repaired looms with friends.",
            0.9,
            0.8,
            Sensitivity::Standard,
            AuthorizationScope::LocalAgentUse,
            ReviewStatus::Approved,
            source_span(source_segment_id, 0, end_byte),
        )],
        [RebuildScene::new(
            "Cedar Mill night shifts",
            L2SceneKind::WorkMemory,
            None,
            ReviewStatus::PendingReview,
            [scene_atom_key.to_owned()],
        )],
        [RebuildPersonaProfile::new(
            ReviewStatus::PendingReview,
            [RebuildPersonaField::new(
                PersonaFieldKind::NarrativeTheme,
                "Often returns to Cedar Mill work stories",
                0.8,
                ["mill_night_shift".to_owned()],
            )],
        )],
    )
}

fn delete_memory_database(path: &Path) {
    for suffix in ["", "-wal", "-shm"] {
        let candidate = path.with_file_name(format!(
            "{}{}",
            path.file_name().unwrap().to_string_lossy(),
            suffix
        ));
        if candidate.exists() {
            fs::remove_file(candidate).unwrap();
        }
    }
}
