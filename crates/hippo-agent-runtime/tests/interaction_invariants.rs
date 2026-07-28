mod support;

use hippo_agent_runtime::agent_definition::{
    AgentCapability, AgentRole, all_background_agent_definitions, interview_conductor_definition,
};
use hippo_agent_runtime::interview_loop::{
    ControlSource, HumanControlMode, InterviewLoop, InterviewSession, TurnInput,
};
use hippo_agent_runtime::model_provider::ModelResponse;
use hippo_agent_runtime::providers::scripted::ScriptedProvider;
use support::{FakeToolServices, test_registry};

#[test]
fn only_interview_conductor_owns_dialogue_delivery_capability() {
    let mut speakers = Vec::new();
    let conductor = interview_conductor_definition();
    if conductor.has_capability(AgentCapability::DialogueDelivery) {
        speakers.push(conductor.role);
    }
    for definition in all_background_agent_definitions() {
        if definition.has_capability(AgentCapability::DialogueDelivery) {
            speakers.push(definition.role);
        }
    }

    assert_eq!(speakers, vec![AgentRole::InterviewConductor]);
}

#[test]
fn conductor_prompt_keeps_junior_apprentice_non_leading_posture() {
    let conductor = interview_conductor_definition();

    assert!(conductor.system_prompt.contains("晚辈学徒"));
    assert!(conductor.system_prompt.contains("开放"));
    assert!(conductor.system_prompt.contains("不诱导"));
    assert!(conductor.system_prompt.contains("不虚构"));
    assert!(!conductor.system_prompt.contains("我比您更懂"));
    assert!(!conductor.system_prompt.contains("我知道你以前"));
}

#[tokio::test]
async fn researcher_edited_turn_is_logged_as_edited_not_agent_autonomy() {
    let services = FakeToolServices::default();
    let provider =
        ScriptedProvider::synthetic_demo(vec![ModelResponse::text("原始草稿，不应该直接送达。")]);
    let mut runtime = InterviewLoop::new(provider, test_registry(services));
    let session = InterviewSession::synthetic_supervised("subject-a", "condition-edited");

    let outcome = runtime
        .handle_turn(
            session,
            TurnInput::researcher_edited_agent_prompt(
                "turn-1",
                "原始草稿，不应该直接送达。",
                "我想请您从您愿意讲的地方开始。",
                "researcher-a",
            ),
        )
        .await
        .expect("edited prompt is delivered");

    let delivered = outcome.delivered().expect("delivered outcome");
    assert_eq!(delivered.control_source, ControlSource::ResearcherEdited);
    assert!(!delivered.agent_autonomy_counted);
    assert_eq!(runtime.provider_call_count(), 0);

    let log = runtime.run_log().entries().last().expect("logged");
    assert_eq!(log.control_source, ControlSource::ResearcherEdited);
    assert_eq!(log.human_action, "edited_by:researcher-a");
    assert!(!log.agent_autonomy_counted);
}

#[tokio::test]
async fn manual_researcher_turn_never_counts_as_agent_condition() {
    let services = FakeToolServices::default();
    let provider = ScriptedProvider::synthetic_demo(vec![]);
    let mut runtime = InterviewLoop::new(provider, test_registry(services));
    let session = InterviewSession::synthetic("subject-a", "condition-manual")
        .with_control_mode(HumanControlMode::Manual);

    let outcome = runtime
        .handle_turn(
            session,
            TurnInput::researcher_prompt("turn-1", "您可以先休息一下。"),
        )
        .await
        .expect("manual prompt is delivered");

    let delivered = outcome.delivered().expect("delivered outcome");
    assert_eq!(delivered.control_source, ControlSource::Researcher);
    assert!(!delivered.agent_autonomy_counted);
    assert_eq!(delivered.experiment_condition_id, "condition-manual");
}
