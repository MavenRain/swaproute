//! API error type and HTTP response mapping.

use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde::Serialize;
use swaproute_persist::PersistError;
use swaproute_router::RouterError;

use crate::dto::ParseError;

/// Top-level API error.
#[derive(Debug)]
pub enum ApiError {
    /// Malformed request body or parameters.
    BadRequest(ParseError),
    /// The router was unable to produce a quote.
    Router(RouterError),
    /// A persistence-layer operation failed.
    Persist(PersistError),
    /// The `/history` endpoint was called but no database is attached.
    PersistDisabled,
}

impl From<ParseError> for ApiError {
    fn from(err: ParseError) -> Self {
        Self::BadRequest(err)
    }
}

impl From<RouterError> for ApiError {
    fn from(err: RouterError) -> Self {
        Self::Router(err)
    }
}

impl From<PersistError> for ApiError {
    fn from(err: PersistError) -> Self {
        Self::Persist(err)
    }
}

impl core::fmt::Display for ApiError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::BadRequest(err) => write!(f, "{err}"),
            Self::Router(err) => write!(f, "{err}"),
            Self::Persist(err) => write!(f, "{err}"),
            Self::PersistDisabled => write!(f, "history endpoint disabled: no database configured"),
        }
    }
}

impl std::error::Error for ApiError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::BadRequest(err) => Some(err),
            Self::Router(err) => Some(err),
            Self::Persist(err) => Some(err),
            Self::PersistDisabled => None,
        }
    }
}

#[derive(Debug, Serialize)]
struct ErrorBody {
    error: String,
    message: String,
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, code) = match &self {
            Self::BadRequest(_) => (StatusCode::BAD_REQUEST, "bad_request"),
            Self::Router(router_err) => match router_err {
                RouterError::NoRouteFound { .. } =>
                    (StatusCode::NOT_FOUND, "no_route_found"),
                RouterError::PoolNotFound { .. } =>
                    (StatusCode::INTERNAL_SERVER_ERROR, "pool_not_found"),
                RouterError::Domain(_) =>
                    (StatusCode::UNPROCESSABLE_ENTITY, "domain_error"),
            },
            Self::Persist(_) =>
                (StatusCode::INTERNAL_SERVER_ERROR, "persist_error"),
            Self::PersistDisabled =>
                (StatusCode::SERVICE_UNAVAILABLE, "persist_disabled"),
        };
        let body = ErrorBody {
            error: code.to_string(),
            message: self.to_string(),
        };
        (status, Json(body)).into_response()
    }
}
