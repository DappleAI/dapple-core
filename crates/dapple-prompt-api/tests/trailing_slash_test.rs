//! Issue #41: every route answers the same with and without a trailing slash.
//!
//! Collection routes (`/api/journeys/`, `/api/dispatches/`, ...) used to match
//! only WITH a trailing slash and sub-routes (`/api/journeys/{id}/steps`,
//! `/api/guides/ingest`) only WITHOUT one. The `NormalizePathLayer` meant to
//! paper over that was added with `Router::layer`, which runs after routing,
//! so it never took effect. An unmatched route is axum's empty-body 404.
//!
//! The router now trims a trailing slash before routing and declares every
//! route without one, so both forms reach the same handler and the OpenAPI
//! spec lists only the slash-less form.

use reqwest::{Method, StatusCode};
use uuid::Uuid;

mod consumer;
use consumer::{spawn_app, test_auth_header};

/// Send `method path` with and without a trailing slash (before any query
/// string) and return both `(status, raw body)` pairs.
async fn both_slash_forms(
    client: &reqwest::Client,
    base_url: &str,
    method: Method,
    path: &str,
    body: Option<&serde_json::Value>,
) -> [(StatusCode, String); 2] {
    let (path, query) = match path.split_once('?') {
        Some((p, q)) => (p, format!("?{q}")),
        None => (path, String::new()),
    };
    let mut out = Vec::with_capacity(2);
    for form in [format!("{path}{query}"), format!("{path}/{query}")] {
        let mut req = client
            .request(method.clone(), format!("{base_url}{form}"))
            .header("authorization", test_auth_header());
        if let Some(b) = body {
            req = req.json(b);
        }
        let resp = req.send().await.expect("request failed");
        let status = resp.status();
        out.push((status, resp.text().await.unwrap_or_default()));
    }
    [out[0].clone(), out[1].clone()]
}

fn assert_route_matched(what: &str, resp: &(StatusCode, String)) {
    assert!(
        !(resp.0 == StatusCode::NOT_FOUND && resp.1.is_empty()),
        "{what} did not match any route (empty-body 404)"
    );
}

#[tokio::test]
async fn trailing_slash_is_optional_on_collection_and_sub_routes() {
    let (base_url, _handle) = spawn_app().await;
    let client = reqwest::Client::new();

    // Random ids: the handlers answer "not found" with a JSON body, which is
    // still distinguishable from a route miss (empty body).
    let id = Uuid::now_v7();
    let gets = [
        "/api/health_check".to_string(),
        "/api/journeys".to_string(),
        "/api/dispatches".to_string(),
        "/api/playbooks?query=all".to_string(),
        "/api/guides?query=all".to_string(),
        "/api/guides/cards".to_string(),
        format!("/api/journeys/{id}"),
        format!("/api/journeys/{id}/steps"),
        format!("/api/journeys/{id}/stages"),
        format!("/api/dispatches/{id}"),
        format!("/api/dispatches/{id}/task_attempt"),
        format!("/api/briefs/{id}/units"),
    ];
    for path in &gets {
        let [plain, slashed] = both_slash_forms(&client, &base_url, Method::GET, path, None).await;
        assert_route_matched(&format!("GET {path}"), &plain);
        assert_eq!(plain, slashed, "GET {path} differs with a trailing slash");
    }

    // POST with an invalid body: both forms must reach the handler's own
    // validation (a client error that is not a route miss); nothing is created.
    let empty = serde_json::json!({});
    for path in [
        "/api/journeys",
        "/api/dispatches",
        "/api/dispatch-intent-bindings",
        "/api/guides/ingest",
    ] {
        let [plain, slashed] =
            both_slash_forms(&client, &base_url, Method::POST, path, Some(&empty)).await;
        assert_route_matched(&format!("POST {path}"), &plain);
        assert!(plain.0.is_client_error(), "POST {path}: {plain:?}");
        assert_eq!(plain, slashed, "POST {path} differs with a trailing slash");
    }
}

#[tokio::test]
async fn openapi_paths_have_no_trailing_slash() {
    let (base_url, _handle) = spawn_app().await;
    let spec: serde_json::Value = reqwest::get(format!("{base_url}/api.json"))
        .await
        .expect("api.json request failed")
        .json()
        .await
        .expect("api.json is not JSON");
    let paths = spec["paths"].as_object().expect("spec has paths");

    let slashed: Vec<&String> = paths.keys().filter(|p| p.ends_with('/')).collect();
    assert!(
        slashed.is_empty(),
        "paths with a trailing slash: {slashed:?}"
    );

    for p in [
        "/api/journeys",
        "/api/dispatches",
        "/api/dispatch-intent-bindings",
        "/api/playbooks",
        "/api/guides",
        "/api/dispatches/{id}/task_attempt",
    ] {
        assert!(paths.contains_key(p), "spec is missing {p}");
    }
}
