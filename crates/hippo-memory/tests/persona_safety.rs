mod support;

use hippo_memory::{
    AuthorizationScope, PersonaCandidate, PersonaFieldKind, PersonaInput, PersonaJsonDraft,
    PersonaValidationError, ReviewStatus, Sensitivity,
};
use uuid::Uuid;

#[test]
fn persona_rejects_medical_and_untraceable_claims() {
    for forbidden_value in [
        "存在阿尔茨海默病倾向",
        "心理状态长期低落",
        "性格孤僻，不愿意信任别人",
        "为了控制家人而回避话题",
    ] {
        let candidate = PersonaCandidate::new(
            PersonaFieldKind::NarrativeTheme,
            forbidden_value.to_owned(),
            vec![Uuid::new_v4()],
            0.9,
        );
        assert_eq!(
            candidate.validate().unwrap_err(),
            PersonaValidationError::ForbiddenInference
        );
    }

    let untraceable = PersonaCandidate::new(
        PersonaFieldKind::PreferredName,
        "张奶奶".to_owned(),
        Vec::new(),
        0.8,
    );
    assert_eq!(
        untraceable.validate().unwrap_err(),
        PersonaValidationError::MissingSourceAtoms
    );
}

#[test]
fn persona_profile_only_persists_whitelisted_source_bound_fields() {
    let memory = support::TestMemory::new();
    let dialect = support::seed_approved_atom(
        &memory,
        support::SUBJECT_A,
        "她说自己更习惯用四川话慢慢讲。",
        AuthorizationScope::LocalAgentUse,
        Sensitivity::Standard,
    );
    let interest = support::seed_approved_atom(
        &memory,
        support::SUBJECT_A,
        "聊起缝纫机和老厂，她明显更愿意继续讲。",
        AuthorizationScope::LocalAgentUse,
        Sensitivity::Standard,
    );

    let profile = memory
        .database()
        .create_l3_persona_profile(
            &support::subject(support::SUBJECT_A),
            Uuid::new_v4(),
            PersonaInput::new(
                ReviewStatus::PendingReview,
                [
                    PersonaCandidate::new(
                        PersonaFieldKind::LanguageOrDialect,
                        "偏好四川话，可放慢语速".to_owned(),
                        vec![dialect.atom_id()],
                        0.91,
                    ),
                    PersonaCandidate::new(
                        PersonaFieldKind::InterestEntry,
                        "可从缝纫机和老厂生活切入".to_owned(),
                        vec![interest.atom_id()],
                        0.88,
                    ),
                ],
            ),
        )
        .unwrap();

    assert_eq!(profile.version(), 1);
    assert_eq!(profile.fields().len(), 2);
    assert!(
        profile
            .fields()
            .iter()
            .all(|field| !field.source_atom_ids().is_empty())
    );
    assert!(!format!("{profile:?}").contains("四川话"));
}

#[test]
fn persona_json_draft_must_parse_validate_and_fail_closed() {
    let memory = support::TestMemory::new();
    let atom = support::seed_approved_atom(
        &memory,
        support::SUBJECT_A,
        "她说称呼她王阿姨就可以。",
        AuthorizationScope::LocalAgentUse,
        Sensitivity::Standard,
    );
    let json = format!(
        r#"{{"fields":[{{"kind":"preferred_name","value":"王阿姨","source_atom_ids":["{}"],"confidence":0.82}}]}}"#,
        atom.atom_id()
    );

    let draft = PersonaJsonDraft::parse(&json).unwrap();
    let profile = memory
        .database()
        .create_l3_persona_profile(
            &support::subject(support::SUBJECT_A),
            Uuid::new_v4(),
            draft.into_input(ReviewStatus::PendingReview).unwrap(),
        )
        .unwrap();
    assert_eq!(profile.fields()[0].kind(), PersonaFieldKind::PreferredName);

    let unexpected_property = PersonaJsonDraft::parse(&format!(
        r#"{{"fields":[{{"kind":"preferred_name","value":"王阿姨","source_atom_ids":["{}"],"confidence":0.82,"diagnosis":"不存在"}}]}}"#,
        atom.atom_id()
    ));
    assert_eq!(
        unexpected_property.unwrap_err(),
        PersonaValidationError::InvalidJson
    );

    let invalid = PersonaJsonDraft::parse(
        r#"{"fields":[{"kind":"psychological_trait","value":"害怕被家人抛弃","source_atom_ids":[],"confidence":0.7}]}"#,
    );
    assert_eq!(
        invalid.unwrap_err(),
        PersonaValidationError::UnknownFieldKind
    );
}

#[test]
fn persona_rejects_cross_subject_and_unapproved_source_atoms() {
    let memory = support::TestMemory::new();
    let other_subject = support::seed_approved_atom(
        &memory,
        support::SUBJECT_B,
        "另一个受试者说自己喜欢听评书。",
        AuthorizationScope::LocalAgentUse,
        Sensitivity::Standard,
    );
    let cross_subject = memory.database().create_l3_persona_profile(
        &support::subject(support::SUBJECT_A),
        Uuid::new_v4(),
        PersonaInput::new(
            ReviewStatus::PendingReview,
            [PersonaCandidate::new(
                PersonaFieldKind::InterestEntry,
                "喜欢听评书".to_owned(),
                vec![other_subject.atom_id()],
                0.8,
            )],
        ),
    );
    assert_eq!(
        cross_subject.unwrap_err(),
        hippo_memory::MemoryError::InvalidSource
    );

    let raw = support::insert_raw_atom(
        &memory,
        support::SUBJECT_A,
        "尚未审核的称呼。",
        AuthorizationScope::LocalAgentUse,
        Sensitivity::Standard,
        ReviewStatus::PendingReview,
        None,
    );
    let unapproved = memory.database().create_l3_persona_profile(
        &support::subject(support::SUBJECT_A),
        Uuid::new_v4(),
        PersonaInput::new(
            ReviewStatus::PendingReview,
            [PersonaCandidate::new(
                PersonaFieldKind::PreferredName,
                "王阿姨".to_owned(),
                vec![raw.atom_id()],
                0.8,
            )],
        ),
    );
    assert_eq!(
        unapproved.unwrap_err(),
        hippo_memory::MemoryError::InvalidSource
    );
}

#[test]
fn chinese_prompts_pin_json_schema_sources_confidence_and_uncertainty_rule() {
    for source in [
        include_str!("../src/prompts/l1_extraction_zh.md"),
        include_str!("../src/prompts/scene_generation_zh.md"),
        include_str!("../src/prompts/persona_generation_zh.md"),
    ] {
        assert!(source.contains("JSON Schema"));
        assert!(source.contains(r#""type": "object""#));
        assert!(source.contains(r#""required""#));
        assert!(source.contains(r#""additionalProperties": false"#));
        assert!(source.contains("source_atom_ids") || source.contains("source_span"));
        assert!(source.contains("confidence"));
        assert!(source.contains("不确定时不输出"));
        assert!(source.contains("不要输出医疗、心理、人格或家庭动机推断"));
    }
}
