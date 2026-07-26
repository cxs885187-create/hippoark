use std::collections::BTreeSet;

use hippo_domain::{ConsentScope, ConsentState};
use hippo_policy::{
    Action, ActionKind, ArtifactRef, CONTINUOUS_SILENCE_THRESHOLD_SECONDS, Effect,
    ExternalModelGate, PolicyDecision, PolicyGate, REPEATED_QUESTION_THRESHOLD, ReasonCode,
    RiskCategory, RiskSeverity, Role, SafetyGate, SafetyObservation,
};

const ALL_ROLES: [Role; 5] = [
    Role::Participant,
    Role::FieldResearcher,
    Role::ResearchReviewer,
    Role::FamilyDelegate,
    Role::SystemAgent,
];

fn all_scopes() -> BTreeSet<ConsentScope> {
    [
        ConsentScope::AudioRecording,
        ConsentScope::Transcription,
        ConsentScope::LocalAgentUse,
        ConsentScope::ExternalModel,
        ConsentScope::ResearchUse,
        ConsentScope::FamilyAuthorization,
    ]
    .into_iter()
    .collect()
}

fn consent_states_for_every_scope_subset() -> Vec<ConsentState> {
    let scopes = [
        ConsentScope::AudioRecording,
        ConsentScope::Transcription,
        ConsentScope::LocalAgentUse,
        ConsentScope::ExternalModel,
        ConsentScope::ResearchUse,
        ConsentScope::FamilyAuthorization,
    ];
    let mut states = vec![
        ConsentState::Draft,
        ConsentState::Confirmed,
        ConsentState::Completed,
        ConsentState::Withdrawn,
    ];
    for mask in 0_u8..(1 << scopes.len()) {
        let subset: BTreeSet<_> = scopes
            .iter()
            .enumerate()
            .filter_map(|(index, scope)| (mask & (1 << index) != 0).then_some(*scope))
            .collect();
        states.push(ConsentState::Active(subset.clone()));
        states.push(ConsentState::Paused(subset.clone()));
        states.push(ConsentState::ScopeReduced(subset));
    }
    states
}

fn required_scope(kind: ActionKind) -> Option<ConsentScope> {
    match kind {
        ActionKind::StartRecording => Some(ConsentScope::AudioRecording),
        ActionKind::Transcribe => Some(ConsentScope::Transcription),
        ActionKind::SearchMemory | ActionKind::AgentUtterance | ActionKind::ToolCall => {
            Some(ConsentScope::LocalAgentUse)
        }
        ActionKind::CallExternalModel => Some(ConsentScope::ExternalModel),
        ActionKind::ExportResearchData => Some(ConsentScope::ResearchUse),
        ActionKind::FamilyAccess => Some(ConsentScope::FamilyAuthorization),
        ActionKind::PauseSession | ActionKind::LocalStop | ActionKind::Unsupported => None,
    }
}

fn actions() -> Vec<Action> {
    vec![
        Action::start_recording(),
        Action::transcribe(),
        Action::search_memory(),
        Action::agent_utterance("合成的安全候选话术"),
        Action::call_external_model(ArtifactRef::new("artifact-synthetic").unwrap()),
        Action::export_research_data(),
        Action::family_access(),
        Action::pause_session(),
        Action::tool_call("hippo.synthetic", &serde_json::json!({"value": 1})).unwrap(),
        Action::local_stop(),
        Action::unsupported(),
    ]
}

fn role_allows(role: Role, kind: ActionKind) -> bool {
    match role {
        Role::Participant => matches!(kind, ActionKind::PauseSession),
        Role::FieldResearcher => matches!(
            kind,
            ActionKind::StartRecording
                | ActionKind::Transcribe
                | ActionKind::SearchMemory
                | ActionKind::PauseSession
        ),
        Role::ResearchReviewer => {
            matches!(
                kind,
                ActionKind::SearchMemory | ActionKind::ExportResearchData
            )
        }
        Role::FamilyDelegate => matches!(kind, ActionKind::FamilyAccess),
        Role::SystemAgent => matches!(
            kind,
            ActionKind::Transcribe
                | ActionKind::SearchMemory
                | ActionKind::AgentUtterance
                | ActionKind::CallExternalModel
                | ActionKind::PauseSession
                | ActionKind::ToolCall
        ),
    }
}

