mod support;

use hippo_memory::{
    AuthorizationScope, ConflictInput, ConflictStatus, L2SceneInput, L2SceneKind, ReviewStatus,
    SceneRevisionReason, Sensitivity,
};
use uuid::Uuid;

#[test]
fn conflicting_facts_are_preserved_in_one_unresolved_group() {
    let memory = support::TestMemory::new();
    let first = support::seed_approved_atom(
        &memory,
        support::SUBJECT_A,
        "出生于 1948 年，喜欢讲老厂里的故事。",
        AuthorizationScope::LocalAgentUse,
        Sensitivity::Standard,
    );
    let second = support::seed_approved_atom(
        &memory,
        support::SUBJECT_A,
        "出生于 1950 年，喜欢讲老厂里的故事。",
        AuthorizationScope::LocalAgentUse,
        Sensitivity::Standard,
    );

    let request_id = Uuid::new_v4();
    let mut expected_members = vec![first.atom_id(), second.atom_id()];
    expected_members.sort();
    let requested_members = [expected_members[1], expected_members[0]];

    let group = memory
        .database()
        .record_conflict(
            &support::subject(support::SUBJECT_A),
            request_id,
            ConflictInput::new(
                requested_members,
                "birth_year".to_owned(),
                "两条已批准事实给出了不同出生年份".to_owned(),
                ConflictStatus::Unresolved,
                None,
            ),
        )
        .unwrap();
    let replay = memory
        .database()
        .record_conflict(
            &support::subject(support::SUBJECT_A),
            request_id,
            ConflictInput::new(
                requested_members,
                "birth_year".to_owned(),
                "两条已批准事实给出了不同出生年份".to_owned(),
                ConflictStatus::Unresolved,
                None,
            ),
        )
        .unwrap();

    assert_eq!(group.member_ids(), expected_members);
    assert_eq!(replay.member_ids(), expected_members);
    assert_eq!(group.status(), ConflictStatus::Unresolved);
    assert!(group.resolved_atom_id().is_none());
    assert_eq!(first.conflict_group_id(), None);
    assert_eq!(second.conflict_group_id(), None);
}

#[test]
fn scene_stores_atom_ids_not_fact_copies_and_freeze_blocks_auto_revisions() {
    let memory = support::TestMemory::new();
    let atom = support::seed_approved_atom(
        &memory,
        support::SUBJECT_A,
        "年轻时在纺织厂上夜班，常和同事一起修机器。",
        AuthorizationScope::LocalAgentUse,
        Sensitivity::Standard,
    );

    let scene = memory
        .database()
        .create_l2_scene(
            &support::subject(support::SUBJECT_A),
            Uuid::new_v4(),
            L2SceneInput::new(
                "纺织厂夜班".to_owned(),
                L2SceneKind::WorkMemory,
                None,
                ReviewStatus::PendingReview,
                [atom.atom_id()],
            ),
        )
        .unwrap();

    assert_eq!(scene.revision(), 1);
    assert_eq!(scene.atom_ids(), &[atom.atom_id()]);
    assert!(!format!("{scene:?}").contains("纺织厂"));

    let frozen = memory
        .database()
        .revise_l2_scene(
            &support::subject(support::SUBJECT_A),
            scene.scene_id(),
            Uuid::new_v4(),
            SceneRevisionReason::HumanFreeze,
            L2SceneInput::new(
                "纺织厂夜班".to_owned(),
                L2SceneKind::WorkMemory,
                None,
                ReviewStatus::Approved,
                [atom.atom_id()],
            ),
        )
        .unwrap();
    assert!(frozen.frozen());

    let auto_result = memory.database().revise_l2_scene(
        &support::subject(support::SUBJECT_A),
        scene.scene_id(),
        Uuid::new_v4(),
        SceneRevisionReason::ModelRegeneration,
        L2SceneInput::new(
            "模型试图改写".to_owned(),
            L2SceneKind::WorkMemory,
            None,
            ReviewStatus::PendingReview,
            [atom.atom_id()],
        ),
    );

    assert_eq!(
        auto_result.unwrap_err(),
        hippo_memory::MemoryError::SceneFrozen
    );
}

#[test]
fn scene_rejects_cross_subject_or_unapproved_atom_members() {
    let memory = support::TestMemory::new();
    let other_subject = support::seed_approved_atom(
        &memory,
        support::SUBJECT_B,
        "另一个受试者也在纺织厂工作。",
        AuthorizationScope::LocalAgentUse,
        Sensitivity::Standard,
    );

    let cross_subject = memory.database().create_l2_scene(
        &support::subject(support::SUBJECT_A),
        Uuid::new_v4(),
        L2SceneInput::new(
            "跨受试者污染".to_owned(),
            L2SceneKind::WorkMemory,
            None,
            ReviewStatus::PendingReview,
            [other_subject.atom_id()],
        ),
    );
    assert_eq!(
        cross_subject.unwrap_err(),
        hippo_memory::MemoryError::InvalidSource
    );

    let raw = support::insert_raw_atom(
        &memory,
        support::SUBJECT_A,
        "尚未通过审核的候选事实。",
        AuthorizationScope::LocalAgentUse,
        Sensitivity::Standard,
        ReviewStatus::PendingReview,
        None,
    );
    let unapproved = memory.database().create_l2_scene(
        &support::subject(support::SUBJECT_A),
        Uuid::new_v4(),
        L2SceneInput::new(
            "未审核污染".to_owned(),
            L2SceneKind::ConversationCue,
            None,
            ReviewStatus::PendingReview,
            [raw.atom_id()],
        ),
    );
    assert_eq!(
        unapproved.unwrap_err(),
        hippo_memory::MemoryError::InvalidSource
    );
}
