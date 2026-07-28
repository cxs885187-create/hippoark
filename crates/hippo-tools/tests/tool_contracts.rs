mod support;

use std::collections::BTreeSet;

use hippo_tools::{
    ToolContext, ToolError, ToolKind, ToolResult, V1_INTERVIEW_TOOL_NAMES, registry,
};
use support::{FakeServices, test_registry};

#[test]
fn v1_registry_exposes_only_interview_conductor_tools() {
    let registry = registry::v1_interview_registry(FakeServices::default());
    let names = registry.tool_names().collect::<BTreeSet<_>>();

    assert_eq!(
        names,
        V1_INTERVIEW_TOOL_NAMES
            .iter()
            .copied()
            .collect::<BTreeSet<_>>()
    );

    for forbidden in [
        "hippo.export.create_bundle",
        "hippo.subject.destroy",
        "hippo.memory.retract",
        "hippo.memory.rebuild",
        "hippo.recording.start",
        "hippo.recording.stop",
    ] {
        assert!(
            !names.contains(forbidden),
            "{forbidden} must not be exposed to Interview Conductor"
        );
    }
}

#[test]
fn mutating_tools_are_marked_idempotent_write_tools() {
    let registry = registry::v1_interview_registry(FakeServices::default());

    for name in [
        "hippo.dialogue.deliver_prompt",
        "hippo.dialogue.switch_topic",
        "hippo.dialogue.pause",
        "hippo.dialogue.handoff",
        "hippo.memory.capture_turn",
        "hippo.memory.mark_conflict",
        "hippo.memory.consolidate_session",
    ] {
        let spec = registry.get(name).expect("registered write tool");
        assert_eq!(spec.kind, ToolKind::Write);
        assert!(spec.requires_idempotency_key);
    }
}

#[tokio::test]
async fn successful_call_returns_unified_result_protocol() {
    let result = test_registry(FakeServices::default())
        .call(
            ToolContext::approved_for("subject-a"),
            "hippo.safety.check_prompt",
            serde_json::json!({"subject_id":"subject-a","text":"后来您是怎样判断潮水的？"}),
        )
        .await
        .expect("tool call succeeds");

    assert!(result.ok);
    assert_eq!(result.result_code, "ok");
    assert_eq!(result.data["subject_id"], "subject-a");
    assert!(result.audit_event_id.starts_with("audit-success-"));
    assert!(!result.retryable);
    assert!(!result.human_action_required);

    let json = serde_json::to_value(&result).expect("serialize tool result");
    for key in [
        "ok",
        "result_code",
        "data",
        "audit_event_id",
        "retryable",
        "human_action_required",
    ] {
        assert!(json.get(key).is_some(), "missing result protocol key {key}");
    }
}

#[tokio::test]
async fn rejected_call_can_be_rendered_as_sanitized_model_result() {
    let error = test_registry(FakeServices::default())
        .call(
            ToolContext::approved_for("subject-a"),
            "hippo.dialogue.deliver_prompt",
            serde_json::json!({"subject_id":"subject-a","text":"请继续"}),
        )
        .await
        .unwrap_err();

    let result = ToolResult::from_error("audit-1", error);
    assert!(!result.ok);
    assert_eq!(result.result_code, "missing_idempotency_key");
    assert_eq!(result.data, serde_json::json!({}));
    assert!(!result.retryable);
    assert!(result.human_action_required);

    let serialized = serde_json::to_string(&result).expect("serialize");
    assert!(!serialized.contains("subject-a"));
    assert!(!serialized.contains("请继续"));
}

#[tokio::test]
async fn unknown_tool_is_rejected() {
    let result = test_registry(FakeServices::default())
        .call(
            ToolContext::approved_for("subject-a"),
            "hippo.memory.rebuild",
            serde_json::json!({"subject_id":"subject-a"}),
        )
        .await;

    assert!(matches!(result, Err(ToolError::UnknownTool)));
}
