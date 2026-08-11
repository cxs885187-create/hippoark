use std::sync::Arc;

use async_trait::async_trait;
use hippo_audio::{
    AsrError, AsrProvider, AsrRequest, AsrResult, AsrSegment, DataBoundary, QualityDecision,
    QualitySignals, TranscriptionJob, TranscriptionQueue, TranscriptionStatus, assess,
};
use hippo_domain::{ConsentScope, ConsentState};

#[derive(Clone, Copy, Debug, Default)]
struct LowQualityProvider;

#[async_trait]
impl AsrProvider for LowQualityProvider {
    fn provider_id(&self) -> &'static str {
        "low-quality-test"
    }

    fn data_boundary(&self) -> DataBoundary {
        DataBoundary::LocalProcess
    }

    async fn transcribe(&self, request: AsrRequest) -> Result<AsrResult, AsrError> {
        let quality_signals = QualitySignals {
            low_volume: true,
            long_silence: false,
            truncated: false,
            confidence: 0.21,
        };

        Ok(AsrResult::new(
            self.provider_id(),
            "thinking...",
            quality_signals.confidence,
            request.request_hash(self.provider_id()),
        )
        .with_segments(vec![AsrSegment::new(0, 1_200, "thinking...", 0.21)])
        .with_language_tag("zh-CN")
        .with_quality_signals(quality_signals))
    }
}

#[tokio::test]
async fn low_quality_transcript_requires_human_review() {
    let mut queue = TranscriptionQueue::new(Arc::new(LowQualityProvider));
    queue
        .enqueue(TranscriptionJob::new(
            "recording-low-quality",
            "subject-a",
            vec![0x01, 0x02, 0x03],
            ConsentState::active([ConsentScope::AudioRecording, ConsentScope::Transcription]),
        ))
        .unwrap();

    let result = queue.process("recording-low-quality").await.unwrap();

    assert_eq!(result.status, TranscriptionStatus::ReviewRequired);
    assert_eq!(
        result.quality.unwrap().decision,
        QualityDecision::HumanReview
    );
    assert!(result.request_hash.is_some());
}

#[test]
fn invalid_confidence_requires_review() {
    for confidence in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -0.01, 1.01] {
        let assessment = assess(QualitySignals {
            low_volume: false,
            long_silence: false,
            truncated: false,
            confidence,
        });

        assert_eq!(assessment.decision, QualityDecision::HumanReview);
    }
}
