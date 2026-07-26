use chrono::{DateTime, Utc};
use hippo_domain::{
    ActorType, ConsentError, DomainEvent, DomainEventError, DomainEventInput, DomainEventType,
};
use hippo_domain::{ConsentScope, ConsentState, SubjectId};
use serde_json::json;
use uuid::Uuid;

#[test]
fn subject_id_rejects_empty_values() {
    assert!(SubjectId::parse("").is_err());
}

#[test]
fn subject_id_preserves_the_task4_nonblank_utf8_contract() {
    for valid in [
        "subject007",
        "老人-01",
        "subject a",
        "a/b",
        "a\\b",
        ".",
        "..",
        "C:drive",
    ] {
        assert!(SubjectId::parse(valid).is_ok(), "{valid}");
    }
    assert!(SubjectId::parse("a".repeat(1024)).is_ok());
}

#[test]
fn withdrawn_consent_never_allows_memory_capture() {
    let state = ConsentState::Withdrawn;
    assert!(!state.allows(ConsentScope::LocalAgentUse));
}

#[test]
fn active_consent_requires_the_requested_scope() {
    let state = ConsentState::active([ConsentScope::AudioRecording]);
    assert!(state.allows(ConsentScope::AudioRecording));
    assert!(!state.allows(ConsentScope::ExternalModel));
}

#[test]
fn subject_id_rejects_whitespace_only_values() {
    assert_eq!(
        SubjectId::parse(" \t\r\n").unwrap_err(),
        "subject_id must not be empty"
    );
}

