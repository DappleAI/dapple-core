//! The operator bootstrap path (`dapple-admin create-token`): one call on a
//! freshly migrated database yields a working API token, and nothing about it
//! is reachable over HTTP by an unauthenticated caller.
//!
//! Each test gets its own brand-new database, auto-migrated from zero, so the
//! "no users yet" starting point is real, not simulated.

use dapple_data::DbPool;
use dapple_prompt_api::bootstrap::{BootstrapError, BootstrapTokenRequest, create_bootstrap_token};
use dapple_prompt_api::build_app;
use reqwest::StatusCode;
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use tokio::net::TcpListener;

fn request(email: &str) -> BootstrapTokenRequest {
    BootstrapTokenRequest {
        email: email.to_string(),
        user_name: Some("Example User".to_string()),
        token_name: "quickstart".to_string(),
        expires_in_secs: None,
    }
}

async fn serve(pool: PgPool) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let base_url = format!("http://{}", listener.local_addr().unwrap());
    let app = build_app(&listener, DbPool::from_pool(pool)).await;
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    base_url
}

async fn count(pool: &PgPool, sql: &'static str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(pool).await.expect(sql)
}

/// On an empty database: creates the user, the bridge row, the human
/// principal and the token, and the token authenticates a real request.
#[sqlx::test(migrations = "./../dapple-data/migrations")]
async fn bootstrap_on_fresh_db_yields_working_token(pool: PgPool) {
    assert_eq!(count(&pool, "SELECT COUNT(*) FROM auth.users").await, 0);

    let db = DbPool::from_pool(pool.clone());
    let minted = create_bootstrap_token(&db, request("me@example.com"))
        .await
        .expect("bootstrap token");

    assert!(minted.record.user_created);
    // Same shape the API mints: dpl_ + base64url(32 bytes), 47 chars.
    assert!(minted.token.starts_with("dpl_"));
    assert_eq!(minted.token.len(), 47);
    assert_eq!(minted.record.token_prefix, &minted.token[..8]);
    assert_eq!(minted.record.name, "quickstart");
    assert!(minted.record.expires_at.is_none());

    // Persisted state, checked in SQL rather than trusting the return value.
    let (name, email): (Option<String>, Option<String>) =
        sqlx::query_as("SELECT name, email FROM auth.users")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(name.as_deref(), Some("Example User"));
    assert_eq!(email.as_deref(), Some("me@example.com"));
    assert_eq!(
        count(&pool, "SELECT COUNT(*) FROM rev.user_details").await,
        1
    );
    assert_eq!(
        count(&pool, "SELECT COUNT(*) FROM rev.human_principals").await,
        1,
        "the user_details trigger should create the human principal"
    );
    let stored_hash: Vec<u8> = sqlx::query_scalar("SELECT token_hash FROM web.api_tokens")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(
        stored_hash,
        Sha256::digest(minted.token.as_bytes()).to_vec()
    );

    // The token works against a running API.
    let base_url = serve(pool).await;
    let client = reqwest::Client::new();
    let resp = client
        .get(format!("{base_url}/api/guides/?query=all"))
        .bearer_auth(&minted.token)
        .send()
        .await
        .unwrap();
    assert_eq!(
        resp.status(),
        StatusCode::OK,
        "{}",
        resp.text().await.unwrap()
    );
}

/// Running it again for the same email reuses the user and adds a token;
/// both tokens are valid.
#[sqlx::test(migrations = "./../dapple-data/migrations")]
async fn bootstrap_reuses_existing_user_by_email(pool: PgPool) {
    let db = DbPool::from_pool(pool.clone());
    let first = create_bootstrap_token(&db, request("me@example.com"))
        .await
        .unwrap();
    let mut again = request("me@example.com");
    again.token_name = "second".to_string();
    again.expires_in_secs = Some(3600);
    let second = create_bootstrap_token(&db, again).await.unwrap();

    assert!(first.record.user_created);
    assert!(!second.record.user_created);
    assert_eq!(first.record.user_id, second.record.user_id);
    assert!(second.record.expires_at.is_some());
    assert_ne!(first.token, second.token);
    assert_eq!(count(&pool, "SELECT COUNT(*) FROM auth.users").await, 1);
    assert_eq!(
        count(&pool, "SELECT COUNT(*) FROM rev.user_details").await,
        1
    );
    assert_eq!(count(&pool, "SELECT COUNT(*) FROM web.api_tokens").await, 2);

    // A user that predates the bootstrap (no bridge row yet) is adopted.
    sqlx::query("INSERT INTO auth.users (name, email) VALUES ('Pre', 'pre@example.com')")
        .execute(&pool)
        .await
        .unwrap();
    let adopted = create_bootstrap_token(&db, request("pre@example.com"))
        .await
        .unwrap();
    assert!(!adopted.record.user_created);
    assert_eq!(
        count(&pool, "SELECT COUNT(*) FROM rev.user_details").await,
        2
    );
}

/// Bad input is rejected before anything is written.
#[sqlx::test(migrations = "./../dapple-data/migrations")]
async fn bootstrap_rejects_invalid_input(pool: PgPool) {
    let db = DbPool::from_pool(pool.clone());
    let mut bad_name = request("me@example.com");
    bad_name.token_name = String::new();
    let mut zero_expiry = request("me@example.com");
    zero_expiry.expires_in_secs = Some(0);

    for req in [request("not-an-email"), bad_name, zero_expiry] {
        assert!(matches!(
            create_bootstrap_token(&db, req).await,
            Err(BootstrapError::Invalid(_))
        ));
    }
    assert_eq!(count(&pool, "SELECT COUNT(*) FROM auth.users").await, 0);
    assert_eq!(count(&pool, "SELECT COUNT(*) FROM web.api_tokens").await, 0);
}

/// The safety property: a running server offers an unauthenticated caller no
/// way to mint a token, on a fresh database or otherwise. Bootstrap needs
/// database credentials; it has no HTTP route.
#[sqlx::test(migrations = "./../dapple-data/migrations")]
async fn server_cannot_mint_tokens_for_unauthenticated_callers(pool: PgPool) {
    let base_url = serve(pool.clone()).await;
    let client = reqwest::Client::new();

    // Token creation without credentials is refused, even with zero users.
    let resp = client
        .post(format!("{base_url}/api/api-tokens/"))
        .json(&serde_json::json!({ "name": "sneaky" }))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
    let resp = client
        .get(format!("{base_url}/api/guides/?query=all"))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);

    // No bootstrap/admin route is mounted on the API at all.
    let spec: serde_json::Value = client
        .get(format!("{base_url}/api.json"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let paths = spec["paths"].as_object().expect("openapi paths");
    assert!(!paths.is_empty());
    for path in paths.keys() {
        assert!(
            !path.contains("bootstrap") && !path.contains("admin"),
            "unexpected operator route exposed over HTTP: {path}"
        );
    }

    // A bootstrapped API token cannot mint further tokens over HTTP either
    // (token creation requires JWT auth).
    let minted =
        create_bootstrap_token(&DbPool::from_pool(pool.clone()), request("me@example.com"))
            .await
            .unwrap();
    let resp = client
        .post(format!("{base_url}/api/api-tokens/"))
        .bearer_auth(&minted.token)
        .json(&serde_json::json!({ "name": "more" }))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);
    assert_eq!(count(&pool, "SELECT COUNT(*) FROM auth.users").await, 1);
    assert_eq!(count(&pool, "SELECT COUNT(*) FROM web.api_tokens").await, 1);
}
