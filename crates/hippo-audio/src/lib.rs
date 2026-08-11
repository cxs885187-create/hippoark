#![forbid(unsafe_code)]

pub mod local_whisper;
pub mod openai_compatible;
pub mod provider;
pub mod quality;
pub mod queue;

pub use local_whisper::{LocalWhisperConfig, LocalWhisperProvider, WhisperInvocation};
pub use openai_compatible::{AsrAuditRecord, OpenAiCompatibleConfig, OpenAiCompatibleProvider};
pub use provider::{
    AsrError, AsrInputKind, AsrProvider, AsrRequest, AsrResult, AsrSegment, DataBoundary,
};
pub use quality::{QualityAssessment, QualityDecision, QualitySignals, assess};
pub use queue::{
    TranscriptionJob, TranscriptionOutcome, TranscriptionQueue, TranscriptionQueueError,
    TranscriptionStatus,
};
