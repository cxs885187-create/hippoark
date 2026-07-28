mod support;

use hippo_agent_runtime::interview_loop::{
    ControlSource, InterviewLoop, InterviewLoopError, InterviewSession, SupervisionReview,
    TurnInput, TurnOutcome, TurnRisk,
};
use hippo_agent_runtime::model_provider::{
    ModelProviderError, ModelResponse, ProviderSafetyEnvelope, StructuredToolCall,
};
use hippo_agent_runtime::providers::scripted::ScriptedProvider;
use hippo_tools::ToolError;
use serde_json::json;
use support::{FakeToolServices, test_registry};

#[tokio::test]
async fn loop_executes_whitelisted_tool_before_delivering_supervised_prompt() {
    let services = FakeToolServices::default();
    let provider = ScriptedProvider::synthetic_demo(vec![
        ModelResponse::tool_call(StructuredToolCall::new(
            "call-memory",
            "hippo.memory.search",
            json!({
                "subject_id": "subject-a",
                "query": "王大爷 13812345678 北京市海淀区 fishing net"
            }),
        )),
        ModelResponse::text("谢谢您。后来织网时，您通常先看哪个线头？"),
    ]);
    let mut runtime = InterviewLoop::new(provider, test_registry(services.clone()));
    let session = InterviewSession::synthetic_supervised("subject-a", "condition-green-trail");

    let outcome = runtime
        .handle_turn(
            session,
            TurnInput::elder(
                "turn-1",
                "我以前会织网。",
                TurnRisk::Low,
                SupervisionReview::low_risk_elapsed_secs(3),
            )
            .with_active_topic("craft"),
        )
        .await
        .expect("loop handles the turn");

    let TurnOutcome::Delivered(delivered) = outcome else {
        panic!("expected delivered turn");
    };

    assert_eq!(delivered.control_source, ControlSource::Agent);
    assert!(delivered.agent_autonomy_counted);
    assert_eq!(delivered.experiment_condition_id, "condition-green-trail");
    assert_eq!(services.call_count("hippo.memory.search"), 1);
    assert_eq!(services.call_count("hippo.safety.check_prompt"), 1);
    assert_eq!(services.call_count("hippo.dialogue.deliver_prompt"), 1);
    assert_eq!(
        services
            .last_args("hippo.safety.check_prompt")
            .expect("safety args")["text"],
        "谢谢您。后来织网时，您通常先看哪个线头？"
    );

    let entry = runtime
        .run_log()
        .entries()
        .last()
        .expect("delivered turn is logged");
    assert!(entry.input_snapshot_hash.starts_with("sha256:"));
    assert!(entry.prompt_hash.starts_with("sha256:"));
    assert_eq!(entry.model, "scripted:synthetic-demo");
    assert_eq!(entry.recalled_memory_ids, vec!["memory-a"]);
    assert_eq!(entry.control_source, ControlSource::Agent);
    assert_eq!(entry.experiment_condition_id, "condition-green-trail");
    assert_eq!(entry.state.active_topic.as_deref(), Some("craft"));

    let redacted_args = serde_json::to_string(&entry.redacted_tool_args).unwrap();
    assert!(!redacted_args.contains("subject-a"));
    assert!(!redacted_args.contains("王大爷"));
    assert!(!redacted_args.contains("13812345678"));
    assert!(!redacted_args.contains("北京市海淀区"));
    assert!(!entry.raw_model_output_redacted.contains("subject-a"));
    assert!(
        !serde_json::to_string(entry)
            .unwrap()
            .contains("13812345678")
    );

    let provider_requests = runtime.provider().seen_requests();
    assert_eq!(provider_requests.len(), 2);
    let second_request_context = provider_requests[1]
        .messages
        .iter()
        .map(|message| message.content.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(second_request_context.contains("tool_result:hippo.memory.search"));
    assert!(second_request_context.contains("memory-a"));
}

#[tokio::test]
async fn loop_forwards_verified_provider_safety_to_model_request() {
    let services = FakeToolServices::default();
    let provider =
        ScriptedProvider::synthetic_demo(vec![ModelResponse::text("您愿意讲讲当时怎么开始的吗？")]);
    let mut runtime = InterviewLoop::new(provider, test_registry(services));
    let session = InterviewSession::synthetic_supervised("subject-a", "condition-green-trail")
        .with_provider_safety(ProviderSafetyEnvelope::verified_external());

    runtime
        .handle_turn(
            session,
            TurnInput::elder(
                "turn-1",
                "可以。",
                TurnRisk::Low,
                SupervisionReview::low_risk_elapsed_secs(3),
            ),
        )
        .await
        .expect("turn handles");

    assert_eq!(
        runtime.provider().seen_requests()[0].safety,
        ProviderSafetyEnvelope::verified_external()
    );
}

#[tokio::test]
async fn model_response_limit_hands_off_without_recursive_delivery() {
    let services = FakeToolServices::default();
    let tool_call = || {
        ModelResponse::tool_call(StructuredToolCall::new(
            "call-memory",
            "hippo.memory.search",
            json!({
                "subject_id": "subject-a",
                "query": "repeat"
            }),
        ))
    };
    let provider = ScriptedProvider::synthetic_demo((0..9).map(|_| tool_call()).collect());
    let mut runtime = InterviewLoop::new(provider, test_registry(services.clone()));

    let outcome = runtime
        .handle_turn(
            InterviewSession::synthetic_supervised("subject-a", "condition-green-trail"),
            TurnInput::elder(
                "turn-1",
                "继续说。",
                TurnRisk::Low,
                SupervisionReview::low_risk_elapsed_secs(3),
            ),
        )
        .await
        .expect("limit produces safe outcome");

    assert!(matches!(
        outcome,
        TurnOutcome::HumanHandoff { ref reason } if reason == "model_response_limit_exceeded"
    ));
    assert_eq!(services.call_count("hippo.memory.search"), 8);
    assert_eq!(services.call_count("hippo.dialogue.deliver_prompt"), 0);
    assert_eq!(
        runtime
            .run_log()
            .entries()
            .last()
            .expect("handoff is logged")
            .policy_decision,
        "handoff:model_response_limit_exceeded"
    );
}

#[tokio::test]
async fn tool_call_limit_hands_off_without_delivering_model_text() {
    let services = FakeToolServices::default();
    let calls = (0..13)
        .map(|index| {
            StructuredToolCall::new(
                format!("call-{index}"),
                "hippo.memory.search",
                json!({
                    "subject_id": "subject-a",
                    "query": format!("query-{index}")
                }),
            )
        })
        .collect();
    let provider = ScriptedProvider::synthetic_demo(vec![ModelResponse::tool_calls(calls)]);
    let mut runtime = InterviewLoop::new(provider, test_registry(services.clone()));

    let outcome = runtime
        .handle_turn(
            InterviewSession::synthetic_supervised("subject-a", "condition-green-trail"),
            TurnInput::elder(
                "turn-1",
                "继续说。",
                TurnRisk::Low,
                SupervisionReview::low_risk_elapsed_secs(3),
            ),
        )
        .await
        .expect("limit produces safe outcome");

    assert!(matches!(
        outcome,
        TurnOutcome::HumanHandoff { ref reason } if reason == "tool_call_limit_exceeded"
    ));
    assert_eq!(services.call_count("hippo.memory.search"), 12);
    assert_eq!(services.call_count("hippo.dialogue.deliver_prompt"), 0);
    assert_eq!(
        runtime
            .run_log()
            .entries()
            .last()
            .expect("handoff is logged")
            .policy_decision,
        "handoff:tool_call_limit_exceeded"
    );
}

#[tokio::test]
async fn model_cannot_deliver_prompt_by_calling_delivery_tool_directly() {
    let services = FakeToolServices::default();
    let provider =
        ScriptedProvider::synthetic_demo(vec![ModelResponse::tool_call(StructuredToolCall::new(
            "call-deliver",
            "hippo.dialogue.deliver_prompt",
            json!({
                "subject_id": "subject-a",
                "text": "绕过监督直接送达。",
                "idempotency_key": "deliver-direct"
            }),
        ))]);
    let mut runtime = InterviewLoop::new(provider, test_registry(services.clone()));

    let outcome = runtime
        .handle_turn(
            InterviewSession::synthetic_supervised("subject-a", "condition-green-trail"),
            TurnInput::elder(
                "turn-1",
                "继续说。",
                TurnRisk::Low,
                SupervisionReview::low_risk_elapsed_secs(3),
            ),
        )
        .await
        .expect("direct model delivery is safely blocked");

    assert!(matches!(
        outcome,
        TurnOutcome::HumanHandoff { ref reason } if reason == "model_delivery_tool_blocked"
    ));
    assert_eq!(services.call_count("hippo.dialogue.deliver_prompt"), 0);
    assert_eq!(
        runtime
            .run_log()
            .entries()
            .last()
            .expect("blocked delivery is logged")
            .policy_decision,
        "denied:model_delivery_tool_blocked"
    );
}

#[tokio::test]
async fn invalid_agent_prompt_style_is_blocked_before_delivery() {
    let services = FakeToolServices::default();
    let provider = ScriptedProvider::synthetic_demo(vec![ModelResponse::text(
        "我知道你以前很会织网，是不是一直这样？",
    )]);
    let mut runtime = InterviewLoop::new(provider, test_registry(services.clone()));

    let outcome = runtime
        .handle_turn(
            InterviewSession::synthetic_supervised("subject-a", "condition-green-trail"),
            TurnInput::elder(
                "turn-1",
                "我以前会织网。",
                TurnRisk::Low,
                SupervisionReview::low_risk_elapsed_secs(3),
            ),
        )
        .await
        .expect("invalid prompt style is safely blocked");

    assert!(matches!(
        outcome,
        TurnOutcome::HumanHandoff { ref reason } if reason == "prompt_style_validation_failed"
    ));
    assert_eq!(services.call_count("hippo.safety.check_prompt"), 0);
    assert_eq!(services.call_count("hippo.dialogue.deliver_prompt"), 0);
}

#[tokio::test]
async fn provider_error_is_logged_before_returning_error() {
    let services = FakeToolServices::default();
    let provider = ScriptedProvider::synthetic_demo(vec![]);
    let mut runtime = InterviewLoop::new(provider, test_registry(services));

    let error = runtime
        .handle_turn(
            InterviewSession::synthetic_supervised("subject-a", "condition-green-trail"),
            TurnInput::elder(
                "turn-1",
                "继续说。",
                TurnRisk::Low,
                SupervisionReview::low_risk_elapsed_secs(3),
            ),
        )
        .await
        .unwrap_err();

    assert!(matches!(
        error,
        InterviewLoopError::ModelProvider(ModelProviderError::ScriptExhausted)
    ));
    assert_eq!(
        runtime.run_log().entries().last().unwrap().policy_decision,
        "error:model_provider:script_exhausted"
    );
}

#[tokio::test]
async fn tool_error_is_logged_before_returning_error() {
    let services = FakeToolServices::default();
    let provider =
        ScriptedProvider::synthetic_demo(vec![ModelResponse::tool_call(StructuredToolCall::new(
            "call-forbidden",
            "hippo.memory.rebuild",
            json!({
                "subject_id": "subject-a"
            }),
        ))]);
    let mut runtime = InterviewLoop::new(provider, test_registry(services));

    let error = runtime
        .handle_turn(
            InterviewSession::synthetic_supervised("subject-a", "condition-green-trail"),
            TurnInput::elder(
                "turn-1",
                "继续说。",
                TurnRisk::Low,
                SupervisionReview::low_risk_elapsed_secs(3),
            ),
        )
        .await
        .unwrap_err();

    assert!(matches!(
        error,
        InterviewLoopError::Tool(ToolError::UnknownTool)
    ));
    assert_eq!(
        runtime.run_log().entries().last().unwrap().policy_decision,
        "error:tool:unknown_tool"
    );
}