#[test]
fn subject_id_deserialization_enforces_the_same_invariants() {
    assert!(serde_json::from_str::<SubjectId>(r#""""#).is_err());
    assert!(serde_json::from_str::<SubjectId>(r#"" \t\r\n""#).is_err());

    let subject_id = SubjectId::parse("subject-007").unwrap();
    let encoded = serde_json::to_string(&subject_id).unwrap();
    let decoded: SubjectId = serde_json::from_str(&encoded).unwrap();
    assert_eq!(decoded, subject_id);
}

#[test]
fn consent_states_follow_the_forward_lifecycle() {
    let confirmed = ConsentState::Draft
        .transition_to(ConsentState::Confirmed)
        .unwrap();
    let active = confirmed
        .transition_to(ConsentState::active([
            ConsentScope::AudioRecording,
            ConsentScope::LocalAgentUse,
        ]))
        .unwrap();

    let paused = active.pause().unwrap();
    let resumed = paused.resume().unwrap();
    let reduced = resumed
        .reduce_scopes([ConsentScope::LocalAgentUse])
        .unwrap();
    assert!(reduced.allows(ConsentScope::LocalAgentUse));
    assert!(!reduced.allows(ConsentScope::AudioRecording));

    let completed = reduced.transition_to(ConsentState::Completed).unwrap();
    assert_eq!(completed, ConsentState::Completed);
    assert!(!completed.allows(ConsentScope::LocalAgentUse));
}

#[test]
fn scope_changes_never_grant_new_permissions() {
    let active = ConsentState::active([ConsentScope::AudioRecording]);

    assert!(matches!(
        active.transition_to(ConsentState::scope_reduced([ConsentScope::ExternalModel,])),
        Err(ConsentError::ScopeExpansion)
    ));
    assert!(matches!(
        active.reduce_scopes([ConsentScope::AudioRecording, ConsentScope::ExternalModel,]),
        Err(ConsentError::ScopeExpansion)
    ));
    assert!(active.allows(ConsentScope::AudioRecording));
}

#[test]
fn pause_and_resume_preserve_exact_scopes() {
    let active = ConsentState::active([ConsentScope::AudioRecording]);
    let paused = active.pause().unwrap();

    assert_eq!(paused.scopes(), active.scopes());
    assert!(!paused.allows(ConsentScope::AudioRecording));
    assert!(matches!(
        active.transition_to(ConsentState::Paused(
            [ConsentScope::ExternalModel].into_iter().collect()
        )),
        Err(ConsentError::ScopeExpansion)
    ));
    assert_eq!(paused.resume().unwrap(), active);
}

#[test]
fn paused_consent_scope_matrix_preserves_fail_closed_state() {
    let active = ConsentState::active([ConsentScope::AudioRecording, ConsentScope::LocalAgentUse]);
    let paused = active.pause().unwrap();
    let paused_snapshot = paused.clone();

    assert_eq!(paused.resume().unwrap(), active);
    assert_eq!(
        paused
            .transition_to(ConsentState::active([
                ConsentScope::AudioRecording,
                ConsentScope::LocalAgentUse,
            ]))
            .unwrap(),
        active
    );
    assert_eq!(
        paused
            .transition_to(ConsentState::active([ConsentScope::AudioRecording]))
            .unwrap_err(),
        ConsentError::ScopeMismatch
    );
    assert_eq!(
        paused
            .transition_to(ConsentState::active([ConsentScope::ExternalModel]))
            .unwrap_err(),
        ConsentError::ScopeExpansion
    );
    assert_eq!(
        paused
            .transition_to(ConsentState::active([
                ConsentScope::AudioRecording,
                ConsentScope::LocalAgentUse,
                ConsentScope::ExternalModel,
            ]))
            .unwrap_err(),
        ConsentError::ScopeExpansion
    );
    assert_eq!(paused, paused_snapshot);

    let reduced = paused
        .reduce_scopes([ConsentScope::AudioRecording])
        .unwrap();
    assert_eq!(
        reduced,
        ConsentState::Paused([ConsentScope::AudioRecording].into_iter().collect())
    );
    assert!(!reduced.allows(ConsentScope::AudioRecording));
    assert_eq!(
        reduced.resume().unwrap(),
        ConsentState::active([ConsentScope::AudioRecording])
    );

    assert_eq!(
        paused
            .reduce_scopes([ConsentScope::AudioRecording, ConsentScope::LocalAgentUse,])
            .unwrap_err(),
        ConsentError::ScopesNotReduced
    );
    assert_eq!(
        paused
            .reduce_scopes([ConsentScope::ExternalModel])
            .unwrap_err(),
        ConsentError::ScopeExpansion
    );
    assert_eq!(
        paused
            .reduce_scopes([
                ConsentScope::AudioRecording,
                ConsentScope::LocalAgentUse,
                ConsentScope::ExternalModel,
            ])
            .unwrap_err(),
        ConsentError::ScopeExpansion
    );
    assert_eq!(
        paused.reduce_scopes([]).unwrap_err(),
        ConsentError::EmptyScopes
    );
    assert_eq!(paused, paused_snapshot);

    assert_eq!(
        paused
            .transition_to(ConsentState::Paused(
                [ConsentScope::AudioRecording].into_iter().collect()
            ))
            .unwrap(),
        ConsentState::Paused([ConsentScope::AudioRecording].into_iter().collect())
    );
    assert!(matches!(
        paused.transition_to(ConsentState::scope_reduced([ConsentScope::AudioRecording,])),
        Err(ConsentError::InvalidTransition {
            from: "paused",
            to: "scope_reduced"
        })
    ));
    assert_eq!(paused, paused_snapshot);
}

#[test]
fn scope_reduction_must_be_a_strict_non_empty_subset() {
    let reduced =
        ConsentState::scope_reduced([ConsentScope::AudioRecording, ConsentScope::LocalAgentUse]);

    assert!(
        reduced
            .reduce_scopes([ConsentScope::AudioRecording])
            .is_ok()
    );
    assert!(matches!(
        reduced.reduce_scopes([]),
        Err(ConsentError::EmptyScopes)
    ));
    assert!(matches!(
        reduced.reduce_scopes([ConsentScope::AudioRecording, ConsentScope::LocalAgentUse,]),
        Err(ConsentError::ScopesNotReduced)
    ));
    assert!(matches!(
        reduced.reduce_scopes([ConsentScope::ExternalModel]),
        Err(ConsentError::ScopeExpansion)
    ));
}

#[test]
fn scope_reduced_consent_resumes_only_with_the_same_scopes() {
    let reduced = ConsentState::scope_reduced([ConsentScope::AudioRecording]);

    assert!(
        reduced
            .transition_to(ConsentState::active([ConsentScope::AudioRecording]))
            .is_ok()
    );
    assert!(matches!(
        reduced.transition_to(ConsentState::active([
            ConsentScope::AudioRecording,
            ConsentScope::ExternalModel,
        ])),
        Err(ConsentError::ScopeExpansion)
    ));
}

#[test]
fn completed_consent_can_still_be_withdrawn() {
    assert_eq!(
        ConsentState::Completed
            .transition_to(ConsentState::Withdrawn)
            .unwrap(),
        ConsentState::Withdrawn
    );
}

#[test]
fn terminal_and_pre_activation_states_reject_invalid_transitions() {
    let cases = [
        (
            ConsentState::Draft,
            ConsentState::active([ConsentScope::AudioRecording]),
        ),
        (ConsentState::Draft, ConsentState::Completed),
        (ConsentState::Confirmed, ConsentState::Draft),
        (ConsentState::Confirmed, ConsentState::Completed),
        (ConsentState::Completed, ConsentState::Confirmed),
        (
            ConsentState::Completed,
            ConsentState::active([ConsentScope::AudioRecording]),
        ),
        (ConsentState::Withdrawn, ConsentState::Draft),
        (
            ConsentState::Withdrawn,
            ConsentState::active([ConsentScope::AudioRecording]),
        ),
        (ConsentState::Withdrawn, ConsentState::Withdrawn),
    ];

    for (current, candidate) in cases {
        assert!(current.transition_to(candidate).is_err());
    }
}

#[test]
fn all_non_usable_consent_states_fail_closed() {
    for state in [
        ConsentState::Draft,
        ConsentState::Confirmed,
        ConsentState::Paused([ConsentScope::LocalAgentUse].into_iter().collect()),
        ConsentState::Completed,
        ConsentState::Withdrawn,
    ] {
        assert!(!state.allows(ConsentScope::LocalAgentUse));
    }
}

#[test]
fn consent_can_be_withdrawn_but_never_reactivated() {
    let withdrawn = ConsentState::active([ConsentScope::LocalAgentUse])
        .transition_to(ConsentState::Withdrawn)
        .unwrap();

    assert_eq!(withdrawn, ConsentState::Withdrawn);
    assert!(matches!(
        withdrawn.transition_to(ConsentState::active([ConsentScope::LocalAgentUse])),
        Err(ConsentError::InvalidTransition {
            from: "withdrawn",
            to: "active"
        })
    ));
}

#[test]
fn scoped_consent_states_deduplicate_scopes() {
    let active = ConsentState::active([
        ConsentScope::AudioRecording,
        ConsentScope::AudioRecording,
        ConsentScope::LocalAgentUse,
    ]);
    assert_eq!(active.scopes().unwrap().len(), 2);

    let reduced =
        ConsentState::scope_reduced([ConsentScope::ResearchUse, ConsentScope::ResearchUse]);
    assert_eq!(reduced.scopes().unwrap().len(), 1);
}

#[test]
fn domain_event_round_trips_all_envelope_fields() {
    let input = DomainEventInput {
        event_id: Uuid::parse_str("e5a2f6d4-55a1-4617-8e53-77f90bca7c31").unwrap(),
        event_type: DomainEventType::ConsentScopeReduced,
        subject_id: SubjectId::parse("subject-007").unwrap(),
        session_id: Uuid::parse_str("402d8460-1053-4382-91ac-564451519a78").unwrap(),
        occurred_at: "2026-07-26T08:30:00Z".parse::<DateTime<Utc>>().unwrap(),
        actor_type: ActorType::Caregiver,
        actor_id: "caregiver-019".to_owned(),
        request_id: Uuid::parse_str("9e365d81-b294-41b6-bd32-a42ddd77c7b7").unwrap(),
        payload: json!({
            "scopes": ["local_agent_use", "research_use"],
            "reason": "participant request"
        }),
    };
    let event = DomainEvent::new(input.clone()).unwrap();

    let encoded = serde_json::to_value(&event).unwrap();
    assert_eq!(encoded["event_type"], "consent_scope_reduced");
    assert_eq!(encoded["actor_type"], "caregiver");
    assert_eq!(encoded["event_id"], event.event_id().to_string());
    assert_eq!(encoded["subject_id"], "subject-007");
    assert_eq!(encoded["session_id"], event.session_id().to_string());
    assert_eq!(encoded["occurred_at"], "2026-07-26T08:30:00Z");
    assert_eq!(encoded["actor_id"], "caregiver-019");
    assert_eq!(encoded["request_id"], event.request_id().to_string());
    assert_eq!(&encoded["payload"], event.payload());

    assert_eq!(event.event_id(), input.event_id);
    assert_eq!(event.event_type(), input.event_type);
    assert_eq!(event.subject_id(), &input.subject_id);
    assert_eq!(event.session_id(), input.session_id);
    assert_eq!(event.occurred_at(), &input.occurred_at);
    assert_eq!(event.actor_type(), input.actor_type);
    assert_eq!(event.actor_id(), input.actor_id);
    assert_eq!(event.request_id(), input.request_id);
    assert_eq!(event.payload(), &input.payload);

    let decoded: DomainEvent = serde_json::from_value(encoded).unwrap();
    assert_eq!(decoded, event);
}

fn valid_domain_event_input() -> DomainEventInput {
    DomainEventInput {
        event_id: Uuid::parse_str("e5a2f6d4-55a1-4617-8e53-77f90bca7c31").unwrap(),
        event_type: DomainEventType::ConsentScopeReduced,
        subject_id: SubjectId::parse("subject-007").unwrap(),
        session_id: Uuid::parse_str("402d8460-1053-4382-91ac-564451519a78").unwrap(),
        occurred_at: "2026-07-26T08:30:00Z".parse::<DateTime<Utc>>().unwrap(),
        actor_type: ActorType::Caregiver,
        actor_id: "caregiver-019".to_owned(),
        request_id: Uuid::parse_str("9e365d81-b294-41b6-bd32-a42ddd77c7b7").unwrap(),
        payload: json!({ "scopes": ["local_agent_use"] }),
    }
}

#[test]
fn domain_event_constructor_rejects_nil_ids() {
    let mut input = valid_domain_event_input();
    input.event_id = Uuid::nil();
    assert_eq!(
        DomainEvent::new(input).unwrap_err(),
        DomainEventError::NilEventId
    );

    let mut input = valid_domain_event_input();
    input.session_id = Uuid::nil();
    assert_eq!(
        DomainEvent::new(input).unwrap_err(),
        DomainEventError::NilSessionId
    );

    let mut input = valid_domain_event_input();
    input.request_id = Uuid::nil();
    assert_eq!(
        DomainEvent::new(input).unwrap_err(),
        DomainEventError::NilRequestId
    );
}

#[test]
fn domain_event_constructor_validates_actor_identity() {
    let mut blank = valid_domain_event_input();
    blank.actor_id = " \t\r\n".to_owned();
    assert_eq!(
        DomainEvent::new(blank).unwrap_err(),
        DomainEventError::EmptyActorId
    );

    let mut mismatch = valid_domain_event_input();
    mismatch.actor_type = ActorType::Subject;
    mismatch.actor_id = "different-subject".to_owned();
    assert_eq!(
        DomainEvent::new(mismatch).unwrap_err(),
        DomainEventError::SubjectActorMismatch
    );
}

#[test]
fn domain_event_constructor_validates_payload_shape() {
    let mut not_object = valid_domain_event_input();
    not_object.payload = json!([]);
    assert_eq!(
        DomainEvent::new(not_object).unwrap_err(),
        DomainEventError::PayloadMustBeObject
    );

    let mut missing = valid_domain_event_input();
    missing.payload.as_object_mut().unwrap().remove("scopes");
    assert_eq!(
        DomainEvent::new(missing).unwrap_err(),
        DomainEventError::MissingConsentScopes
    );

    let mut empty = valid_domain_event_input();
    empty.payload["scopes"] = json!([]);
    assert_eq!(
        DomainEvent::new(empty).unwrap_err(),
        DomainEventError::EmptyConsentScopes
    );

    let mut not_array = valid_domain_event_input();
    not_array.payload["scopes"] = json!("audio_recording");
    assert_eq!(
        DomainEvent::new(not_array).unwrap_err(),
        DomainEventError::ConsentScopesMustBeArray
    );

    let mut invalid = valid_domain_event_input();
    invalid.payload["scopes"] = json!(["not_a_scope"]);
    assert_eq!(
        DomainEvent::new(invalid).unwrap_err(),
        DomainEventError::InvalidConsentScope
    );
}

fn valid_domain_event_json() -> serde_json::Value {
    json!({
        "event_id": "e5a2f6d4-55a1-4617-8e53-77f90bca7c31",
        "event_type": "consent_scope_reduced",
        "subject_id": "subject-007",
        "session_id": "402d8460-1053-4382-91ac-564451519a78",
        "occurred_at": "2026-07-26T08:30:00Z",
        "actor_type": "caregiver",
        "actor_id": "caregiver-019",
        "request_id": "9e365d81-b294-41b6-bd32-a42ddd77c7b7",
        "payload": { "scopes": ["local_agent_use"] }
    })
}

#[test]
fn domain_event_deserialization_rejects_nil_ids() {
    for field in ["event_id", "session_id", "request_id"] {
        let mut encoded = valid_domain_event_json();
        encoded[field] = json!(Uuid::nil());
        assert!(serde_json::from_value::<DomainEvent>(encoded).is_err());
    }
}

#[test]
fn domain_event_deserialization_rejects_invalid_actor_identity() {
    let mut blank_actor = valid_domain_event_json();
    blank_actor["actor_id"] = json!(" \t\r\n");
    assert!(serde_json::from_value::<DomainEvent>(blank_actor).is_err());

    let mut mismatched_subject = valid_domain_event_json();
    mismatched_subject["actor_type"] = json!("subject");
    mismatched_subject["actor_id"] = json!("different-subject");
    assert!(serde_json::from_value::<DomainEvent>(mismatched_subject).is_err());
}

#[test]
fn domain_event_deserialization_requires_an_object_payload() {
    let mut encoded = valid_domain_event_json();
    encoded["payload"] = json!(["not", "an", "object"]);
    assert!(serde_json::from_value::<DomainEvent>(encoded).is_err());
}

#[test]
fn scope_reduced_event_deserialization_requires_valid_non_empty_scopes() {
    let mut missing = valid_domain_event_json();
    missing["payload"].as_object_mut().unwrap().remove("scopes");
    assert!(serde_json::from_value::<DomainEvent>(missing).is_err());

    let mut empty = valid_domain_event_json();
    empty["payload"]["scopes"] = json!([]);
    assert!(serde_json::from_value::<DomainEvent>(empty).is_err());

    let mut not_an_array = valid_domain_event_json();
    not_an_array["payload"]["scopes"] = json!("audio_recording");
    assert!(serde_json::from_value::<DomainEvent>(not_an_array).is_err());

    let mut invalid_scope = valid_domain_event_json();
    invalid_scope["payload"]["scopes"] = json!(["not_a_scope"]);
    assert!(serde_json::from_value::<DomainEvent>(invalid_scope).is_err());
}
