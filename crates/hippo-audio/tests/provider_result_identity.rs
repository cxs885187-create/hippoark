use std::sync::Arc;

use async_trait::async_trait;
use hippo_audio::{
    AsrError, AsrProvider, AsrRequest, AsrResult, DataBoundary, QualitySignals, TranscriptionJob,
    TranscriptionQueue, TranscriptionStatus,
};
use hippo_domain::{ConsentScope, ConsentState};

#[derive(Clone, Copy, Debug, Default)]
struct MismatchedProvider;

#[async_trait]
impl AsrProvider for MismatchedProvider {
    fn provider_id(&self) -> &'static str {
        "identity-test"
    }

    fn data_boundary(&self) -> DataBoundary {
        DataBoundary::LocalProcess
    }

    async fn transcribe(&self, _request: AsrRequest) -> Result<AsrResult, AsrError> {
        Ok(AsrResult::new(
            "stale-provider",
            "safe looking text",
            0.98,
            "wrong-request-hash",
        )
        .with_quality_signals(QualitySignals {
            low_volume: false,
            long_silence: false,
            truncated: false,
            confidence: 0.98,
        }))
    }
}

#[tokio::test]
async fn mismatched_provider_result_cannot_be_marked_draft_ready() {
    let mut queue = TranscriptionQueue::new(Arc::new(MismatchedProvider));
    queue
        .enqueue(TranscriptionJob::new(
            "recording-a",
            "subject-a",
            vec![0x01, 0x02, 0x03],
            ConsentState::active([ConsentScope::AudioRecording, ConsentScope::Transcription]),
        ))
        .unwrap();

    let result = queue.process("recording-a").await.unwrap();

    assert_eq!(result.status, TranscriptionStatus::ReviewRequired);
    assert!(result.result.is_none());
    assert!(result.request_hash.is_some());
}
