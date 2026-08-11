use hippo_audio::{
    AsrError, AsrInputKind, AsrProvider, AsrRequest, DataBoundary, OpenAiCompatibleConfig,
    OpenAiCompatibleProvider,
};
use hippo_domain::{ConsentScope, ConsentState};

#[tokio::test]
async fn remote_provider_rejects_raw_audio_without_capture_and_transcription_consent() {
    let provider = OpenAiCompatibleProvider::new(OpenAiCompatibleConfig::new(
        "https://example.invalid/v1/audio/transcriptions",
        "asr-test",
        DataBoundary::ExternalService,
    ));
    let request = AsrRequest::new(
        "recording-a",
        "subject-a",
        vec![0x01, 0x02, 0x03],
        ConsentState::active([ConsentScope::ExternalModel]),
    );

    let error = provider.transcribe(request).await.unwrap_err();

    assert_eq!(error, AsrError::ExternalConsentRequired);
    let audit_log = provider.audit_log();
    assert_eq!(audit_log.len(), 1);
    assert_eq!(audit_log[0].data_type, AsrInputKind::RawAudio);
    assert_eq!(audit_log[0].subject_id, "subject-a");
    assert!(!audit_log[0].request_hash.is_empty());
}

#[tokio::test]
async fn remote_provider_allows_authorized_desensitized_text_to_transport_boundary() {
    let provider = OpenAiCompatibleProvider::new(OpenAiCompatibleConfig::new(
        "https://example.invalid/v1/audio/transcriptions",
        "asr-test",
        DataBoundary::ExternalService,
    ));
    let request = AsrRequest::new(
        "recording-a",
        "subject-a",
        b"[redacted transcript seed]".to_vec(),
        ConsentState::active([ConsentScope::ExternalModel, ConsentScope::Transcription]),
    )
    .with_input_kind(AsrInputKind::DesensitizedText);

    let error = provider.transcribe(request).await.unwrap_err();

    assert_eq!(error, AsrError::TransportUnavailable);
    assert_eq!(provider.audit_log().len(), 1);
}
