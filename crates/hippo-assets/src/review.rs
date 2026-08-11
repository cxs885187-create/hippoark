use super::SourceSpan;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum StreamStatusKind {
    Succeeded,
    Failed,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AssetStreamStatus {
    job_id: String,
    kind: StreamStatusKind,
    reason: Option<String>,
}

impl AssetStreamStatus {
    pub fn succeeded(job_id: impl Into<String>) -> Self {
        Self {
            job_id: job_id.into(),
            kind: StreamStatusKind::Succeeded,
            reason: None,
        }
    }

    pub fn failed(job_id: impl Into<String>, reason: impl Into<String>) -> Self {
        Self {
            job_id: job_id.into(),
            kind: StreamStatusKind::Failed,
            reason: Some(reason.into()),
        }
    }

    pub fn job_id(&self) -> &str {
        &self.job_id
    }

    pub fn is_failed(&self) -> bool {
        matches!(self.kind, StreamStatusKind::Failed)
    }

    pub fn is_succeeded(&self) -> bool {
        matches!(self.kind, StreamStatusKind::Succeeded)
    }

    pub fn can_retry_independently(&self) -> bool {
        self.is_failed()
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TurnAcceptedForMemory {
    turn_id: String,
    source_spans: Vec<SourceSpan>,
}

impl TurnAcceptedForMemory {
    pub fn synthetic(turn_id: impl Into<String>, source_spans: Vec<SourceSpan>) -> Self {
        Self {
            turn_id: turn_id.into(),
            source_spans,
        }
    }

    pub fn turn_id(&self) -> &str {
        &self.turn_id
    }

    pub fn source_spans(&self) -> &[SourceSpan] {
        &self.source_spans
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProcessedTurnJobs {
    pub accepted_turn: TurnAcceptedForMemory,
    pub asset: AssetStreamStatus,
    pub analysis: AssetStreamStatus,
}

pub fn process_asset_and_analysis_jobs(
    accepted_turn: TurnAcceptedForMemory,
    asset: AssetStreamStatus,
    analysis: AssetStreamStatus,
) -> ProcessedTurnJobs {
    ProcessedTurnJobs {
        accepted_turn,
        asset,
        analysis,
    }
}
