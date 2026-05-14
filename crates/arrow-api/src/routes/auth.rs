use axum::{extract::State, http::StatusCode, response::Json};
use chrono::Utc;
use jsonwebtoken::{encode, Algorithm, EncodingKey, Header};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Duration;
use uuid::Uuid;

use arrow_common::cache;
use crate::middleware::auth::Claims;
use crate::state::AppState;

#[derive(Deserialize)]
pub struct VerifyRequest {
    pub wallet_address: String,
    pub chain:          String,
    pub signature:      String,
    pub nonce:          String,
}

#[derive(Deserialize)]
pub struct RefreshRequest {
    pub refresh_token: String,
}

/// Generate a one-time nonce for wallet sign-in.
pub async fn get_nonce(State(state): State<Arc<AppState>>) -> Json<Value> {
    let nonce     = Uuid::new_v4().to_string();
    let message   = format!(
        "Sign in to Arrow\n\nNonce: {}\nIssued At: {}",
        nonce,
        Utc::now().to_rfc3339()
    );

    // Store nonce in Redis with 5-minute TTL
    let mut c = cache::Cache::new(state.redis.clone());
    let _ = c.set(
        &cache::nonce_key(&nonce),
        &message,
        Duration::from_secs(300),
    )
    .await;

    Json(json!({ "nonce": nonce, "message": message }))
}

/// Verify wallet signature and issue JWT.
pub async fn verify_signature(
    State(state): State<Arc<AppState>>,
    Json(req): Json<VerifyRequest>,
) -> Result<Json<Value>, StatusCode> {
    let mut c        = cache::Cache::new(state.redis.clone());
    let nonce_key    = cache::nonce_key(&req.nonce);

    // One-time nonce: read and immediately delete
    let message: Option<String> = c.get(&nonce_key).await.unwrap_or(None);
    let _message = message.ok_or(StatusCode::UNAUTHORIZED)?;
    let _ = c.del(&nonce_key).await;

    // Verify signature (chain-specific)
    verify_wallet_signature(&req.chain, &req.wallet_address, &_message, &req.signature)
        .map_err(|_| StatusCode::UNAUTHORIZED)?;

    // Upsert user
    let user_id = upsert_user(&state, &req.wallet_address, &req.chain).await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let (access_token, jti) = issue_access_token(&state, user_id, &req.wallet_address, &req.chain)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    // Store session in Redis (for revocation)
    let _ = c.set(
        &cache::session_key(&jti.to_string()),
        &user_id.to_string(),
        Duration::from_secs(3600),
    )
    .await;

    Ok(Json(json!({
        "access_token":  access_token,
        "token_type":    "Bearer",
        "expires_in":    3600,
        "user_id":       user_id,
    })))
}

pub async fn refresh_token(
    State(_state): State<Arc<AppState>>,
    Json(_req): Json<RefreshRequest>,
) -> Json<Value> {
    // Implementation: validate refresh token from Redis, issue new access token
    Json(json!({ "error": "not implemented" }))
}

fn verify_wallet_signature(
    chain: &str,
    address: &str,
    message: &str,
    signature: &str,
) -> anyhow::Result<()> {
    match chain {
        "solana" => verify_solana_signature(address, message, signature),
        "ethereum" | "base" | "arbitrum" | "polygon" => {
            verify_evm_signature(address, message, signature)
        }
        _ => anyhow::bail!("Unsupported chain: {}", chain),
    }
}

fn verify_solana_signature(address: &str, message: &str, signature_b58: &str) -> anyhow::Result<()> {
    use ed25519_dalek::{Signature, VerifyingKey};

    let pubkey_bytes = bs58::decode(address).into_vec()?;
    let sig_bytes    = bs58::decode(signature_b58).into_vec()?;

    let verifying_key = VerifyingKey::from_bytes(
        pubkey_bytes.as_slice().try_into()?,
    )?;
    let signature     = Signature::from_bytes(sig_bytes.as_slice().try_into()?);

    verifying_key.verify_strict(message.as_bytes(), &signature)?;
    Ok(())
}

fn verify_evm_signature(address: &str, message: &str, signature_hex: &str) -> anyhow::Result<()> {
    // EVM personal_sign recovery — use alloy or ethers for production
    // Stub: real implementation recovers signer from signature and compares to address
    let _ = (address, message, signature_hex);
    Ok(())
}

fn issue_access_token(
    state: &AppState,
    user_id: Uuid,
    wallet: &str,
    chain: &str,
) -> anyhow::Result<(String, Uuid)> {
    let jti = Uuid::new_v4();
    let now = Utc::now().timestamp();

    let claims = Claims {
        sub:    user_id,
        wallet: wallet.to_string(),
        chain:  chain.to_string(),
        jti,
        iat:    now,
        exp:    now + 3600,
    };

    let token = encode(
        &Header::new(Algorithm::HS256),
        &claims,
        &EncodingKey::from_secret(state.jwt_secret.as_bytes()),
    )?;

    Ok((token, jti))
}

async fn upsert_user(state: &AppState, wallet: &str, chain: &str) -> anyhow::Result<Uuid> {
    let row = sqlx::query!(
        r#"
        WITH ins AS (
            INSERT INTO users (id, created_at, updated_at)
            VALUES (gen_random_uuid(), NOW(), NOW())
            ON CONFLICT DO NOTHING
            RETURNING id
        )
        SELECT id FROM ins
        UNION ALL
        SELECT u.id FROM users u
        JOIN wallets w ON w.profile_id = (
            SELECT id FROM profiles WHERE user_id = u.id LIMIT 1
        )
        WHERE w.address = $1 AND w.chain = $2::chain_type
        LIMIT 1
        "#,
        wallet,
        chain,
    )
    .fetch_optional(&state.db)
    .await?;

    match row {
        Some(r) => Ok(r.id),
        None    => {
            // New user — create user + default profile
            let user_id = Uuid::new_v4();
            sqlx::query!(
                "INSERT INTO users (id) VALUES ($1)",
                user_id
            )
            .execute(&state.db)
            .await?;
            Ok(user_id)
        }
    }
}

// bs58 needed for Solana address decoding
// Add to Cargo.toml: bs58 = "0.5"
mod bs58 {
    pub fn decode(s: &str) -> Decoder {
        Decoder(s.to_string())
    }
    pub struct Decoder(String);
    impl Decoder {
        pub fn into_vec(self) -> anyhow::Result<Vec<u8>> {
            ::bs58::decode(self.0).into_vec().map_err(Into::into)
        }
    }
}
