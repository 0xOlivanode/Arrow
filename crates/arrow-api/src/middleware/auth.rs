use axum::{
    body::Body,
    extract::{Request, State},
    http::{HeaderMap, StatusCode},
    middleware::Next,
    response::{IntoResponse, Json, Response},
};
use jsonwebtoken::{decode, Algorithm, DecodingKey, Validation};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use uuid::Uuid;

use crate::state::AppState;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Claims {
    pub sub:    Uuid,    // user_id
    pub wallet: String,
    pub chain:  String,
    pub jti:    Uuid,    // unique token ID for revocation
    pub exp:    i64,
    pub iat:    i64,
}

#[derive(Debug, Clone)]
pub struct AuthUser {
    pub user_id:    Uuid,
    pub wallet:     String,
    pub chain:      String,
    pub token_id:   Uuid,
}

pub async fn require_auth(
    State(state): State<Arc<AppState>>,
    mut request: Request<Body>,
    next: Next,
) -> Response {
    match extract_auth(&state, request.headers()).await {
        Ok(auth_user) => {
            request.extensions_mut().insert(auth_user);
            next.run(request).await
        }
        Err(status) => {
            (status, Json(serde_json::json!({ "error": "Unauthorized" }))).into_response()
        }
    }
}

async fn extract_auth(state: &AppState, headers: &HeaderMap) -> Result<AuthUser, StatusCode> {
    let auth_header = headers
        .get("Authorization")
        .and_then(|v| v.to_str().ok())
        .ok_or(StatusCode::UNAUTHORIZED)?;

    let token = auth_header
        .strip_prefix("Bearer ")
        .ok_or(StatusCode::UNAUTHORIZED)?;

    let claims = decode::<Claims>(
        token,
        &DecodingKey::from_secret(state.jwt_secret.as_bytes()),
        &Validation::new(Algorithm::HS256),
    )
    .map_err(|_| StatusCode::UNAUTHORIZED)?
    .claims;

    // Verify token hasn't been revoked (jti check in Redis)
    let session_key = arrow_common::cache::session_key(&claims.jti.to_string());
    let mut redis = state.redis.clone();
    let exists: bool = redis::cmd("EXISTS")
        .arg(&session_key)
        .query_async(&mut redis)
        .await
        .unwrap_or(false);

    if !exists {
        return Err(StatusCode::UNAUTHORIZED);
    }

    Ok(AuthUser {
        user_id:  claims.sub,
        wallet:   claims.wallet,
        chain:    claims.chain,
        token_id: claims.jti,
    })
}
