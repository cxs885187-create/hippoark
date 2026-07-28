#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpeakerRole {
    System,
    Agent,
    Elder,
}

impl SpeakerRole {
    fn model_role(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Agent => "assistant",
            Self::Elder => "user",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InterviewTurn {
    pub role: SpeakerRole,
    pub content: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ModelMessage {
    pub role: String,
    pub content: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InterviewChatState {
    subject_id: String,
    turns: Vec<InterviewTurn>,
}

impl InterviewChatState {
    pub fn new(subject_id: impl Into<String>) -> Self {
        Self {
            subject_id: subject_id.into(),
            turns: Vec::new(),
        }
    }

    pub fn subject_id(&self) -> &str {
        &self.subject_id
    }

    pub fn push_turn(&mut self, role: SpeakerRole, content: impl Into<String>) {
        self.turns.push(InterviewTurn {
            role,
            content: content.into(),
        });
    }

    pub fn turns(&self) -> &[InterviewTurn] {
        &self.turns
    }

    pub fn model_messages(&self) -> Vec<ModelMessage> {
        let mut messages = Vec::with_capacity(self.turns.len() + 1);
        messages.push(ModelMessage {
            role: "system".to_string(),
            content: format!(
                "HippoArk elder-language interview session for subject {}. Keep the dialogue respectful, concise, and focused on approved language collection.",
                self.subject_id
            ),
        });

        messages.extend(self.turns.iter().map(|turn| ModelMessage {
            role: turn.role.model_role().to_string(),
            content: turn.content.clone(),
        }));

        messages
    }
}
