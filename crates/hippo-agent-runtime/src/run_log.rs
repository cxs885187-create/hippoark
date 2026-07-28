use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HumanControlMode {
    Manual,
    #[default]
    Supervised,
    AutonomousLimited,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ControlSource {
    Researcher,
    Agent,
    ResearcherEdited,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DepthStage {
    #[default]
    Opening,
    Exploring,
    Deepening,
    Closing,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SafetyState {
    #[default]
    Clear,
    RequiresReview,
    Blocked,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct FeedbackPolicy {
    pub positive_feedback_separate_from_collection_progress: bool,
}

impl Default for FeedbackPolicy {
    fn default() -> Self {
        Self {
            positive_feedback_separate_from_collection_progress: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LoggedToolCall {
    pub call_id: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RuntimeState {
    pub current_goal: Option<String>,
    pub active_topic: Option<String>,
    pub depth_stage: DepthStage,
    pub information_gaps: Vec<String>,
    pub consent_state: String,
    pub safety_state: SafetyState,
    pub human_control_mode: HumanControlMode,
    pub experiment_condition_id: String,
    pub feedback_policy: FeedbackPolicy,
    pub recent_turn_ids: Vec<String>,
    pub retrieved_memory_ids: Vec<String>,
    pub pending_tool_call: Option<LoggedToolCall>,
    pub last_verified_observation: Option<String>,
}

impl RuntimeState {
    pub fn new(
        experiment_condition_id: impl Into<String>,
        human_control_mode: HumanControlMode,
    ) -> Self {
        Self {
            current_goal: Some("collect_elder_language_memory".to_string()),
            active_topic: None,
            depth_stage: DepthStage::Opening,
            information_gaps: Vec::new(),
            consent_state: "active".to_string(),
            safety_state: SafetyState::Clear,
            human_control_mode,
            experiment_condition_id: experiment_condition_id.into(),
            feedback_policy: FeedbackPolicy::default(),
            recent_turn_ids: Vec::new(),
            retrieved_memory_ids: Vec::new(),
            pending_tool_call: None,
            last_verified_observation: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RunLogEntry {
    pub input_snapshot_hash: String,
    pub prompt_hash: String,
    pub model: String,
    pub recalled_memory_ids: Vec<String>,
    pub plan: String,
    pub redacted_tool_args: Vec<Value>,
    pub policy_decision: String,
    pub output: String,
    pub human_action: String,
    pub control_source: ControlSource,
    pub experiment_condition_id: String,
    pub state: RuntimeState,
    pub positive_feedback: Vec<String>,
    pub real_collection_progress: Vec<String>,
    pub raw_model_output_redacted: String,
    pub agent_autonomy_counted: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RunLog {
    entries: Vec<RunLogEntry>,
}

impl RunLog {
    pub fn record(&mut self, entry: RunLogEntry) {
        self.entries.push(entry);
    }

    pub fn entries(&self) -> &[RunLogEntry] {
        &self.entries
    }
}

pub fn hash_json(value: &Value) -> String {
    let bytes = serde_json::to_vec(value).expect("JSON value serializes");
    hash_bytes(&bytes)
}

pub fn hash_bytes(bytes: &[u8]) -> String {
    let digest: [u8; 32] = Sha256::digest(bytes).into();
    let mut encoded = String::with_capacity("sha256:".len() + 64);
    encoded.push_str("sha256:");
    for byte in digest {
        encoded.push_str(&format!("{byte:02x}"));
    }
    encoded
}

pub fn redact_tool_args(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let redacted = map
                .iter()
                .map(|(key, value)| {
                    let next = if is_sensitive_key(key) {
                        Value::String("[redacted]".to_string())
                    } else if is_free_text_key(key) {
                        redact_free_text_value(value)
                    } else {
                        redact_tool_args(value)
                    };
                    (key.clone(), next)
                })
                .collect();
            Value::Object(redacted)
        }
        Value::Array(items) => Value::Array(items.iter().map(redact_tool_args).collect()),
        Value::String(value) if value.starts_with("subject-") => {
            Value::String("[redacted]".to_string())
        }
        _ => value.clone(),
    }
}

pub fn redact_text(text: &str, subject_id: &str) -> String {
    if text.is_empty() {
        return String::new();
    }

    let without_subject = text.replace(subject_id, "[redacted-subject]");
    format!("redacted:{}", hash_bytes(without_subject.as_bytes()))
}

fn is_sensitive_key(key: &str) -> bool {
    matches!(
        key,
        "subject_id" | "repository_subject_id" | "source_subject_id" | "consent_token"
    )
}

fn is_free_text_key(key: &str) -> bool {
    matches!(
        key,
        "text" | "query" | "summary" | "prompt" | "transcript" | "transcript_excerpt" | "content"
    )
}

fn redact_free_text_value(value: &Value) -> Value {
    match value {
        Value::String(text) => Value::String(format!("redacted:{}", hash_bytes(text.as_bytes()))),
        _ => redact_tool_args(value),
    }
}
