mod support;

use hippo_tools::{ToolContext, ToolError};
use support::{FakeServices, test_registry};

#[tokio::test]
async fn tool_rejects_subject_mismatch_before_service_call() {
    let services = FakeServices::default();
    let registry = test_registry(services.clone());

    let result = registry
        .call(
            ToolContext::approved_for("subject-a"),
            "hippo.memory.search",
            serde_json::json!({"subject_id":"subject-b","query":"织网"}),
        )
        .await;

    assert!(matches!(result, Err(ToolError::SubjectMismatch)));
    assert_eq!(services.memory_call_count(), 0);
    assert_eq!(services.failure_count(), 1);
}

#[tokio::test]
async fn write_tool_requires_idempotency_key() {
    let services = FakeServices::default();
    let result = test_registry(services.clone())
        .call(
            ToolContext::approved_for("subject-a"),
            "hippo.dialogue.deliver_prompt",
            serde_json::json!({"subject_id":"subject-a","text":"请继续"}),
        )
        .await;

    assert!(matches!(result, Err(ToolError::MissingIdempotencyKey)));
    assert_eq!(services.call_count("hippo.dialogue.deliver_prompt"), 0);
    assert_eq!(services.failure_count(), 1);
}

#[tokio::test]
async fn stale_policy_decision_is_rejected_before_service_call() {
    let services = FakeServices::default();
    let mut context = ToolContext::approved_for("subject-a");
    context.policy_decision_id.clear();

    let result = test_registry(services.clone())
        .call(
            context,
            "hippo.safety.check_prompt",
            serde_json::json!({"subject_id":"subject-a","text":"后来您是怎样判断潮水的？"}),
        )
        .await;

    assert!(matches!(
        result,
        Err(ToolError::InvalidAuthorizationContext)
    ));
    assert_eq!(services.call_count("hippo.safety.check_prompt"), 0);
    assert_eq!(services.failure_count(), 1);
}

#[tokio::test]
async fn repository_subject_mismatch_is_rejected_before_service_call() {
    let services = FakeServices::default();

    let result = test_registry(services.clone())
        .call(
            ToolContext::approved_for("subject-a"),
            "hippo.memory.capture_turn",
            serde_json::json!({
                "subject_id":"subject-a",
                "repository_subject_id":"subject-b",
                "approved_turn_id":"turn-1",
                "idempotency_key":"capture-1"
            }),
        )
        .await;

    assert!(matches!(result, Err(ToolError::SubjectMismatch)));
    assert_eq!(services.memory_call_count(), 0);
    assert_eq!(services.failure_count(), 1);
}
