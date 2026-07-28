mod support;

use hippo_memory::{
    AuthorizationScope, L2SceneInput, L2SceneKind, PersonaCandidate, PersonaFieldKind,
    PersonaInput, ReviewStatus, Sensitivity, SourceRetractionRequest,
};
use rusqlite::params;
use support::{SUBJECT_A, TestMemory, open_raw_memory_connection, seed_approved_atom, subject};
use uuid::Uuid;

const SOURCE_TEXT: &str = "source segment secret: worked night shifts at Cedar Mill";
const SCENE_TITLE: &str = "Cedar Mill night shifts";
const PERSONA_VALUE: &str = "Prefers discussing Cedar Mill work stories";

#[test]
fn retraction_removes_all_payload_and_indexes() {
    let memory = TestMemory::new();
    let atom = seed_approved_atom(
        &memory,
        SUBJECT_A,
        SOURCE_TEXT,
        AuthorizationScope::LocalAgentUse,
        Sensitivity::Standard,
    );
    let scene = memory
        .database()
        .create_l2_scene(
            &subject(SUBJECT_A),
            Uuid::new_v4(),
            L2SceneInput::new(
                SCENE_TITLE.to_owned(),
                L2SceneKind::WorkMemory,
                None,
                ReviewStatus::PendingReview,
                [atom.atom_id()],
            ),
        )
        .unwrap();
    let profile = memory
        .database()
        .create_l3_persona_profile(
            &subject(SUBJECT_A),
            Uuid::new_v4(),
            PersonaInput::new(
                ReviewStatus::PendingReview,
                [PersonaCandidate::new(
                    PersonaFieldKind::NarrativeTheme,
                    PERSONA_VALUE.to_owned(),
                    vec![atom.atom_id()],
                    0.8,
                )],
            ),
        )
        .unwrap();
    {
        let connection = open_raw_memory_connection(memory.path());
        connection
            .execute(
                "INSERT INTO memory_embeddings(
                    embedding_id, subject_id, atom_id, model_id, vector, request_id,
                    payload_sha256, created_at, dimension, generation
                 ) VALUES (?1, ?2, ?3, 'synthetic-local-v1', ?4, ?5, ?6, ?7, 2, 1)",
                params![
                    Uuid::new_v4().to_string(),
                    SUBJECT_A,
                    atom.atom_id().to_string(),
                    [0_u8; 8].as_slice(),
                    Uuid::new_v4().to_string(),
                    "a".repeat(64),
                    chrono::Utc::now().to_rfc3339(),
                ],
            )
            .unwrap();
    }

    let request = SourceRetractionRequest::new(
        Uuid::new_v4(),
        subject(SUBJECT_A),
        atom.source_segment_id(),
        "consent_withdrawn",
    )
    .unwrap();
    let receipt = memory.database().retract_source(&request).unwrap();
    assert_eq!(receipt.source_segment_id(), atom.source_segment_id());

    let report = memory
        .database()
        .scan_for_source(&subject(SUBJECT_A), atom.source_segment_id())
        .unwrap();
    assert_eq!(report.payload_rows, 0);
    assert_eq!(report.fts_rows, 0);
    assert_eq!(report.vector_rows, 0);
    assert_eq!(report.scene_references, 0);
    assert_eq!(report.persona_references, 0);
    assert_eq!(report.tombstones, 1);
    assert_eq!(report.rebuilding_scenes, 1);
    assert_eq!(report.rebuilding_personas, 1);

    let connection = open_raw_memory_connection(memory.path());
    let (scene_title, scene_status): (String, String) = connection
        .query_row(
            "SELECT title, rebuild_status FROM memory_l2_scenes WHERE scene_id = ?1",
            [scene.scene_id().to_string()],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert!(!scene_title.contains("Cedar Mill"));
    assert_eq!(scene_status, "rebuilding");

    let profile_status: String = connection
        .query_row(
            "SELECT rebuild_status FROM memory_l3_profiles WHERE profile_id = ?1",
            [profile.profile_id().to_string()],
            |row| row.get(0),
        )
        .unwrap();
    let remaining_persona_fields: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM memory_l3_profile_fields WHERE profile_id = ?1",
            [profile.profile_id().to_string()],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(profile_status, "rebuilding");
    assert_eq!(remaining_persona_fields, 0);
}