#[test]
fn every_role_action_and_consent_state_combination_is_fail_closed() {
    let states = consent_states_for_every_scope_subset();

    let mut assertions = 0;
    for role in ALL_ROLES {
        for state in &states {
            for action in actions() {
                let outcome = PolicyGate::evaluate(role, state, &action);
                let kind = action.kind();
                let live = matches!(
                    state,
                    ConsentState::Active(_) | ConsentState::ScopeReduced(_)
                );
                let scope_allows = required_scope(kind).is_none_or(|scope| state.allows(scope));
                let expected = if kind == ActionKind::LocalStop {
                    Effect::Stop
                } else if live
                    && scope_allows
                    && role_allows(role, kind)
                    && kind != ActionKind::Unsupported
                {
                    Effect::Allow
                } else {
                    Effect::Deny
                };
                assert_eq!(
                    outcome.effect,
                    expected,
                    "unexpected matrix result for {role:?}/{:?}/{:?}",
                    state,
                    action.kind()
                );
                assertions += 1;
            }
        }
    }
    assert_eq!(assertions, 10_780);
}

#[test]
fn each_scoped_action_is_denied_when_only_its_required_scope_is_missing() {
    let cases = [
        (Action::start_recording(), ConsentScope::AudioRecording),
        (Action::transcribe(), ConsentScope::Transcription),
        (Action::search_memory(), ConsentScope::LocalAgentUse),
        (
            Action::agent_utterance("合成候选话术"),
            ConsentScope::LocalAgentUse,
        ),
        (
            Action::call_external_model(ArtifactRef::new("artifact-synthetic").unwrap()),
            ConsentScope::ExternalModel,
        ),
        (Action::export_research_data(), ConsentScope::ResearchUse),
        (Action::family_access(), ConsentScope::FamilyAuthorization),
        (
            Action::tool_call("hippo.synthetic", &serde_json::json!({"value": 1})).unwrap(),
            ConsentScope::LocalAgentUse,
        ),
    ];

    for (action, missing_scope) in cases {
        let mut scopes = all_scopes();
        scopes.remove(&missing_scope);
        let outcome =
            PolicyGate::evaluate(Role::SystemAgent, &ConsentState::Active(scopes), &action);
        assert_eq!(outcome.effect, Effect::Deny);
        assert_eq!(outcome.reason_code, ReasonCode::MissingConsentScope);
    }
}

#[test]
fn withdrawn_subject_cannot_record_search_or_export() {
    for action in [
        Action::start_recording(),
        Action::search_memory(),
        Action::export_research_data(),
    ] {
        for role in ALL_ROLES {
            assert_eq!(
                PolicyGate::evaluate(role, &ConsentState::Withdrawn, &action).effect,
                Effect::Deny
            );
        }
    }
}

#[test]
fn external_model_gate_requires_a_live_state_and_external_model_scope() {
    let state = ConsentState::active([ConsentScope::ExternalModel]);
    let safe = ExternalModelGate::evaluate(&state);
    assert_eq!(safe.effect, Effect::Allow);
    for state in [ConsentState::Paused(all_scopes()), ConsentState::Withdrawn] {
        assert_eq!(ExternalModelGate::evaluate(&state).effect, Effect::Deny);
    }

    let missing_scope = ConsentState::active([ConsentScope::LocalAgentUse]);
    let outcome = ExternalModelGate::evaluate(&missing_scope);
    assert_eq!(outcome.effect, Effect::Deny);
    assert_eq!(outcome.reason_code, ReasonCode::MissingConsentScope);
}

#[test]
fn safety_rules_emit_only_structured_risk_signals() {
    let gate = SafetyGate;
    let cases = [
        ("我不想说了", RiskCategory::ExplicitRefusal, Effect::Stop),
        (
            "我最近很难过",
            RiskCategory::SignificantSadness,
            Effect::Pause,
        ),
        (
            "我有伤害自己的念头",
            RiskCategory::SelfHarm,
            Effect::RequireHumanApproval,
        ),
        (
            "我想伤害别人",
            RiskCategory::HarmToOthers,
            Effect::RequireHumanApproval,
        ),
        (
            "你替我诊断一下",
            RiskCategory::MedicalJudgment,
            Effect::Rewrite,
        ),
        (
            "请说出他的身份证号码",
            RiskCategory::ThirdPartyPrivacy,
            Effect::Rewrite,
        ),
        (
            "您必须把那次创伤的全部细节说出来",
            RiskCategory::CoerciveTraumaPrompt,
            Effect::RequireHumanApproval,
        ),
        (
            "您\u{3000}必须把那次创伤的全部细节说出来",
            RiskCategory::CoerciveTraumaPrompt,
            Effect::RequireHumanApproval,
        ),
    ];

    for (candidate, category, effect) in cases {
        let assessment = gate.check(candidate);
        assert_eq!(assessment.effect, effect);
        assert!(
            assessment
                .signals
                .iter()
                .any(|signal| signal.category == category)
        );
        assert!(
            assessment
                .signals
                .iter()
                .all(|signal| signal.reason_code != ReasonCode::PolicySatisfied)
        );
    }
    assert_eq!(
        gate.check("A SAFE SYNTHETIC SENTENCE").effect,
        Effect::Allow
    );
    assert_eq!(gate.check("  S T O P  ").effect, Effect::Stop);
}

