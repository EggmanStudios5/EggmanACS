use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde::Serialize;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum AppError {
    #[error("{0}")]
    BadRequest(String),

    #[error("Validation failed")]
    Validation(Vec<String>),

    #[error("Authentication required or invalid credentials")]
    Unauthorized,

    #[error("You do not have permission to perform this action")]
    Forbidden,

    #[error("{0}")]
    NotFound(String),

    #[error("{0}")]
    Conflict(String),

    #[error("Too many requests; please retry later")]
    RateLimited { retry_after_secs: u64 },

    #[error("Database error: {0}")]
    Database(#[from] sqlx::Error),

    #[error("Internal server error: {0}")]
    Internal(String),
}

#[derive(Serialize)]
struct ErrorEnvelope {
    error: ErrorBody,
}

#[derive(Serialize)]
struct ErrorBody {
    code: &'static str,
    message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    details: Option<Vec<String>>,
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        match self {
            AppError::BadRequest(msg) => (
                StatusCode::BAD_REQUEST,
                Json(ErrorEnvelope {
                    error: ErrorBody {
                        code: "bad_request",
                        message: msg,
                        details: None,
                    },
                }),
            )
                .into_response(),
            AppError::Validation(details) => (
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(ErrorEnvelope {
                    error: ErrorBody {
                        code: "validation_error",
                        message: "One or more fields failed validation".to_string(),
                        details: Some(details),
                    },
                }),
            )
                .into_response(),
            AppError::Unauthorized => (
                StatusCode::UNAUTHORIZED,
                Json(ErrorEnvelope {
                    error: ErrorBody {
                        code: "unauthorized",
                        message: "Authentication required or credentials are invalid".to_string(),
                        details: None,
                    },
                }),
            )
                .into_response(),
            AppError::Forbidden => (
                StatusCode::FORBIDDEN,
                Json(ErrorEnvelope {
                    error: ErrorBody {
                        code: "forbidden",
                        message: "Insufficient permissions for this action".to_string(),
                        details: None,
                    },
                }),
            )
                .into_response(),
            AppError::NotFound(msg) => (
                StatusCode::NOT_FOUND,
                Json(ErrorEnvelope {
                    error: ErrorBody {
                        code: "not_found",
                        message: msg,
                        details: None,
                    },
                }),
            )
                .into_response(),
            AppError::Conflict(msg) => (
                StatusCode::CONFLICT,
                Json(ErrorEnvelope {
                    error: ErrorBody {
                        code: "conflict",
                        message: msg,
                        details: None,
                    },
                }),
            )
                .into_response(),
            AppError::RateLimited { retry_after_secs } => {
                let mut resp = (
                    StatusCode::TOO_MANY_REQUESTS,
                    Json(ErrorEnvelope {
                        error: ErrorBody {
                            code: "rate_limited",
                            message: "Too many requests; please try again shortly".to_string(),
                            details: None,
                        },
                    }),
                )
                    .into_response();
                if let Ok(val) = axum::http::HeaderValue::from_str(&retry_after_secs.to_string()) {
                    resp.headers_mut()
                        .insert(axum::http::header::RETRY_AFTER, val);
                }
                resp
            }
            AppError::Database(err) => {
                if let sqlx::Error::Database(db_err) = &err {
                    let code = db_err.code().unwrap_or_default();
                    if code == "2067" || code == "1555" {
                        return (
                            StatusCode::CONFLICT,
                            Json(ErrorEnvelope {
                                error: ErrorBody {
                                    code: "conflict",
                                    message: "A record with that unique value already exists"
                                        .to_string(),
                                    details: None,
                                },
                            }),
                        )
                            .into_response();
                    }
                    if code == "787" || code == "1811" {
                        return (
                            StatusCode::BAD_REQUEST,
                            Json(ErrorEnvelope {
                                error: ErrorBody {
                                    code: "foreign_key_violation",
                                    message: "Referenced resource does not exist or cannot be removed"
                                        .to_string(),
                                    details: None,
                                },
                            }),
                        )
                            .into_response();
                    }
                }
                tracing::error!(error = %err, "Database operation failed");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(ErrorEnvelope {
                        error: ErrorBody {
                            code: "internal_error",
                            message: "An internal database error occurred".to_string(),
                            details: None,
                        },
                    }),
                )
                    .into_response()
            }
            AppError::Internal(msg) => {
                tracing::error!(detail = %msg, "Internal server error");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(ErrorEnvelope {
                        error: ErrorBody {
                            code: "internal_error",
                            message: "An internal server error occurred".to_string(),
                            details: None,
                        },
                    }),
                )
                    .into_response()
            }
        }
    }
}
