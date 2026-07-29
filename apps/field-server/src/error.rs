use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde::Serialize;

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct ErrorBody {
    pub code: &'static str,
    pub message_zh: &'static str,
    pub request_id: String,
    pub retryable: bool,
    pub field_errors: Vec<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ApiError {
    status: StatusCode,
    body: ErrorBody,
}

impl ApiError {
    pub fn unauthorized() -> Self {
        Self {
            status: StatusCode::UNAUTHORIZED,
            body: ErrorBody {
                code: "unauthorized",
                message_zh: "需要研究员登录",
                request_id: "local-request".to_string(),
                retryable: false,
                field_errors: Vec::new(),
            },
        }
    }

    pub fn bad_request(message_zh: &'static str) -> Self {
        Self {
            status: StatusCode::BAD_REQUEST,
            body: ErrorBody {
                code: "bad_request",
                message_zh,
                request_id: "local-request".to_string(),
                retryable: false,
                field_errors: Vec::new(),
            },
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.status, Json(self.body)).into_response()
    }
}
