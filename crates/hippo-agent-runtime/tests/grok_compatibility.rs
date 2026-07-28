use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use hippo_agent_runtime::chat_state::{InterviewChatState, SpeakerRole};
use hippo_agent_runtime::grok_adapter::{
    GROK_BUILD_REV, McpInheritance, PromptMode, final_tool_definitions, interview_agent_definition,
    validate_hippo_tool_definitions,
};

#[test]
fn workspace_manifest_pins_grok_build_dependencies_to_expected_revision() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let workspace_manifest = manifest_dir
        .parent()
        .and_then(Path::parent)
        .expect("crate lives under workspace/crates/hippo-agent-runtime")
        .join("Cargo.toml");
    let cargo_toml = fs::read_to_string(workspace_manifest).expect("read workspace Cargo.toml");

    for crate_name in [
        "xai-chat-state",
        "xai-grok-agent",
        "xai-grok-memory",
        "xai-tool-runtime",
        "xai-tool-types",
    ] {
        let needle = format!(
            r#"{crate_name} = {{ git = "https://github.com/xai-org/grok-build.git", rev = "{GROK_BUILD_REV}""#
        );
        assert!(
            cargo_toml.contains(&needle),
            "{crate_name} must be pinned to Grok Build rev {GROK_BUILD_REV}"
        );
    }
}

#[test]
fn interview_definition_disables_developer_capabilities() {
    let definition = interview_agent_definition();

    assert_eq!(definition.prompt_mode, PromptMode::Full);
    assert!(!definition.inject_default_tools);
    assert!(!definition.discover_skills);
    assert!(!definition.agents_md);
    assert!(definition.mcp_servers.is_empty());
    assert_eq!(definition.mcp_inheritance, McpInheritance::None);
}

#[test]
fn interview_definition_is_a_strict_curated_hippo_toolset() {
    let definition = interview_agent_definition();

    assert_eq!(definition.name, "hippo-interview-agent");
    assert!(
        !definition.tool_definitions.is_empty(),
        "interview agent must expose a curated HippoArk toolset"
    );
    validate_hippo_tool_definitions(&definition.tool_definitions)
        .expect("curated HippoArk tools pass safety validation");
}

#[test]
fn final_tool_definitions_are_grok_serializable_function_tools() {
    let tools = final_tool_definitions();
    validate_hippo_tool_definitions(&tools).expect("tool names satisfy Hippo safety rules");

    let names = tools
        .iter()
        .map(|tool| tool.name())
        .collect::<BTreeSet<_>>();
    assert_eq!(
        names,
        BTreeSet::from([
            "hippo.compliance.redact",
            "hippo.dialogue.next_question",
            "hippo.memory.remember",
            "hippo.memory.retract",
            "hippo.memory.search",
            "hippo.recording.start",
            "hippo.recording.stop",
            "hippo.transcript.append",
        ])
    );

    let serialized = serde_json::to_value(&tools[0]).expect("serialize Grok tool definition");
    assert_eq!(serialized["type"], "function");
    assert!(
        serialized["function"]["name"]
            .as_str()
            .unwrap()
            .starts_with("hippo.")
    );
    assert_eq!(serialized["function"]["parameters"]["type"], "object");
}

#[test]
fn interview_chat_state_keeps_only_conversation_turns() {
    let mut state = InterviewChatState::new("subject-001");

    state.push_turn(SpeakerRole::Agent, "我们先聊聊今天早饭吃了什么。");
    state.push_turn(SpeakerRole::Elder, "早上喝了粥，还吃了一个鸡蛋。");

    let messages = state.model_messages();
    assert_eq!(messages.len(), 3);
    assert_eq!(messages[0].role, "system");
    assert!(messages[0].content.contains("subject-001"));
    assert_eq!(messages[1].role, "assistant");
    assert_eq!(messages[2].role, "user");

    let full_prompt = messages
        .iter()
        .map(|message| message.content.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(!full_prompt.contains("read_file"));
    assert!(!full_prompt.contains("write_file"));
    assert!(!full_prompt.contains("bash"));
}
