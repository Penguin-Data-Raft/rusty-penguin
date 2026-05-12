//! Health check endpoint

use axum::{http::StatusCode, Json};
use serde_json::{json, Value};

pub async fn health_check() -> (StatusCode, Json<Value>) {
    (
        StatusCode::OK,
        Json(json!({
            "status": "healthy",
            "service": "penguin",
            "version": env!("CARGO_PKG_VERSION")
        })),
    )
}
