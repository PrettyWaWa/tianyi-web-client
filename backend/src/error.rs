use crate::driver::DriverError;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::json;

/// 统一 API 错误：响应体固定为 `{ "error": { "code": "...", "message": "..." } }`
#[derive(Debug, Clone)]
pub struct ApiError {
    pub status: StatusCode,
    pub code: &'static str,
    pub message: String,
}

impl ApiError {
    pub fn new(status: StatusCode, code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status,
            code,
            message: message.into(),
        }
    }

    pub fn invalid_input(message: impl Into<String>) -> Self {
        Self::new(StatusCode::BAD_REQUEST, "INVALID_INPUT", message)
    }

    pub fn not_found() -> Self {
        Self::new(StatusCode::NOT_FOUND, "NOT_FOUND", "接口不存在")
    }

    pub fn not_implemented(message: impl Into<String>) -> Self {
        Self::new(StatusCode::NOT_IMPLEMENTED, "NOT_IMPLEMENTED", message)
    }

    pub fn internal(err: impl std::fmt::Display) -> Self {
        Self::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "INTERNAL_ERROR",
            err.to_string(),
        )
    }
}

impl From<DriverError> for ApiError {
    fn from(e: DriverError) -> Self {
        match e {
            DriverError::AuthRequired => Self::new(
                StatusCode::UNAUTHORIZED,
                "AUTH_REQUIRED",
                "未登录或登录已过期，请先在设置页完成登录",
            ),
            DriverError::SessionExpired(m) => {
                Self::new(StatusCode::UNAUTHORIZED, "SESSION_EXPIRED", m)
            }
            DriverError::InvalidInput(m) => Self::new(StatusCode::BAD_REQUEST, "INVALID_INPUT", m),
            DriverError::LoginFailed(m) => Self::new(StatusCode::BAD_REQUEST, "LOGIN_FAILED", m),
            DriverError::LoginFlowMissing(m) => {
                Self::new(StatusCode::CONFLICT, "LOGIN_FLOW_MISSING", m)
            }
            DriverError::Upstream(m) => Self::new(StatusCode::BAD_GATEWAY, "UPSTREAM_ERROR", m),
            DriverError::Timeout(m) => {
                Self::new(StatusCode::GATEWAY_TIMEOUT, "UPSTREAM_TIMEOUT", m)
            }
            DriverError::Internal(m) => {
                Self::new(StatusCode::INTERNAL_SERVER_ERROR, "INTERNAL_ERROR", m)
            }
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let body = Json(json!({
            "error": { "code": self.code, "message": self.message }
        }));
        (self.status, body).into_response()
    }
}
