use async_trait::async_trait;

use crate::model_provider::{
    ModelProvider, ModelProviderError, ModelRequest, ModelResponse, ProviderBoundary,
};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OpenAiCompatibleConfig {
    pub endpoint: String,
    pub model: String,
    pub boundary: ProviderBoundary,
}

impl OpenAiCompatibleConfig {
    pub fn new(
        endpoint: impl Into<String>,
        model: impl Into<String>,
        boundary: ProviderBoundary,
    ) -> Self {
        Self {
            endpoint: endpoint.into(),
            model: model.into(),
            boundary,
        }
    }
}

#[derive(Clone, Debug)]
pub struct OpenAiCompatibleProvider {
    config: OpenAiCompatibleConfig,
    preflight_check_count: usize,
}

impl OpenAiCompatibleProvider {
    pub fn new(config: OpenAiCompatibleConfig) -> Self {
        Self {
            config,
            preflight_check_count: 0,
        }
    }

    pub fn config(&self) -> &OpenAiCompatibleConfig {
        &self.config
    }

    pub fn preflight_check_count(&self) -> usize {
        self.preflight_check_count
    }

    fn verify_preflight(&mut self, request: &ModelRequest) -> Result<(), ModelProviderError> {
        self.preflight_check_count += 1;

        if self.config.boundary != ProviderBoundary::ExternalService {
            return Ok(());
        }

        if !request.safety.external_model_consent_verified {
            return Err(ModelProviderError::ExternalConsentRequired);
        }
        if !request.safety.redaction_verified {
            return Err(ModelProviderError::RedactionProofRequired);
        }
        Ok(())
    }
}

#[async_trait]
impl ModelProvider for OpenAiCompatibleProvider {
    fn model_name(&self) -> &str {
        &self.config.model
    }

    async fn respond(
        &mut self,
        request: ModelRequest,
    ) -> Result<ModelResponse, ModelProviderError> {
        self.verify_preflight(&request)?;
        Err(ModelProviderError::TransportUnavailable)
    }
}
