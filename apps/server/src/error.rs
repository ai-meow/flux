use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
};

pub enum AppError {
    NotFound,
    /// Not signed in.
    Unauthorized,
    /// Signed in, but not allowed.
    Forbidden,
    BadRequest(&'static str),
    Conflict(&'static str),
    TooManyRequests,
    Internal(anyhow::Error),
}

impl<E: Into<anyhow::Error>> From<E> for AppError {
    fn from(e: E) -> Self {
        Self::Internal(e.into())
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        match self {
            Self::NotFound => (StatusCode::NOT_FOUND, "not found").into_response(),
            Self::Unauthorized => (StatusCode::UNAUTHORIZED, "sign in first").into_response(),
            Self::Forbidden => (StatusCode::FORBIDDEN, "not allowed").into_response(),
            Self::BadRequest(msg) => (StatusCode::BAD_REQUEST, msg).into_response(),
            Self::Conflict(msg) => (StatusCode::CONFLICT, msg).into_response(),
            Self::TooManyRequests => {
                (StatusCode::TOO_MANY_REQUESTS, "too many attempts, wait a minute").into_response()
            }
            // Details stay in the log: an error message can carry paths or addresses.
            Self::Internal(e) => {
                tracing::error!("{e:#}");
                (StatusCode::INTERNAL_SERVER_ERROR, "internal error").into_response()
            }
        }
    }
}

pub type ApiResult<T> = Result<T, AppError>;
