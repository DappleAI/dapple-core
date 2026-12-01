//! Helpers for test binaries that run against the shared test database
//! (`DAPPLE_PROMPT_DATABASE_URL`) rather than a per-test `#[sqlx::test]` one.

use std::path::Path;
use std::sync::Arc;

use uuid::Uuid;

/// Return the id of some playbook in the database, ingesting the repo's
/// `examples/guides/hello-dapple` guide first if there is none.
///
/// Tests that only need *a* playbook to hang a journey off used to pick one
/// with `SELECT ... LIMIT 1` and assume an earlier ingest had left one behind.
/// That holds on a long-lived dev database, and in a full `cargo test` run only
/// because cargo happens to run the guide-ingest test binaries first. On a
/// fresh database, or run on their own, those tests failed. This makes each
/// one provide its own playbook.
pub async fn any_playbook(pool: &sqlx::PgPool) -> Uuid {
    if let Some(id) = first_playbook(pool).await {
        return id;
    }

    // One ingest at a time per test binary. Two concurrent ingests of the same
    // guide can deadlock in Fluent message materialization; the loser gets a
    // 500, and if its re-select runs before the winner commits it finds no
    // playbook and fails the test. Holding the lock until the winner has
    // committed, then checking again, means later callers find its playbook.
    static INGEST: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _ingest = INGEST.lock().await;
    if let Some(id) = first_playbook(pool).await {
        return id;
    }

    let state = Arc::new(dapple_prompt_api::AppState {
        db: Arc::new(dapple_data::DbPool::from_pool(pool.clone())),
        conduit_url: None,
        flow_url: None,
    });
    let guide_dir =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/guides/hello-dapple");
    let tarball = dir_tarball(&guide_dir);

    // Another test binary sharing the database may ingest the same guide first,
    // and this ingest then gets a 409. Its playbook serves just as well, so
    // only the re-select below decides success.
    let ingest = dapple_prompt_api::handler::guide_ingest::ingest_guide_tarball(
        &state, &tarball, None, None,
    )
    .await;

    match first_playbook(pool).await {
        Some(id) => id,
        None => panic!(
            "no playbook after ingesting {}: {:?}",
            guide_dir.display(),
            ingest.err().map(|e| (e.status, e.message))
        ),
    }
}

async fn first_playbook(pool: &sqlx::PgPool) -> Option<Uuid> {
    sqlx::query_scalar("SELECT id FROM rev.playbooks LIMIT 1")
        .fetch_optional(pool)
        .await
        .expect("query rev.playbooks")
}

fn dir_tarball(dir: &Path) -> Vec<u8> {
    let mut buf = Vec::new();
    {
        let enc = flate2::write::GzEncoder::new(&mut buf, flate2::Compression::default());
        let mut archive = tar::Builder::new(enc);
        archive
            .append_dir_all(dir.file_name().expect("guide dir name"), dir)
            .expect("tar the guide dir");
        archive.finish().expect("finish tarball");
    }
    buf
}
