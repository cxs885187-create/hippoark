use std::fmt;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use anyhow::Context;
use chrono::{DateTime, Utc};
use serde::Deserialize;
use thiserror::Error;

use crate::app::build_router;
use crate::auth::{ResearcherCredentials, SessionStore};
use crate::pilot_store::PilotStore;
use crate::state::{
    AgentRuntimePort, AppPorts, AppState, CollectionSessionSummary, CommitAudioChunkAck,
    CommitAudioChunkInput, CreateCollectionSessionInput, EvidenceError, EvidencePort, FieldEvent,
    InMemoryEventBus, LedgerPort, MemoryPort, PolicyPort, ServerConfig, StopCollectionInput,
    SubjectSummary, SystemClock, ToolRegistryPort,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LaunchMode {
    SyntheticDemo,
    LocalRealPilot,
}

#[derive(Clone, Eq, PartialEq)]
pub struct ReleaseLaunchConfig {
    pub bind_addr: String,
    pub data_dir: PathBuf,
    pub mode: LaunchMode,
    pub uses_cloud_database: bool,
    researcher_id: String,
    researcher_password: String,
}

impl fmt::Debug for ReleaseLaunchConfig {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ReleaseLaunchConfig")
            .field("bind_addr", &self.bind_addr)
            .field("data_dir", &self.data_dir)
            .field("mode", &self.mode)
            .field("uses_cloud_database", &self.uses_cloud_database)
            .field("researcher_id", &self.researcher_id)
            .field("researcher_password", &"REDACTED")
            .finish()
    }
}

impl ReleaseLaunchConfig {
    pub fn from_env() -> Result<Self, LaunchConfigError> {
        Self::from_env_values(|key| std::env::var(key).ok())
    }

    pub fn from_env_values(
        get_value: impl Fn(&str) -> Option<String>,
    ) -> Result<Self, LaunchConfigError> {
        if has_value(&get_value, "DATABASE_URL")
            || has_value(&get_value, "HIPPO_CLOUD_DATABASE_URL")
        {
            return Err(LaunchConfigError::CloudDatabaseForbidden);
        }

        let mode = match get_value("HIPPO_FIELD_MODE")
            .unwrap_or_else(|| "synthetic-demo".to_string())
            .as_str()
        {
            "synthetic-demo" => LaunchMode::SyntheticDemo,
            "local-real-pilot" => LaunchMode::LocalRealPilot,
            _ => return Err(LaunchConfigError::UnsupportedMode),
        };
        let bind_addr =
            get_value("HIPPO_FIELD_BIND").unwrap_or_else(|| ServerConfig::default().bind_addr);
        validate_loopback_bind(&bind_addr)?;

        Ok(Self {
            bind_addr,
            data_dir: get_value("HIPPO_FIELD_DATA_DIR")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("field-data")),
            mode,
            uses_cloud_database: false,
            researcher_id: get_value("HIPPO_RESEARCHER_ID")
                .unwrap_or_else(|| "demo-researcher".to_string()),
            researcher_password: get_value("HIPPO_RESEARCHER_PASSWORD")
                .unwrap_or_else(|| "hippoark-demo-local-only".to_string()),
        })
    }

    pub fn researcher_id(&self) -> &str {
        &self.researcher_id
    }
}

#[derive(Clone, Debug, Eq, Error, PartialEq)]
pub enum LaunchConfigError {
    #[error("Field Station V1 does not use a cloud database")]
    CloudDatabaseForbidden,
    #[error(
        "HIPPO_FIELD_MODE must be synthetic-demo or local-real-pilot for this release launcher"
    )]
    UnsupportedMode,
    #[error("Field Server must bind to a loopback address")]
    NonLoopbackBind,
    #[error("HIPPO_FIELD_BIND is not a valid socket address")]
    InvalidBindAddress,
}

pub fn build_release_state(config: &ReleaseLaunchConfig) -> anyhow::Result<AppState> {
    match config.mode {
        LaunchMode::SyntheticDemo => build_synthetic_demo_state(config),
        LaunchMode::LocalRealPilot => build_local_real_pilot_state(config),
    }
}

pub async fn run_from_env() -> anyhow::Result<()> {
    let config = ReleaseLaunchConfig::from_env()?;
    run(config).await
}

pub async fn run(config: ReleaseLaunchConfig) -> anyhow::Result<()> {
    let state = build_release_state(&config)?;
    let listener = tokio::net::TcpListener::bind(&state.config.bind_addr)
        .await
        .with_context(|| format!("failed to bind Field Server at {}", state.config.bind_addr))?;

    println!(
        "HippoArk Field Station listening at http://{}",
        state.config.bind_addr
    );
    axum::serve(listener, build_router(state))
        .with_graceful_shutdown(shutdown_signal())
        .await?;
    Ok(())
}

