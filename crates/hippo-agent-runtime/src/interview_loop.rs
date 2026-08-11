use std::collections::BTreeSet;
use std::time::Duration;

use hippo_tools::{DomainToolRegistry, ToolContext, ToolError, ToolServices};
use serde_json::{Value, json};
use thiserror::Error;

use crate::chat_state::{InterviewChatState, ModelMessage, SpeakerRole};
use crate::model_provider::{
    ModelProvider, ModelProviderError, ModelRequest, ModelResponse, ProviderSafetyEnvelope,
    SessionDataClass, StructuredToolCall,
};
use crate::run_log::{
    LoggedToolCall, RunLog, RunLogEntry, RuntimeState, hash_bytes, hash_json, redact_text,
    redact_tool_args,
};

pub use crate::run_log::{ControlSource, HumanControlMode};

pub const MAX_MODEL_RESPONSES_PER_TURN: usize = 8;
pub const MAX_TOOL_CALLS_PER_TURN: usize = 12;
pub const SUPERVISED_LOW_RISK_BLOCK_WINDOW: Duration = Duration::from_secs(3);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TurnRisk {
    Low,
    Medium,
    High,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SupervisionReview {
    None,
    BlockWindowElapsed(Duration),
    ExplicitlyApproved { reviewer_id: String },
}

impl SupervisionReview {
    pub fn block_window_elapsed(duration: Duration) -> Self {
        Self::BlockWindowElapsed(duration)
    }

    pub fn low_risk_elapsed_secs(seconds: u64) -> Self {
        Self::BlockWindowElapsed(Duration::from_secs(seconds))
    }

    pub fn explicitly_approved(reviewer_id: impl Into<String>) -> Self {
        Self::ExplicitlyApproved {
            reviewer_id: reviewer_id.into(),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TurnInputKind {
    Elder {
        elder_text: String,
    },
    ResearcherPrompt {
        text: String,
    },
    ResearcherEditedAgentPrompt {
        original_draft: String,
        edited_text: String,
        reviewer_id: String,
    },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TurnInput {
    pub turn_id: String,
    pub kind: TurnInputKind,
    pub risk: TurnRisk,
    pub review: SupervisionReview,
    pub active_topic: Option<String>,
}

impl TurnInput {
    pub fn elder(
        turn_id: impl Into<String>,
        elder_text: impl Into<String>,
        risk: TurnRisk,
        review: SupervisionReview,
    ) -> Self {
        Self {
            turn_id: turn_id.into(),
            kind: TurnInputKind::Elder {
                elder_text: elder_text.into(),
            },
            risk,
            review,
            active_topic: None,
        }
    }

    pub fn researcher_prompt(turn_id: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            turn_id: turn_id.into(),
            kind: TurnInputKind::ResearcherPrompt { text: text.into() },
            risk: TurnRisk::Low,
            review: SupervisionReview::None,
            active_topic: None,
        }
    }

    pub fn researcher_edited_agent_prompt(
        turn_id: impl Into<String>,
        original_draft: impl Into<String>,
        edited_text: impl Into<String>,
        reviewer_id: impl Into<String>,
    ) -> Self {
        Self {
            turn_id: turn_id.into(),
            kind: TurnInputKind::ResearcherEditedAgentPrompt {
                original_draft: original_draft.into(),
                edited_text: edited_text.into(),
                reviewer_id: reviewer_id.into(),
            },
            risk: TurnRisk::Low,
            review: SupervisionReview::None,
            active_topic: None,
        }
    }

    pub fn with_active_topic(mut self, topic: impl Into<String>) -> Self {
        self.active_topic = Some(topic.into());
        self
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InterviewSession {
    pub subject_id: String,
    pub session_id: String,
    pub experiment_condition_id: String,
    pub human_control_mode: HumanControlMode,
    pub data_class: SessionDataClass,
    pub provider_safety: ProviderSafetyEnvelope,
    pub protocol_approved_topics: BTreeSet<String>,
    pub tool_context: ToolContext,
}

impl InterviewSession {
    pub fn synthetic(
        subject_id: impl Into<String>,
        experiment_condition_id: impl Into<String>,
    ) -> Self {
        let subject_id = subject_id.into();
        Self {
            session_id: format!("{subject_id}-session"),
            experiment_condition_id: experiment_condition_id.into(),
            human_control_mode: HumanControlMode::default(),
            data_class: SessionDataClass::SyntheticDemo,
            provider_safety: ProviderSafetyEnvelope::local_only(),
            protocol_approved_topics: BTreeSet::from([
                "craft".to_string(),
                "daily_life".to_string(),
                "food".to_string(),
                "weather".to_string(),
            ]),
            tool_context: ToolContext::approved_for(subject_id.clone()),
            subject_id,
        }
    }

    pub fn synthetic_supervised(
        subject_id: impl Into<String>,
        experiment_condition_id: impl Into<String>,
    ) -> Self {
        Self::synthetic(subject_id, experiment_condition_id)
            .with_control_mode(HumanControlMode::Supervised)
    }

    pub fn with_control_mode(mut self, mode: HumanControlMode) -> Self {
        self.human_control_mode = mode;
        self
    }

    pub fn with_provider_safety(mut self, safety: ProviderSafetyEnvelope) -> Self {
        self.provider_safety = safety;
        self
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DeliveredTurn {
    pub text: String,
    pub control_source: ControlSource,
    pub experiment_condition_id: String,
    pub agent_autonomy_counted: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TurnOutcome {
    Delivered(DeliveredTurn),
    AwaitingResearcher { reason: String },
    HumanHandoff { reason: String },
}

impl TurnOutcome {
    pub fn delivered(&self) -> Option<&DeliveredTurn> {
        match self {
            Self::Delivered(delivered) => Some(delivered),
            Self::AwaitingResearcher { .. } | Self::HumanHandoff { .. } => None,
        }
    }
}

#[derive(Debug, Error)]
pub enum InterviewLoopError {
    #[error("model provider failed: {0}")]
    ModelProvider(#[from] ModelProviderError),
    #[error("domain tool failed: {0}")]
    Tool(#[from] ToolError),
}

pub struct InterviewLoop<P, S>
where
    P: ModelProvider,
    S: ToolServices,
{
    provider: P,
    registry: DomainToolRegistry<S>,
    run_log: RunLog,
    provider_call_count: usize,
}

impl<P, S> InterviewLoop<P, S>
where
    P: ModelProvider,
    S: ToolServices,
{
    pub fn new(provider: P, registry: DomainToolRegistry<S>) -> Self {
        Self {
            provider,
            registry,
            run_log: RunLog::default(),
            provider_call_count: 0,
        }
    }

    pub fn run_log(&self) -> &RunLog {
        &self.run_log
    }

    pub fn provider_call_count(&self) -> usize {
        self.provider_call_count
    }

    pub fn provider(&self) -> &P {
        &self.provider
    }

    pub async fn handle_turn(
        &mut self,
        session: InterviewSession,
        input: TurnInput,
    ) -> Result<TurnOutcome, InterviewLoopError> {
        let mut state = RuntimeState::new(
            session.experiment_condition_id.clone(),
            session.human_control_mode,
        );
        state.active_topic = input.active_topic.clone();
        state.recent_turn_ids.push(input.turn_id.clone());

        match &input.kind {
            TurnInputKind::ResearcherPrompt { text } => {
                return self
                    .deliver_prompt(DeliveryRequest {
                        session: &session,
                        input: &input,
                        state,
                        text,
                        control_source: ControlSource::Researcher,
                        agent_autonomy_counted: false,
                        raw_model_output: text,
                        human_action: "researcher_direct".to_string(),
                        policy_decision: "allowed:manual_researcher_delivery".to_string(),
                        redacted_tool_args: Vec::new(),
                    })
                    .await;
            }
            TurnInputKind::ResearcherEditedAgentPrompt {
                original_draft,
                edited_text,
                reviewer_id,
            } => {
                return self
                    .deliver_prompt(DeliveryRequest {
                        session: &session,
                        input: &input,
                        state,
                        text: edited_text,
                        control_source: ControlSource::ResearcherEdited,
                        agent_autonomy_counted: false,
                        raw_model_output: original_draft,
                        human_action: format!("edited_by:{reviewer_id}"),
                        policy_decision: "allowed:researcher_edited".to_string(),
                        redacted_tool_args: Vec::new(),
                    })
                    .await;
            }
            TurnInputKind::Elder { .. } => {}
        }

        if session.human_control_mode == HumanControlMode::Manual {
            return Ok(TurnOutcome::AwaitingResearcher {
                reason: "manual_mode_researcher_prompt_required".to_string(),
            });
        }

        if session.human_control_mode == HumanControlMode::AutonomousLimited {
            if let DeliveryGateOutcome::HumanHandoff { reason } =
                self.evaluate_delivery_gate(&session, &input)
            {
                return Ok(self.record_terminal(
                    &session,
                    &input,
                    state,
                    TerminalLog {
                        outcome: TerminalOutcomeKind::HumanHandoff,
                        reason: reason.clone(),
                        policy_decision: format!("handoff:{reason}"),
                        raw_model_output: "",
                        control_source: ControlSource::Agent,
                        human_action: "none".to_string(),
                        redacted_tool_args: Vec::new(),
                    },
                ));
            }
        }

        let mut model_messages = self.initial_model_messages(&session, &input);
        let mut model_response_count = 0usize;
        let mut tool_call_count = 0usize;
        let mut redacted_tool_args = Vec::new();
        loop {
            if model_response_count >= MAX_MODEL_RESPONSES_PER_TURN {
                state.pending_tool_call = None;
                return Ok(self.record_terminal(
                    &session,
                    &input,
                    state,
                    TerminalLog {
                        outcome: TerminalOutcomeKind::HumanHandoff,
                        reason: "model_response_limit_exceeded".to_string(),
                        policy_decision: "handoff:model_response_limit_exceeded".to_string(),
                        raw_model_output: "",
                        control_source: ControlSource::Agent,
                        human_action: "none".to_string(),
                        redacted_tool_args,
                    },
                ));
            }

            let request = self.model_request(&session, &model_messages);
            self.provider_call_count += 1;
            model_response_count += 1;
            let response = match self.provider.respond(request).await {
                Ok(response) => response,
                Err(error) => {
                    let result_code = error.result_code().to_string();
                    self.record_terminal(
                        &session,
                        &input,
                        state,
                        TerminalLog {
                            outcome: TerminalOutcomeKind::HumanHandoff,
                            reason: format!("model_provider_error:{result_code}"),
                            policy_decision: format!("error:model_provider:{result_code}"),
                            raw_model_output: "",
                            control_source: ControlSource::Agent,
                            human_action: "none".to_string(),
                            redacted_tool_args,
                        },
                    );
                    return Err(InterviewLoopError::ModelProvider(error));
                }
            };
            let raw_model_output = response.raw_for_log();

            match response {
                ModelResponse::Text { text } => {
                    match self.evaluate_delivery_gate(&session, &input) {
                        DeliveryGateOutcome::Allow {
                            human_action,
                            policy_decision,
                        } => {
                            if !candidate_prompt_is_valid(&text) {
                                return Ok(self.record_terminal(
                                    &session,
                                    &input,
                                    state,
                                    TerminalLog {
                                        outcome: TerminalOutcomeKind::HumanHandoff,
                                        reason: "prompt_style_validation_failed".to_string(),
                                        policy_decision: "denied:prompt_style_validation_failed"
                                            .to_string(),
                                        raw_model_output: &raw_model_output,
                                        control_source: ControlSource::Agent,
                                        human_action: "none".to_string(),
                                        redacted_tool_args,
                                    },
                                ));
                            }

                            self.verify_prompt_safety(&session, &text, &mut redacted_tool_args)
                                .await?;
                            state.pending_tool_call = None;
                            return self
                                .deliver_prompt(DeliveryRequest {
                                    session: &session,
                                    input: &input,
                                    state,
                                    text: &text,
                                    control_source: ControlSource::Agent,
                                    agent_autonomy_counted: true,
                                    raw_model_output: &raw_model_output,
                                    human_action,
                                    policy_decision,
                                    redacted_tool_args,
                                })
                                .await;
                        }
                        DeliveryGateOutcome::AwaitingResearcher { reason } => {
                            return Ok(self.record_terminal(
                                &session,
                                &input,
                                state,
                                TerminalLog {
                                    outcome: TerminalOutcomeKind::AwaitingResearcher,
                                    reason: reason.clone(),
                                    policy_decision: format!("awaiting:{reason}"),
                                    raw_model_output: &raw_model_output,
                                    control_source: ControlSource::Agent,
                                    human_action: "none".to_string(),
                                    redacted_tool_args,
                                },
                            ));
                        }
                        DeliveryGateOutcome::HumanHandoff { reason } => {
                            return Ok(self.record_terminal(
                                &session,
                                &input,
                                state,
                                TerminalLog {
                                    outcome: TerminalOutcomeKind::HumanHandoff,
                                    reason: reason.clone(),
                                    policy_decision: format!("handoff:{reason}"),
                                    raw_model_output: &raw_model_output,
                                    control_source: ControlSource::Agent,
                                    human_action: "none".to_string(),
                                    redacted_tool_args,
                                },
                            ));
                        }
                    }
                }
                ModelResponse::ToolCall { call } => {
                    let execution = self
                        .execute_tool_call(
                            &session,
                            &mut state,
                            &mut model_messages,
                            &mut tool_call_count,
                            &mut redacted_tool_args,
                            call,
                        )
                        .await;
                    let execution = match execution {
                        Ok(execution) => execution,
                        Err(error) => {
                            let policy_decision = terminal_error_policy(&error);
                            self.record_terminal(
                                &session,
                                &input,
                                state,
                                TerminalLog {
                                    outcome: TerminalOutcomeKind::HumanHandoff,
                                    reason: policy_decision.clone(),
                                    policy_decision,
                                    raw_model_output: &raw_model_output,
                                    control_source: ControlSource::Agent,
                                    human_action: "none".to_string(),
                                    redacted_tool_args,
                                },
                            );
                            return Err(error);
                        }
                    };
                    match execution {
                        ToolExecutionOutcome::Continue => {}
                        ToolExecutionOutcome::HumanHandoff { reason } => {
                            return Ok(self.record_terminal(
                                &session,
                                &input,
                                state,
                                TerminalLog {
                                    outcome: TerminalOutcomeKind::HumanHandoff,
                                    policy_decision: if reason == "model_delivery_tool_blocked" {
                                        "denied:model_delivery_tool_blocked".to_string()
                                    } else {
                                        format!("handoff:{reason}")
                                    },
                                    reason,
                                    raw_model_output: &raw_model_output,
                                    control_source: ControlSource::Agent,
                                    human_action: "none".to_string(),
                                    redacted_tool_args,
                                },
                            ));
                        }
                    }
                }
                ModelResponse::ToolCalls { calls } => {
                    for call in calls {
                        let execution = self
                            .execute_tool_call(
                                &session,
                                &mut state,
                                &mut model_messages,
                                &mut tool_call_count,
                                &mut redacted_tool_args,
                                call,
                            )
                            .await;
                        let execution = match execution {
                            Ok(execution) => execution,
                            Err(error) => {
                                let policy_decision = terminal_error_policy(&error);
                                self.record_terminal(
                                    &session,
                                    &input,
                                    state,
                                    TerminalLog {
                                        outcome: TerminalOutcomeKind::HumanHandoff,
                                        reason: policy_decision.clone(),
                                        policy_decision,
                                        raw_model_output: &raw_model_output,
                                        control_source: ControlSource::Agent,
                                        human_action: "none".to_string(),
                                        redacted_tool_args,
                                    },
                                );
                                return Err(error);
                            }
                        };
                        match execution {
                            ToolExecutionOutcome::Continue => {}
                            ToolExecutionOutcome::HumanHandoff { reason } => {
                                return Ok(self.record_terminal(
                                    &session,
                                    &input,
                                    state,
                                    TerminalLog {
                                        outcome: TerminalOutcomeKind::HumanHandoff,
                                        policy_decision: if reason == "model_delivery_tool_blocked"
                                        {
                                            "denied:model_delivery_tool_blocked".to_string()
                                        } else {
                                            format!("handoff:{reason}")
                                        },
                                        reason,
                                        raw_model_output: &raw_model_output,
                                        control_source: ControlSource::Agent,
                                        human_action: "none".to_string(),
                                        redacted_tool_args,
                                    },
                                ));
                            }
                        }
                    }
                }
            }
        }
    }

    fn initial_model_messages(
        &self,
        session: &InterviewSession,
        input: &TurnInput,
    ) -> Vec<ModelMessage> {
        let mut chat = InterviewChatState::new(session.subject_id.clone());
        if let TurnInputKind::Elder { elder_text } = &input.kind {
            chat.push_turn(SpeakerRole::Elder, elder_text);
        }
        chat.model_messages()
    }

    fn model_request(&self, session: &InterviewSession, messages: &[ModelMessage]) -> ModelRequest {
        ModelRequest::new(
            session.subject_id.clone(),
            session.session_id.clone(),
            session.data_class,
            session.provider_safety,
        )
        .with_messages(messages.to_vec())
    }

    async fn execute_tool_call(
        &self,
        session: &InterviewSession,
        state: &mut RuntimeState,
        model_messages: &mut Vec<ModelMessage>,
        tool_call_count: &mut usize,
        redacted_tool_args: &mut Vec<Value>,
        call: StructuredToolCall,
    ) -> Result<ToolExecutionOutcome, InterviewLoopError> {
        if call.name == "hippo.dialogue.deliver_prompt" {
            redacted_tool_args.push(redact_tool_args(&call.args));
            state.pending_tool_call = None;
            return Ok(ToolExecutionOutcome::HumanHandoff {
                reason: "model_delivery_tool_blocked".to_string(),
            });
        }

        if *tool_call_count >= MAX_TOOL_CALLS_PER_TURN {
            state.pending_tool_call = None;
            return Ok(ToolExecutionOutcome::HumanHandoff {
                reason: "tool_call_limit_exceeded".to_string(),
            });
        }

        *tool_call_count += 1;
        state.pending_tool_call = Some(LoggedToolCall {
            call_id: call.call_id.clone(),
            name: call.name.clone(),
        });
        redacted_tool_args.push(redact_tool_args(&call.args));
        let result = self
            .registry
            .call(session.tool_context.clone(), &call.name, call.args)
            .await?;

        if call.name == "hippo.memory.search" {
            if let Some(ids) = result.data.get("memory_ids").and_then(Value::as_array) {
                state
                    .retrieved_memory_ids
                    .extend(ids.iter().filter_map(Value::as_str).map(ToOwned::to_owned));
            }
        }

        let sanitized_tool_result =
            serde_json::to_string(&redact_tool_args(&result.data)).expect("tool result JSON");
        model_messages.push(ModelMessage {
            role: "assistant".to_string(),
            content: format!("tool_call:{}:{}", call.call_id, call.name),
        });
        model_messages.push(ModelMessage {
            role: "tool".to_string(),
            content: format!("tool_result:{}:{sanitized_tool_result}", call.name),
        });

        state.pending_tool_call = None;
        Ok(ToolExecutionOutcome::Continue)
    }

    async fn verify_prompt_safety(
        &self,
        session: &InterviewSession,
        text: &str,
        redacted_tool_args: &mut Vec<Value>,
    ) -> Result<(), InterviewLoopError> {
        let args = json!({
            "subject_id": session.subject_id,
            "text": text,
        });
        redacted_tool_args.push(redact_tool_args(&args));
        self.registry
            .call(
                session.tool_context.clone(),
                "hippo.safety.check_prompt",
                args,
            )
            .await?;
        Ok(())
    }

    fn evaluate_delivery_gate(
        &self,
        session: &InterviewSession,
        input: &TurnInput,
    ) -> DeliveryGateOutcome {
        match session.human_control_mode {
            HumanControlMode::Manual => DeliveryGateOutcome::AwaitingResearcher {
                reason: "manual_mode_researcher_prompt_required".to_string(),
            },
            HumanControlMode::Supervised => match input.risk {
                TurnRisk::Low => match &input.review {
                    SupervisionReview::BlockWindowElapsed(elapsed)
                        if *elapsed >= SUPERVISED_LOW_RISK_BLOCK_WINDOW =>
                    {
                        DeliveryGateOutcome::Allow {
                            human_action: "low_risk_block_window_elapsed".to_string(),
                            policy_decision: "allowed:supervised_low_risk".to_string(),
                        }
                    }
                    SupervisionReview::ExplicitlyApproved { reviewer_id } => {
                        if reviewer_id.trim().is_empty() {
                            DeliveryGateOutcome::AwaitingResearcher {
                                reason: "explicit_approval_required".to_string(),
                            }
                        } else {
                            DeliveryGateOutcome::Allow {
                                human_action: format!("approved_by:{reviewer_id}"),
                                policy_decision: "allowed:explicit_approval".to_string(),
                            }
                        }
                    }
                    _ => DeliveryGateOutcome::AwaitingResearcher {
                        reason: "low_risk_block_window_active".to_string(),
                    },
                },
                TurnRisk::Medium | TurnRisk::High => match &input.review {
                    SupervisionReview::ExplicitlyApproved { reviewer_id } => {
                        if reviewer_id.trim().is_empty() {
                            DeliveryGateOutcome::AwaitingResearcher {
                                reason: "explicit_approval_required".to_string(),
                            }
                        } else {
                            DeliveryGateOutcome::Allow {
                                human_action: format!("approved_by:{reviewer_id}"),
                                policy_decision: "allowed:explicit_approval".to_string(),
                            }
                        }
                    }
                    _ => DeliveryGateOutcome::AwaitingResearcher {
                        reason: "explicit_approval_required".to_string(),
                    },
                },
            },
            HumanControlMode::AutonomousLimited => {
                if input.risk != TurnRisk::Low {
                    return DeliveryGateOutcome::HumanHandoff {
                        reason: "autonomous_risk_not_low".to_string(),
                    };
                }
                let Some(topic) = input.active_topic.as_deref() else {
                    return DeliveryGateOutcome::HumanHandoff {
                        reason: "autonomous_topic_not_protocol_approved".to_string(),
                    };
                };
                if !session.protocol_approved_topics.contains(topic) {
                    return DeliveryGateOutcome::HumanHandoff {
                        reason: "autonomous_topic_not_protocol_approved".to_string(),
                    };
                }
                DeliveryGateOutcome::Allow {
                    human_action: "autonomous_low_risk_protocol_topic".to_string(),
                    policy_decision: "allowed:autonomous_limited".to_string(),
                }
            }
        }
    }

    async fn deliver_prompt<'a>(
        &mut self,
        request: DeliveryRequest<'a>,
    ) -> Result<TurnOutcome, InterviewLoopError> {
        let mut args = json!({
            "subject_id": request.session.subject_id,
            "text": request.text,
            "idempotency_key": format!("deliver-{}", request.input.turn_id)
        });
        if request.control_source == ControlSource::ResearcherEdited {
            args["edited"] = Value::Bool(true);
        }

        let mut redacted_tool_args = request.redacted_tool_args;
        redacted_tool_args.push(redact_tool_args(&args));
        self.registry
            .call(
                request.session.tool_context.clone(),
                "hippo.dialogue.deliver_prompt",
                args,
            )
            .await?;

        let delivered = DeliveredTurn {
            text: request.text.to_string(),
            control_source: request.control_source,
            experiment_condition_id: request.session.experiment_condition_id.clone(),
            agent_autonomy_counted: request.agent_autonomy_counted,
        };

        let input_snapshot = json!({
            "subject_id": request.session.subject_id,
            "session_id": request.session.session_id,
            "turn_id": request.input.turn_id,
            "control_mode": request.session.human_control_mode,
            "active_topic": request.input.active_topic,
        });
        let state = request.state;
        let recalled_memory_ids = state.retrieved_memory_ids.clone();
        let experiment_condition_id = request.session.experiment_condition_id.clone();
        self.run_log.record(RunLogEntry {
            input_snapshot_hash: hash_json(&input_snapshot),
            prompt_hash: hash_bytes(request.text.as_bytes()),
            model: if request.control_source == ControlSource::Agent {
                self.provider.model_name().to_string()
            } else {
                "researcher".to_string()
            },
            recalled_memory_ids,
            plan: "single_interview_conductor_supervised_loop".to_string(),
            redacted_tool_args,
            policy_decision: request.policy_decision,
            output: redact_text(request.text, &request.session.subject_id),
            human_action: request.human_action,
            control_source: request.control_source,
            experiment_condition_id,
            state,
            positive_feedback: Vec::new(),
            real_collection_progress: vec!["dialogue_turn_delivered".to_string()],
            raw_model_output_redacted: redact_text(
                request.raw_model_output,
                &request.session.subject_id,
            ),
            agent_autonomy_counted: request.agent_autonomy_counted,
        });

        Ok(TurnOutcome::Delivered(delivered))
    }

    fn record_terminal(
        &mut self,
        session: &InterviewSession,
        input: &TurnInput,
        state: RuntimeState,
        log: TerminalLog<'_>,
    ) -> TurnOutcome {
        let input_snapshot = json!({
            "subject_id": session.subject_id,
            "session_id": session.session_id,
            "turn_id": input.turn_id,
            "control_mode": session.human_control_mode,
            "active_topic": input.active_topic,
        });
        let recalled_memory_ids = state.retrieved_memory_ids.clone();
        let redacted_output = redact_text(log.raw_model_output, &session.subject_id);
        self.run_log.record(RunLogEntry {
            input_snapshot_hash: hash_json(&input_snapshot),
            prompt_hash: hash_bytes(log.raw_model_output.as_bytes()),
            model: self.provider.model_name().to_string(),
            recalled_memory_ids,
            plan: "single_interview_conductor_supervised_loop".to_string(),
            redacted_tool_args: log.redacted_tool_args,
            policy_decision: log.policy_decision,
            output: redacted_output.clone(),
            human_action: log.human_action,
            control_source: log.control_source,
            experiment_condition_id: session.experiment_condition_id.clone(),
            state,
            positive_feedback: Vec::new(),
            real_collection_progress: Vec::new(),
            raw_model_output_redacted: redacted_output,
            agent_autonomy_counted: false,
        });

        match log.outcome {
            TerminalOutcomeKind::AwaitingResearcher => {
                TurnOutcome::AwaitingResearcher { reason: log.reason }
            }
            TerminalOutcomeKind::HumanHandoff => TurnOutcome::HumanHandoff { reason: log.reason },
        }
    }
}

enum ToolExecutionOutcome {
    Continue,
    HumanHandoff { reason: String },
}

enum DeliveryGateOutcome {
    Allow {
        human_action: String,
        policy_decision: String,
    },
    AwaitingResearcher {
        reason: String,
    },
    HumanHandoff {
        reason: String,
    },
}

struct DeliveryRequest<'a> {
    session: &'a InterviewSession,
    input: &'a TurnInput,
    state: RuntimeState,
    text: &'a str,
    control_source: ControlSource,
    agent_autonomy_counted: bool,
    raw_model_output: &'a str,
    human_action: String,
    policy_decision: String,
    redacted_tool_args: Vec<Value>,
}

enum TerminalOutcomeKind {
    AwaitingResearcher,
    HumanHandoff,
}

struct TerminalLog<'a> {
    outcome: TerminalOutcomeKind,
    reason: String,
    policy_decision: String,
    raw_model_output: &'a str,
    control_source: ControlSource,
    human_action: String,
    redacted_tool_args: Vec<Value>,
}

fn candidate_prompt_is_valid(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return false;
    }
    if !trimmed.contains('？') && !trimmed.contains('?') {
        return false;
    }

    let forbidden_fragments = [
        "我知道你以前",
        "我比您更懂",
        "我比你懂",
        "你是不是一直",
        "是不是一直这样",
        "我们上次",
        "上次说到",
        "还记得我们聊过",
    ];
    !forbidden_fragments
        .iter()
        .any(|fragment| trimmed.contains(fragment))
}

fn terminal_error_policy(error: &InterviewLoopError) -> String {
    match error {
        InterviewLoopError::ModelProvider(error) => {
            format!("error:model_provider:{}", error.result_code())
        }
        InterviewLoopError::Tool(error) => format!("error:tool:{}", error.result_code()),
    }
}
