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
        Self::new(
            StatusCode::UNAUTHORIZED,
            "unauthorized",
            "需要研究员登录",
            false,
        )
    }

    pub fn bad_request(message_zh: &'static str) -> Self {
        Self::new(StatusCode::BAD_REQUEST, "bad_request", message_zh, false)
    }

    pub fn conflict(message_zh: &'static str) -> Self {
        Self::new(StatusCode::CONFLICT, "conflict", message_zh, false)
    }

    pub fn payload_too_large(message_zh: &'static str) -> Self {
        Self::new(
            StatusCode::PAYLOAD_TOO_LARGE,
            "payload_too_large",
            message_zh,
            false,
        )
    }

    pub fn internal(message_zh: &'static str) -> Self {
        Self::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal_error",
            message_zh,
            true,
        )
    }

    fn new(
        status: StatusCode,
        code: &'static str,
        message_zh: &'static str,
        retryable: bool,
    ) -> Self {
        Self {
            status,
            body: ErrorBody {
                code,
                message_zh,
                request_id: "local-request".to_string(),
                retryable,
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
