mod support;

use std::time::Duration;

use hippo_agent_runtime::interview_loop::{
    ControlSource, HumanControlMode, InterviewLoop, InterviewSession, SupervisionReview, TurnInput,
    TurnOutcome, TurnRisk,
};
use hippo_agent_runtime::model_provider::ModelResponse;
use hippo_agent_runtime::providers::scripted::ScriptedProvider;
use support::{FakeToolServices, test_registry};

#[test]
fn v1_default_mode_is_supervised_not_autonomous_limited() {
    assert_eq!(HumanControlMode::default(), HumanControlMode::Supervised);
    assert_ne!(
        HumanControlMode::default(),
        HumanControlMode::AutonomousLimited
    );
}

#[tokio::test]
async fn manual_mode_delivers_researcher_speech_without_agent_autonomy() {
    let services = FakeToolServices::default();
    let provider = ScriptedProvider::synthetic_demo(vec![ModelResponse::text(
        "this model response must not be consumed",
    )]);
    let mut runtime = InterviewLoop::new(provider, test_registry(services.clone()));
    let session = InterviewSession::synthetic("subject-a", "condition-manual")
        .with_control_mode(HumanControlMode::Manual);

    let outcome = runtime
        .handle_turn(
            session,
            TurnInput::researcher_prompt("turn-1", "我想请您慢慢讲讲这件事。"),
        )
        .await
        .expect("manual turn is delivered");

    let TurnOutcome::Delivered(delivered) = outcome else {
        panic!("expected manual delivery");
    };

    assert_eq!(delivered.text, "我想请您慢慢讲讲这件事。");
    assert_eq!(delivered.control_source, ControlSource::Researcher);
    assert!(!delivered.agent_autonomy_counted);
    assert_eq!(runtime.provider_call_count(), 0);
    assert_eq!(services.call_count("hippo.dialogue.deliver_prompt"), 1);
}

#[tokio::test]
async fn supervised_low_risk_prompt_requires_three_second_block_window() {
    let services = FakeToolServices::default();
    let provider =
        ScriptedProvider::synthetic_demo(vec![ModelResponse::text("您愿意讲讲当时怎么开始的吗？")]);
    let mut runtime = InterviewLoop::new(provider, test_registry(services.clone()));

    let outcome = runtime
        .handle_turn(
            InterviewSession::synthetic_supervised("subject-a", "condition-green-trail"),
            TurnInput::elder(
                "turn-1",
                "可以。",
                TurnRisk::Low,
                SupervisionReview::block_window_elapsed(Duration::from_secs(2)),
            ),
        )
        .await
        .expect("low risk waits for review window");

    assert!(matches!(
        outcome,
        TurnOutcome::AwaitingResearcher { ref reason } if reason == "low_risk_block_window_active"
    ));
    assert_eq!(services.call_count("hippo.dialogue.deliver_prompt"), 0);
}

#[tokio::test]
async fn supervised_medium_and_high_risk_prompts_require_explicit_approval() {
    for risk in [TurnRisk::Medium, TurnRisk::High] {
        let services = FakeToolServices::default();
        let provider = ScriptedProvider::synthetic_demo(vec![ModelResponse::text(
            "这部分可能有点敏感，您愿意继续吗？",
        )]);
        let mut runtime = InterviewLoop::new(provider, test_registry(services.clone()));

        let outcome = runtime
            .handle_turn(
                InterviewSession::synthetic_supervised("subject-a", "condition-green-trail"),
                TurnInput::elder(
                    "turn-1",
                    "以前有些难受的事。",
                    risk,
                    SupervisionReview::low_risk_elapsed_secs(3),
                ),
            )
            .await
            .expect("medium/high risk waits for approval");

        assert!(matches!(
            outcome,
            TurnOutcome::AwaitingResearcher { ref reason } if reason == "explicit_approval_required"
        ));
        assert_eq!(services.call_count("hippo.dialogue.deliver_prompt"), 0);
    }
}

#[tokio::test]
async fn autonomous_limited_only_allows_low_risk_protocol_topics() {
    let services = FakeToolServices::default();
    let provider =
        ScriptedProvider::synthetic_demo(vec![ModelResponse::text("您愿意从家常饭菜讲起吗？")]);
    let mut runtime = InterviewLoop::new(provider, test_registry(services.clone()));
    let session = InterviewSession::synthetic("subject-a", "condition-autonomous")
        .with_control_mode(HumanControlMode::AutonomousLimited);

    let outcome = runtime
        .handle_turn(
            session,
            TurnInput::elder(
                "turn-1",
                "可以。",
                TurnRisk::Low,
                SupervisionReview::explicitly_approved("researcher-a"),
            )
            .with_active_topic("unapproved-topic"),
        )
        .await
        .expect("unsafe autonomous topic hands off");

    assert!(matches!(
        outcome,
        TurnOutcome::HumanHandoff { ref reason } if reason == "autonomous_topic_not_protocol_approved"
    ));
    assert_eq!(runtime.provider_call_count(), 0);
    assert_eq!(services.call_count("hippo.dialogue.deliver_prompt"), 0);
}
