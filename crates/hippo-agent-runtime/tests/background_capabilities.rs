use hippo_agent_runtime::agent_definition::{AgentCapability, forbidden_background_tool_names};
use hippo_agent_runtime::memory_curator::{
    ApprovedL0Turn, L0ApprovalState, MemoryCurator, MemoryCuratorError,
};
use hippo_agent_runtime::research_copilot::ResearchCopilot;

#[test]
fn research_copilot_outputs_observations_only_and_cannot_deliver_prompts() {
    let copilot = ResearchCopilot::new();
    let capabilities = copilot.capabilities();

    assert!(capabilities.contains(&AgentCapability::InformationGapDraft));
    assert!(capabilities.contains(&AgentCapability::TranscriptDoubt));
    assert!(capabilities.contains(&AgentCapability::RevisitSuggestion));
    assert!(capabilities.contains(&AgentCapability::DecisionExplanation));
    assert!(!capabilities.contains(&AgentCapability::DialogueDelivery));

    let suggestions = copilot.revisit_suggestions("老人提到渔网，但没有讲具体织法。");
    assert_eq!(suggestions[0].kind, "revisit_suggestion");
    assert!(!suggestions[0].deliverable_to_elder);
}

#[test]
fn memory_curator_only_consumes_approved_l0_turns() {
    let curator = MemoryCurator::new();

    let draft = curator
        .draft_from_l0(ApprovedL0Turn {
            subject_id: "subject-a".to_string(),
            approved_turn_id: "l0-1".to_string(),
            text: "老人说小时候常去河边看潮水。".to_string(),
            approval_state: L0ApprovalState::Approved,
        })
        .expect("approved L0 produces draft");
    assert_eq!(draft.source_turn_id, "l0-1");
    assert!(!draft.deliverable_to_elder);

    let error = curator
        .draft_from_l0(ApprovedL0Turn {
            subject_id: "subject-a".to_string(),
            approved_turn_id: "l0-2".to_string(),
            text: "未复核原文。".to_string(),
            approval_state: L0ApprovalState::PendingReview,
        })
        .unwrap_err();
    assert_eq!(error, MemoryCuratorError::UnapprovedL0Turn);
}

#[test]
fn background_agents_are_not_granted_recording_export_retraction_or_destroy_tools() {
    for tool in forbidden_background_tool_names() {
        assert!(
            !ResearchCopilot::new().allowed_tool_names().contains(tool),
            "research copilot must not receive {tool}"
        );
        assert!(
            !MemoryCurator::new().allowed_tool_names().contains(tool),
            "memory curator must not receive {tool}"
        );
    }
}
