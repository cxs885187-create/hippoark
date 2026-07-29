use std::sync::{Arc, RwLock};
use std::time::Duration;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::broadcast;
use uuid::Uuid;

use crate::auth::{ResearcherCredentials, SessionStore};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ServerConfig {
    pub bind_addr: String,
    pub sse_idle_timeout: Duration,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            bind_addr: "127.0.0.1:3210".to_string(),
            sse_idle_timeout: Duration::from_secs(30),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct SubjectSummary {
    pub subject_id: String,
    pub display_code: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FieldEvent {
    pub event_seq: u64,
    pub session_id: String,
    pub event_type: String,
    pub payload: Value,
    pub occurred_at: DateTime<Utc>,
}

impl FieldEvent {
    pub fn new(
        event_seq: u64,
        session_id: impl Into<String>,
        event_type: impl Into<String>,
        payload: Value,
    ) -> Self {
        Self {
            event_seq,
            session_id: session_id.into(),
            event_type: event_type.into(),
            payload,
            occurred_at: Utc::now(),
        }
    }
}

pub trait LedgerPort: Send + Sync {
    fn list_subjects(&self) -> Vec<SubjectSummary>;

    fn replay_events(&self, session_id: &str, last_event_id: Option<u64>) -> Vec<FieldEvent>;
}

pub trait EvidencePort: Send + Sync {}
pub trait PolicyPort: Send + Sync {}
pub trait MemoryPort: Send + Sync {}
pub trait ToolRegistryPort: Send + Sync {}
pub trait AgentRuntimePort: Send + Sync {}

pub trait EventBusPort: Send + Sync {
    fn publish(&self, event: FieldEvent);

    fn subscribe(&self) -> broadcast::Receiver<FieldEvent>;

    fn snapshot(&self) -> Vec<FieldEvent>;
}

pub trait ClockPort: Send + Sync {
    fn now(&self) -> DateTime<Utc>;
}

#[derive(Clone)]
pub struct AppState {
    pub config: ServerConfig,
    pub ledger: Arc<dyn LedgerPort>,
    pub evidence: Arc<dyn EvidencePort>,
    pub policy: Arc<dyn PolicyPort>,
    pub memory: Arc<dyn MemoryPort>,
    pub tool_registry: Arc<dyn ToolRegistryPort>,
    pub agent_runtime: Arc<dyn AgentRuntimePort>,
    pub event_bus: Arc<dyn EventBusPort>,
    pub clock: Arc<dyn ClockPort>,
    pub researcher_credentials: Arc<Vec<ResearcherCredentials>>,
    pub sessions: Arc<SessionStore>,
}

#[derive(Clone)]
pub struct AppPorts {
    pub ledger: Arc<dyn LedgerPort>,
    pub evidence: Arc<dyn EvidencePort>,
    pub policy: Arc<dyn PolicyPort>,
    pub memory: Arc<dyn MemoryPort>,
    pub tool_registry: Arc<dyn ToolRegistryPort>,
    pub agent_runtime: Arc<dyn AgentRuntimePort>,
    pub event_bus: Arc<dyn EventBusPort>,
    pub clock: Arc<dyn ClockPort>,
}

impl AppState {
    pub fn new(
        config: ServerConfig,
        ports: AppPorts,
        researcher_credentials: Vec<ResearcherCredentials>,
        sessions: Arc<SessionStore>,
    ) -> Self {
        Self {
            config,
            ledger: ports.ledger,
            evidence: ports.evidence,
            policy: ports.policy,
            memory: ports.memory,
            tool_registry: ports.tool_registry,
            agent_runtime: ports.agent_runtime,
            event_bus: ports.event_bus,
            clock: ports.clock,
            researcher_credentials: Arc::new(researcher_credentials),
            sessions,
        }
    }

    pub fn local_from_env() -> anyhow::Result<Self> {
        let _password = std::env::var("HIPPO_RESEARCHER_PASSWORD").map_err(|_| {
            anyhow::anyhow!("HIPPO_RESEARCHER_PASSWORD must be set before starting Field Server")
        })?;
        anyhow::bail!(
            "Field Server production dependency wiring is not available yet; inject real ports with AppState::new before starting the server"
        )
    }
}

#[derive(Clone)]
pub struct InMemoryEventBus {
    events: Arc<RwLock<Vec<FieldEvent>>>,
    sender: broadcast::Sender<FieldEvent>,
}

impl InMemoryEventBus {
    pub fn new(events: Vec<FieldEvent>) -> Self {
        let (sender, _) = broadcast::channel(256);
        Self {
            events: Arc::new(RwLock::new(events)),
            sender,
        }
    }
}

impl EventBusPort for InMemoryEventBus {
    fn publish(&self, event: FieldEvent) {
        self.events
            .write()
            .expect("event bus lock")
            .push(event.clone());
        let _ = self.sender.send(event);
    }

    fn subscribe(&self) -> broadcast::Receiver<FieldEvent> {
        self.sender.subscribe()
    }

    fn snapshot(&self) -> Vec<FieldEvent> {
        self.events.read().expect("event bus lock").clone()
    }
}

impl Default for InMemoryEventBus {
    fn default() -> Self {
        Self::new(Vec::new())
    }
}

#[derive(Default)]
pub struct SystemClock;

impl ClockPort for SystemClock {
    fn now(&self) -> DateTime<Utc> {
        Utc::now()
    }
}

pub fn new_session_token() -> String {
    Uuid::new_v4().to_string()
}
