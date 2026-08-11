use std::sync::Arc;

use async_trait::async_trait;
use hippo_audio::{
    AsrError, AsrProvider, AsrRequest, AsrResult, DataBoundary, TranscriptionJob,
    TranscriptionQueue, TranscriptionStatus,
};
use hippo_domain::{ConsentScope, ConsentState};

#[derive(Clone, Copy, Debug, Default)]
struct UnavailableProvider;

#[async_trait]
impl AsrProvider for UnavailableProvider {
    fn provider_id(&self) -> &'static str {
        "unavailable-test"
    }

    fn data_boundary(&self) -> DataBoundary {
        DataBoundary::LocalProcess
    }

    async fn transcribe(&self, _request: AsrRequest) -> Result<AsrResult, AsrError> {
        Err(AsrError::ProviderUnavailable)
    }
}

fn test_queue(provider: impl AsrProvider + 'static) -> TranscriptionQueue {
    let mut queue = TranscriptionQueue::new(Arc::new(provider));
    queue
        .enqueue(TranscriptionJob::new(
            "recording-a",
            "subject-a",
            vec![0x01, 0x02, 0x03],
            ConsentState::active([ConsentScope::AudioRecording, ConsentScope::Transcription]),
        ))
        .unwrap();
    queue
}

#[tokio::test]
async fn unavailable_asr_keeps_job_pending_and_audio_committed() {
    let mut queue = test_queue(UnavailableProvider);

    let result = queue.process("recording-a").await.unwrap();

    assert_eq!(result.status, TranscriptionStatus::PendingProvider);
    assert!(queue.evidence_exists("recording-a"));
}