fn build_synthetic_demo_state(config: &ReleaseLaunchConfig) -> anyhow::Result<AppState> {
    let demo = load_demo_session()?;
    let subjects = vec![SubjectSummary {
        subject_id: demo.subject.subject_id,
        display_code: demo.subject.display_code,
    }];
    let events = demo
        .events
        .into_iter()
        .map(|event| FieldEvent {
            event_seq: event.event_seq,
            session_id: event.session_id,
            event_type: event.event_type,
            payload: event.payload,
            occurred_at: event.occurred_at,
        })
        .collect::<Vec<_>>();
    let ledger = Arc::new(DemoLedger {
        events: events.clone(),
        subjects,
    });
    let ports = AppPorts {
        ledger,
        evidence: Arc::new(NoopEvidence),
        policy: Arc::new(NoopPolicy),
        memory: Arc::new(NoopMemory),
        tool_registry: Arc::new(NoopToolRegistry),
        agent_runtime: Arc::new(NoopAgentRuntime),
        event_bus: Arc::new(InMemoryEventBus::new(events)),
        clock: Arc::new(SystemClock),
    };
    let credentials = vec![
        ResearcherCredentials::new(&config.researcher_id, &config.researcher_password)
            .context("failed to create researcher credential")?,
    ];

    Ok(AppState::new(
        ServerConfig {
            bind_addr: config.bind_addr.clone(),
            ..ServerConfig::default()
        },
        ports,
        credentials,
        Arc::new(SessionStore::default()),
    ))
}

fn build_local_real_pilot_state(config: &ReleaseLaunchConfig) -> anyhow::Result<AppState> {
    let pilot_store = Arc::new(PilotStore::open(&config.data_dir)?);
    let ports = AppPorts {
        ledger: Arc::new(EmptyLedger),
        evidence: pilot_store,
        policy: Arc::new(NoopPolicy),
        memory: Arc::new(NoopMemory),
        tool_registry: Arc::new(NoopToolRegistry),
        agent_runtime: Arc::new(NoopAgentRuntime),
        event_bus: Arc::new(InMemoryEventBus::default()),
        clock: Arc::new(SystemClock),
    };
    let credentials = vec![
        ResearcherCredentials::new(&config.researcher_id, &config.researcher_password)
            .context("failed to create researcher credential")?,
    ];

    Ok(AppState::new(
        ServerConfig {
            bind_addr: config.bind_addr.clone(),
            ..ServerConfig::default()
        },
        ports,
        credentials,
        Arc::new(SessionStore::default()),
    ))
}

fn load_demo_session() -> anyhow::Result<DemoSession> {
    serde_json::from_str(include_str!(
        "../../../fixtures/synthetic/demo-session.json"
    ))
    .context("fixtures/synthetic/demo-session.json must be valid synthetic demo data")
}

fn validate_loopback_bind(bind_addr: &str) -> Result<(), LaunchConfigError> {
    let socket: SocketAddr = bind_addr
        .parse()
        .map_err(|_| LaunchConfigError::InvalidBindAddress)?;
    if !socket.ip().is_loopback() {
        return Err(LaunchConfigError::NonLoopbackBind);
    }
    Ok(())
}

fn has_value(get_value: &impl Fn(&str) -> Option<String>, key: &str) -> bool {
    get_value(key).is_some_and(|value| !value.trim().is_empty())
}

async fn shutdown_signal() {
    if let Err(error) = tokio::signal::ctrl_c().await {
        eprintln!("failed to listen for shutdown signal: {error}");
    }
}

#[derive(Deserialize)]
struct DemoSession {
    subject: DemoSubject,
    events: Vec<DemoEvent>,
}

#[derive(Deserialize)]
struct DemoSubject {
    subject_id: String,
    display_code: String,
}

#[derive(Deserialize)]
struct DemoEvent {
    event_seq: u64,
    session_id: String,
    event_type: String,
    payload: serde_json::Value,
    occurred_at: DateTime<Utc>,
}

struct DemoLedger {
    events: Vec<FieldEvent>,
    subjects: Vec<SubjectSummary>,
}

struct EmptyLedger;

impl LedgerPort for EmptyLedger {
    fn list_subjects(&self) -> Vec<SubjectSummary> {
        Vec::new()
    }

    fn replay_events(&self, _session_id: &str, _last_event_id: Option<u64>) -> Vec<FieldEvent> {
        Vec::new()
    }
}

impl LedgerPort for DemoLedger {
    fn list_subjects(&self) -> Vec<SubjectSummary> {
        self.subjects.clone()
    }

    fn replay_events(&self, session_id: &str, last_event_id: Option<u64>) -> Vec<FieldEvent> {
        self.events
            .iter()
            .filter(|event| event.session_id == session_id)
            .filter(|event| last_event_id.is_none_or(|last_id| event.event_seq > last_id))
            .cloned()
            .collect()
    }
}

struct NoopEvidence;

impl EvidencePort for NoopEvidence {
    fn create_collection_session(
        &self,
        _input: CreateCollectionSessionInput,
    ) -> Result<(), EvidenceError> {
        Ok(())
    }

    fn commit_audio_chunk(
        &self,
        _input: CommitAudioChunkInput,
    ) -> Result<CommitAudioChunkAck, EvidenceError> {
        Err(EvidenceError::SessionNotFound)
    }

    fn stop_collection(&self, _input: StopCollectionInput) -> Result<(), EvidenceError> {
        Err(EvidenceError::SessionNotFound)
    }

    fn collection_summary(
        &self,
        _session_id: &str,
    ) -> Result<CollectionSessionSummary, EvidenceError> {
        Err(EvidenceError::SessionNotFound)
    }
}

struct NoopPolicy;
impl PolicyPort for NoopPolicy {}

struct NoopMemory;
impl MemoryPort for NoopMemory {}

struct NoopToolRegistry;
impl ToolRegistryPort for NoopToolRegistry {}

struct NoopAgentRuntime;
impl AgentRuntimePort for NoopAgentRuntime {}
