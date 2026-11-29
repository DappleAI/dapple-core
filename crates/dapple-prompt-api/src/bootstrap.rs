//! Operator bootstrap: create a user and an API token without the API.
//!
//! A freshly migrated database has no users, and every endpoint except health
//! and docs needs auth, so nobody can call `POST /api/api-tokens/` to get a
//! first token. This module is the way in. It is used by the `dapple-admin`
//! binary (`src/bin/dapple-admin.rs`) and talks to the database directly.
//!
//! **Safety model:** this code is only reachable by a process that already
//! holds database credentials, which grant far more than a token does. It is
//! deliberately not mounted on any HTTP route, so an unauthenticated caller of
//! a deployed server cannot mint tokens with it. Tests in
//! `tests/bootstrap_token_test.rs` pin both halves of that.

use crate::service::api_token_crypto;
use dapple_data::DbPool;
use dapple_data::model::api_tokens::{BootstrapApiTokenArgs, BootstrappedApiTokenModel};
use dapple_data::query::api_tokens::bootstrap_user_api_token;
use time::OffsetDateTime;

/// Default token name when the operator doesn't pass one.
pub const DEFAULT_TOKEN_NAME: &str = "bootstrap";

/// What the operator asked for.
#[derive(Clone, Debug)]
pub struct BootstrapTokenRequest {
    /// Email that identifies the user. Reused if a user already has it.
    pub email: String,
    /// Display name, used only when the user is created.
    pub user_name: Option<String>,
    /// Name for the token (1–255 chars, same rule as `POST /api/api-tokens/`).
    pub token_name: String,
    /// Optional lifetime; `None` means the token never expires.
    pub expires_in_secs: Option<u64>,
}

/// A freshly minted token. `token` is the only copy of the plaintext.
#[derive(Debug)]
pub struct BootstrappedToken {
    pub token: String,
    pub record: BootstrappedApiTokenModel,
}

#[derive(Debug, thiserror::Error)]
pub enum BootstrapError {
    #[error("{0}")]
    Invalid(String),
    #[error("database error: {0}")]
    Data(#[from] dapple_data::error::DataError),
}

/// Validate the request, generate a token with the same code the API uses,
/// and store the user, user bridge row and token hash in one statement.
pub async fn create_bootstrap_token(
    pool: &DbPool,
    req: BootstrapTokenRequest,
) -> Result<BootstrappedToken, BootstrapError> {
    let email = req.email.trim().to_string();
    if email.is_empty() || !email.contains('@') {
        return Err(BootstrapError::Invalid(format!(
            "'{}' is not an email address",
            req.email
        )));
    }
    if req.token_name.is_empty() || req.token_name.len() > 255 {
        return Err(BootstrapError::Invalid(
            "token name must be between 1 and 255 characters".to_string(),
        ));
    }
    let expires_at = match req.expires_in_secs {
        None => None,
        Some(0) => {
            return Err(BootstrapError::Invalid(
                "expiry must be at least 1 second".to_string(),
            ));
        }
        Some(secs) => {
            let secs = i64::try_from(secs)
                .map_err(|_| BootstrapError::Invalid("expiry is too large".to_string()))?;
            Some(OffsetDateTime::now_utc() + time::Duration::seconds(secs))
        }
    };

    let (token, token_hash) = api_token_crypto::generate_token();
    let token_prefix = api_token_crypto::token_prefix(&token);

    let record = bootstrap_user_api_token(
        pool,
        BootstrapApiTokenArgs {
            email,
            user_name: req.user_name.filter(|n| !n.trim().is_empty()),
            token_name: req.token_name,
            token_hash,
            token_prefix,
            expires_at,
        },
    )
    .await?;

    Ok(BootstrappedToken { token, record })
}
