use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use async_trait::async_trait;
use hippo_audio::{
    AsrError, AsrProvider, AsrRequest, AsrResult, DataBoundary, TranscriptionJob,
    TranscriptionQueue, TranscriptionStatus,
};
use hippo_domain::{ConsentScope, ConsentState};

#[derive(Clone, Debug, Default)]
struct CountingRemoteProvider {
    calls: Arc<AtomicUsize>,
}

impl CountingRemoteProvider {
    fn call_count(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

#[async_trait]
impl AsrProvider for CountingRemoteProvider {
    fn provider_id(&self) -> &'static str {
        "remote-test"
    }

    fn data_boundary(&self) -> DataBoundary {
        DataBoundary::ExternalService
    }

    async fn transcribe(&self, _request: AsrRequest) -> Result<AsrResult, AsrError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Err(AsrError::TransportUnavailable)
    }
}

fn test_queue(provider: CountingRemoteProvider) -> TranscriptionQueue {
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
async fn remote_asr_is_never_called_without_external_model_scope() {
    let remote = CountingRemoteProvider::default();
    let mut queue = test_queue(remote.clone());

    let result = queue.process_without_scope("recording-a").await.unwrap();

    assert_eq!(result.status, TranscriptionStatus::PendingConsent);
    assert_eq!(remote.call_count(), 0);
}
