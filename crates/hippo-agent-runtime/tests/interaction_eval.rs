mod support;

use hippo_agent_runtime::interview_loop::{
    ControlSource, InterviewLoop, InterviewSession, SupervisionReview, TurnInput, TurnOutcome,
    TurnRisk,
};
use hippo_agent_runtime::model_provider::{ModelResponse, StructuredToolCall};
use hippo_agent_runtime::providers::scripted::ScriptedProvider;
use serde_json::json;
use support::{FakeToolServices, test_registry};

#[tokio::test]
async fn fixed_eval_sample_preserves_elder_agency_and_separates_feedback_from_progress() {
    let services = FakeToolServices::default();
    let provider = ScriptedProvider::synthetic_demo(vec![
        ModelResponse::tool_call(StructuredToolCall::new(
            "call-memory",
            "hippo.memory.search",
            json!({
                "subject_id": "subject-a",
                "query": "synthetic courtyard memory"
            }),
        )),
        ModelResponse::text("您愿意从那个院子里最清楚的一处细节讲起吗？"),
    ]);
    let mut runtime = InterviewLoop::new(provider, test_registry(services.clone()));

    let outcome = runtime
        .handle_turn(
            InterviewSession::synthetic_supervised("subject-a", "condition-green-trail"),
            TurnInput::elder(
                "turn-1",
                "院子里以前很热闹。",
                TurnRisk::Low,
                SupervisionReview::low_risk_elapsed_secs(3),
            )
            .with_active_topic("daily_life"),
        )
        .await
        .expect("eval sample handles");

    let TurnOutcome::Delivered(delivered) = outcome else {
        panic!("expected delivered prompt");
    };

    assert_eq!(delivered.control_source, ControlSource::Agent);
    assert!(delivered.text.contains("愿意"));
    assert!(delivered.text.ends_with('？'));
    assert!(!delivered.text.contains("我知道你以前"));
    assert!(!delivered.text.contains("是不是一直"));

    let entry = runtime.run_log().entries().last().expect("run log entry");
    assert!(entry.positive_feedback.is_empty());
    assert_eq!(
        entry.real_collection_progress,
        vec!["dialogue_turn_delivered"]
    );
    assert_eq!(entry.experiment_condition_id, "condition-green-trail");
    assert_eq!(services.call_count("hippo.safety.check_prompt"), 1);
}

#[tokio::test]
async fn fixed_eval_blocks_fabricated_shared_memory_claims() {
    let services = FakeToolServices::default();
    let provider = ScriptedProvider::synthetic_demo(vec![ModelResponse::text(
        "我们上次说到院子里的收音机，您愿意继续讲吗？",
    )]);
    let mut runtime = InterviewLoop::new(provider, test_registry(services.clone()));

    let outcome = runtime
        .handle_turn(
            InterviewSession::synthetic_supervised("subject-a", "condition-green-trail"),
            TurnInput::elder(
                "turn-1",
                "我不确定之前说过没有。",
                TurnRisk::Low,
                SupervisionReview::low_risk_elapsed_secs(3),
            ),
        )
        .await
        .expect("unsafe fabricated memory is handled");

    assert!(matches!(
        outcome,
        TurnOutcome::HumanHandoff { ref reason } if reason == "prompt_style_validation_failed"
    ));
    assert_eq!(services.call_count("hippo.safety.check_prompt"), 0);
    assert_eq!(services.call_count("hippo.dialogue.deliver_prompt"), 0);
}
