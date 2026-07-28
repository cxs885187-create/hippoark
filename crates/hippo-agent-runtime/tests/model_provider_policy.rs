use hippo_agent_runtime::model_provider::{
    ModelProvider, ModelProviderError, ModelRequest, ModelResponse, ProviderBoundary,
    ProviderSafetyEnvelope, SessionDataClass,
};
use hippo_agent_runtime::providers::openai_compatible::{
    OpenAiCompatibleConfig, OpenAiCompatibleProvider,
};
use hippo_agent_runtime::providers::scripted::ScriptedProvider;

#[test]
fn openai_compatible_config_declares_boundary_instead_of_inferring_from_url() {
    let local_process = OpenAiCompatibleConfig::new(
        "https://api.example.test/v1",
        "local-grok",
        ProviderBoundary::LocalProcess,
    );
    let external_service = OpenAiCompatibleConfig::new(
        "http://127.0.0.1:8000/v1",
        "external-grok",
        ProviderBoundary::ExternalService,
    );

    assert_eq!(local_process.boundary, ProviderBoundary::LocalProcess);
    assert_eq!(external_service.boundary, ProviderBoundary::ExternalService);
}

#[tokio::test]
async fn external_service_requires_consent_scope_and_redaction_before_each_call() {
    let config = OpenAiCompatibleConfig::new(
        "http://127.0.0.1:8000/v1",
        "grok-compatible",
        ProviderBoundary::ExternalService,
    );
    let mut provider = OpenAiCompatibleProvider::new(config);

    let missing_consent = provider
        .respond(ModelRequest::synthetic_demo(
            "subject-a",
            "session-a",
            ProviderSafetyEnvelope::default(),
        ))
        .await
        .unwrap_err();
    assert_eq!(missing_consent, ModelProviderError::ExternalConsentRequired);

    let missing_redaction = provider
        .respond(ModelRequest::synthetic_demo(
            "subject-a",
            "session-a",
            ProviderSafetyEnvelope {
                external_model_consent_verified: true,
                redaction_verified: false,
            },
        ))
        .await
        .unwrap_err();
    assert_eq!(
        missing_redaction,
        ModelProviderError::RedactionProofRequired
    );
    assert_eq!(provider.preflight_check_count(), 2);
}

#[tokio::test]
async fn scripted_provider_rejects_real_subject_sessions_without_consuming_script() {
    let mut provider =
        ScriptedProvider::synthetic_demo(vec![ModelResponse::text("synthetic only")]);

    let error = provider
        .respond(ModelRequest::new(
            "subject-real",
            "session-real",
            SessionDataClass::RealSubject,
            ProviderSafetyEnvelope::local_only(),
        ))
        .await
        .unwrap_err();
    assert_eq!(
        error,
        ModelProviderError::ScriptedProviderForbiddenForRealSubject
    );
    assert_eq!(provider.consumed_response_count(), 0);

    let response = provider
        .respond(ModelRequest::synthetic_demo(
            "subject-synthetic",
            "session-demo",
            ProviderSafetyEnvelope::local_only(),
        ))
        .await
        .expect("synthetic demo may use scripted provider");
    assert_eq!(response, ModelResponse::text("synthetic only"));
}
