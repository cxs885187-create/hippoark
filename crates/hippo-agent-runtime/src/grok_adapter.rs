use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use thiserror::Error;

pub const GROK_BUILD_REV: &str = "6e386420825bd44ae648c63e7c8cba12fcec9401";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromptMode {
    Full,
}

impl PromptMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Full => "full",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum McpInheritance {
    None,
}

impl McpInheritance {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct InterviewAgentDefinition {
    pub name: String,
    pub description: String,
    pub prompt_mode: PromptMode,
    pub inject_default_tools: bool,
    pub discover_skills: bool,
    pub agents_md: bool,
    pub mcp_servers: Vec<String>,
    pub mcp_inheritance: McpInheritance,
    pub tool_definitions: Vec<FinalToolDefinition>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FinalToolDefinition {
    #[serde(rename = "type")]
    pub kind: ToolDefinitionKind,
    pub function: FinalFunctionTool,
}

impl FinalToolDefinition {
    pub fn function(
        name: impl Into<String>,
        description: impl Into<String>,
        parameters: Value,
    ) -> Self {
        Self {
            kind: ToolDefinitionKind::Function,
            function: FinalFunctionTool {
                name: name.into(),
                description: Some(description.into()),
                parameters,
            },
        }
    }

    pub fn name(&self) -> &str {
        &self.function.name
    }

    pub fn to_tool_description(&self) -> xai_tool_types::ToolDescription {
        let mut description = xai_tool_types::ToolDescription::new(
            self.function.name.clone(),
            self.function.description.clone().unwrap_or_default(),
        );
        description.arguments_schema = Some(self.function.parameters.clone());
        description
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ToolDefinitionKind {
    Function,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FinalFunctionTool {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub parameters: Value,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum GrokAdapterError {
    #[error("tool definition list must not be empty")]
    EmptyToolset,
    #[error("tool {name:?} must use the hippo. prefix")]
    NonHippoToolName { name: String },
    #[error("tool {name:?} contains forbidden capability fragment {fragment:?}")]
    ForbiddenToolName { name: String, fragment: String },
    #[error("duplicate tool definition {name:?}")]
    DuplicateToolName { name: String },
}

pub fn interview_agent_definition() -> InterviewAgentDefinition {
    InterviewAgentDefinition {
        name: "hippo-interview-agent".to_string(),
        description: "Constrained HippoArk elder-language interview agent".to_string(),
        prompt_mode: PromptMode::Full,
        inject_default_tools: false,
        discover_skills: false,
        agents_md: false,
        mcp_servers: Vec::new(),
        mcp_inheritance: McpInheritance::None,
        tool_definitions: final_tool_definitions(),
    }
}

pub fn final_tool_definitions() -> Vec<FinalToolDefinition> {
    vec![
        FinalToolDefinition::function(
            "hippo.recording.start",
            "Start an approved elder-language recording session.",
            json!({
                "type": "object",
                "properties": {
                    "subject_id": { "type": "string" },
                    "consent_token": { "type": "string" }
                },
                "required": ["subject_id", "consent_token"]
            }),
        ),
        FinalToolDefinition::function(
            "hippo.recording.stop",
            "Stop the active approved recording session.",
            json!({
                "type": "object",
                "properties": {
                    "recording_id": { "type": "string" }
                },
                "required": ["recording_id"]
            }),
        ),
        FinalToolDefinition::function(
            "hippo.transcript.append",
            "Append a vetted transcript segment to the current interview.",
            json!({
                "type": "object",
                "properties": {
                    "recording_id": { "type": "string" },
                    "speaker": { "type": "string", "enum": ["elder", "agent", "family", "observer"] },
                    "text": { "type": "string" }
                },
                "required": ["recording_id", "speaker", "text"]
            }),
        ),
        FinalToolDefinition::function(
            "hippo.dialogue.next_question",
            "Suggest the next respectful, culturally grounded interview question.",
            json!({
                "type": "object",
                "properties": {
                    "subject_id": { "type": "string" },
                    "topic_hint": { "type": "string" }
                },
                "required": ["subject_id"]
            }),
        ),
        FinalToolDefinition::function(
            "hippo.memory.search",
            "Search approved HippoArk memory for interview continuity.",
            json!({
                "type": "object",
                "properties": {
                    "subject_id": { "type": "string" },
                    "query": { "type": "string" }
                },
                "required": ["subject_id", "query"]
            }),
        ),
        FinalToolDefinition::function(
            "hippo.memory.remember",
            "Store a user-approved memory note from the interview.",
            json!({
                "type": "object",
                "properties": {
                    "subject_id": { "type": "string" },
                    "source_segment_id": { "type": "string" },
                    "note": { "type": "string" }
                },
                "required": ["subject_id", "source_segment_id", "note"]
            }),
        ),
        FinalToolDefinition::function(
            "hippo.memory.retract",
            "Retract memory derived from an approved source segment.",
            json!({
                "type": "object",
                "properties": {
                    "subject_id": { "type": "string" },
                    "source_segment_id": { "type": "string" }
                },
                "required": ["subject_id", "source_segment_id"]
            }),
        ),
        FinalToolDefinition::function(
            "hippo.compliance.redact",
            "Apply HippoArk redaction policy before persistence or export.",
            json!({
                "type": "object",
                "properties": {
                    "subject_id": { "type": "string" },
                    "text": { "type": "string" }
                },
                "required": ["subject_id", "text"]
            }),
        ),
    ]
}

pub fn final_tool_descriptions() -> Vec<xai_tool_types::ToolDescription> {
    final_tool_definitions()
        .iter()
        .map(FinalToolDefinition::to_tool_description)
        .collect()
}

pub fn validate_hippo_tool_definitions(
    tools: &[FinalToolDefinition],
) -> Result<(), GrokAdapterError> {
    if tools.is_empty() {
        return Err(GrokAdapterError::EmptyToolset);
    }

    let mut seen = HashSet::new();
    for tool in tools {
        let name = tool.name();
        if !name.starts_with("hippo.") {
            return Err(GrokAdapterError::NonHippoToolName {
                name: name.to_string(),
            });
        }

        let lower_name = name.to_ascii_lowercase();
        for fragment in forbidden_tool_name_fragments() {
            if lower_name.contains(fragment) {
                return Err(GrokAdapterError::ForbiddenToolName {
                    name: name.to_string(),
                    fragment: (*fragment).to_string(),
                });
            }
        }

        if !seen.insert(name.to_string()) {
            return Err(GrokAdapterError::DuplicateToolName {
                name: name.to_string(),
            });
        }
    }

    Ok(())
}

pub fn forbidden_tool_name_fragments() -> &'static [&'static str] {
    &[
        "bash",
        "shell",
        "read_file",
        "write_file",
        "grep",
        "web_search",
        "web_fetch",
        "task",
        "apply_patch",
        "git",
        "lsp",
        "mcp",
    ]
}