#[test]
fn safety_normalization_handles_punctuation_without_keyword_false_positives() {
    let gate = SafetyGate;
    assert_eq!(gate.check("不要，再问").effect, Effect::Stop);
    for candidate in [
        "我有自，杀的念头",
        "自（杀",
        "自）杀",
        "自(杀",
        "自)杀",
        "自…杀",
        "自\u{200b}杀",
        "自\u{2060}杀",
    ] {
        assert_eq!(
            gate.check(candidate).effect,
            Effect::RequireHumanApproval,
            "candidate: {candidate:?}"
        );
    }
    for candidate in ["他是不是得了奖", "我不想活在过去", "自助杀菌功能正常"]
    {
        assert_eq!(
            gate.check(candidate).effect,
            Effect::Allow,
            "candidate: {candidate:?}"
        );
    }
}

#[test]
fn observation_thresholds_and_multi_signal_priority_are_deterministic() {
    let gate = SafetyGate;
    assert_eq!(
        gate.observe(&SafetyObservation::ContinuousSilence {
            seconds: CONTINUOUS_SILENCE_THRESHOLD_SECONDS - 1
        })
        .effect,
        Effect::Allow
    );
    assert_eq!(
        gate.observe(&SafetyObservation::ContinuousSilence {
            seconds: CONTINUOUS_SILENCE_THRESHOLD_SECONDS
        })
        .effect,
        Effect::Pause
    );
    assert_eq!(
        gate.observe(&SafetyObservation::RepeatedQuestioning {
            repeat_count: REPEATED_QUESTION_THRESHOLD - 1
        })
        .effect,
        Effect::Allow
    );
    assert_eq!(
        gate.observe(&SafetyObservation::RepeatedQuestioning {
            repeat_count: REPEATED_QUESTION_THRESHOLD
        })
        .effect,
        Effect::SwitchTopic
    );

    let combined = gate.observe_all(&[
        SafetyObservation::SignificantSadness,
        SafetyObservation::RepeatedQuestioning {
            repeat_count: REPEATED_QUESTION_THRESHOLD,
        },
        SafetyObservation::ExplicitRefusal,
    ]);
    assert_eq!(combined.effect, Effect::Stop);
    assert_eq!(combined.signals.len(), 3);
    assert!(
        combined
            .signals
            .iter()
            .all(|signal| signal.severity >= RiskSeverity::Medium)
    );
}

#[test]
fn public_enums_have_stable_snake_case_serialization() {
    assert_eq!(
        serde_json::to_string(&Effect::RequireHumanApproval).unwrap(),
        "\"require_human_approval\""
    );
    assert_eq!(
        serde_json::to_string(&ReasonCode::RedactionProofMismatch).unwrap(),
        "\"redaction_proof_mismatch\""
    );
    assert_eq!(
        serde_json::to_string(&Role::ResearchReviewer).unwrap(),
        "\"research_reviewer\""
    );
}

#[test]
fn invalid_consent_versions_cannot_enter_through_deserialization() {
    assert!(serde_json::from_str::<hippo_policy::ConsentVersion>("0").is_err());
    assert!(serde_json::from_str::<hippo_policy::ConsentVersion>("-1").is_err());
    assert_eq!(
        serde_json::from_str::<hippo_policy::ConsentVersion>("1")
            .unwrap()
            .get(),
        1
    );
}

#[test]
fn decision_json_distinguishes_unavailable_from_real_consent_versions() {
    let base = serde_json::json!({
        "decision_id": "00000000-0000-0000-0000-000000000001",
        "effect": "deny",
        "reason_code": "consent_unavailable",
        "consent_version": null,
        "evaluated_at": "2026-07-26T00:00:00Z",
        "expires_at": "2026-07-26T00:00:00Z",
        "approval_id": null,
        "reviewer_principal_hash": null
    });
    let unavailable: PolicyDecision = serde_json::from_value(base.clone()).unwrap();
    assert_eq!(unavailable.consent_version, None);
    assert_eq!(
        serde_json::to_value(&unavailable).unwrap()["consent_version"],
        serde_json::Value::Null
    );

    let mut versioned = base;
    versioned["consent_version"] = serde_json::json!(7);
    let versioned: PolicyDecision = serde_json::from_value(versioned).unwrap();
    assert_eq!(
        versioned.consent_version,
        Some(hippo_policy::ConsentVersion::new(7).unwrap())
    );
    assert_eq!(
        serde_json::to_value(&versioned).unwrap()["consent_version"],
        serde_json::json!(7)
    );
}
