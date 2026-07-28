use std::collections::VecDeque;

use async_trait::async_trait;

use crate::model_provider::{
    ModelProvider, ModelProviderError, ModelRequest, ModelResponse, SessionDataClass,
};

#[derive(Clone, Debug)]
pub struct ScriptedProvider {
    responses: VecDeque<ModelResponse>,
    seen_requests: Vec<ModelRequest>,
    consumed_response_count: usize,
    model_name: String,
}

impl ScriptedProvider {
    pub fn synthetic_demo(responses: Vec<ModelResponse>) -> Self {
        Self {
            responses: responses.into(),
            seen_requests: Vec::new(),
            consumed_response_count: 0,
            model_name: "scripted:synthetic-demo".to_string(),
        }
    }

    pub fn consumed_response_count(&self) -> usize {
        self.consumed_response_count
    }

    pub fn seen_requests(&self) -> &[ModelRequest] {
        &self.seen_requests
    }
}

#[async_trait]
impl ModelProvider for ScriptedProvider {
    fn model_name(&self) -> &str {
        &self.model_name
    }

    async fn respond(
        &mut self,
        request: ModelRequest,
    ) -> Result<ModelResponse, ModelProviderError> {
        if request.data_class == SessionDataClass::RealSubject {
            return Err(ModelProviderError::ScriptedProviderForbiddenForRealSubject);
        }

        self.seen_requests.push(request);
        let response = self
            .responses
            .pop_front()
            .ok_or(ModelProviderError::ScriptExhausted)?;
        self.consumed_response_count += 1;
        Ok(response)
    }
}
