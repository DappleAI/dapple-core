//! `guide search` and RAG run on behalf of a dispatch, and must only search guides in the
//! same company namespace as the guide that dispatch's journey is pinned to.
//!
//! Before this, a customer's task script could search every company's embedded guides,
//! Dapple's internal ones included, and a customer's dispatch intent could name any
//! guide's id as a RAG source. These tests seed one guide per company, give each an
//! embedding, and check what a dispatch of each company can and cannot find.
//!
//! It also checks that a block matching several requested audience tags is returned once.

mod support;

use std::sync::Arc;

use dapple_data::DbPool;
use dapple_data::query::guide_content_embeddings::search_guide_content_embeddings_for_dispatch;
use dapple_prompt_api::handler::guide_ingest::{NamespaceOverride, ingest_guide_tarball};
use uuid::Uuid;

/// Dapple's own org, seeded by Migration 31.
const DAPPLE_COMPANY: &str = "019e132e-2610-7a4a-b64a-77a49e286ac0";

fn pool() -> DbPool {
    let url = std::env::var("DAPPLE_PROMPT_DATABASE_URL")
        .expect("DAPPLE_PROMPT_DATABASE_URL must be set");
    let pg = sqlx::postgres::PgPoolOptions::new()
        .max_connections(3)
        .min_connections(0)
        .acquire_timeout(std::time::Duration::from_secs(30))
        .connect_lazy(&url)
        .expect("build lazy test pool");
    DbPool::from_pool(pg)
}

fn guide_tarball(suffix: &str) -> Vec<u8> {
    use flate2::Compression;
    use flate2::write::GzEncoder;

    let files = [
        (
            "guide/guide.toml",
            format!(
                "title = \"Scoping Guide {suffix}\"\ndescription = \"d\"\nauthor = \"Test\"\n\
                 classification = \"test-{suffix}\"\n"
            ),
        ),
        (
            "guide/SUMMARY.md",
            "# Summary\n\n- [Chapter 1](ch1.md)\n".to_string(),
        ),
        (
            "guide/CONDUITS.md",
            "# Conduit Context\n\nFrame.\n".to_string(),
        ),
        ("guide/ch1.md", "# Chapter 1\n\nTest content.\n".to_string()),
        (
            "guide/locales/en.ftl",
            format!("scoping-message-{suffix} = Test message\n"),
        ),
    ];

    let mut tarball = Vec::new();
    {
        let mut archive = tar::Builder::new(GzEncoder::new(&mut tarball, Compression::default()));
        for (path, body) in &files {
            let mut header = tar::Header::new_gnu();
            header.set_path(path).unwrap();
            header.set_size(body.len() as u64);
            header.set_mode(0o644);
            header.set_cksum();
            archive.append(&header, body.as_bytes()).unwrap();
        }
        archive.finish().unwrap();
    }
    tarball
}

/// Ingest a guide, into `namespace` when given, and embed its first prose block as
/// `text`, tagged `universal`. Returns the guide id.
async fn seed_embedded_guide(
    db: &DbPool,
    namespace: Option<NamespaceOverride>,
    text: &str,
) -> Uuid {
    seed_embedded_guide_with_tags(db, namespace, text, &["universal"]).await
}

/// [`seed_embedded_guide`] with the embedding tagged with each of `tags`.
async fn seed_embedded_guide_with_tags(
    db: &DbPool,
    namespace: Option<NamespaceOverride>,
    text: &str,
    tags: &[&str],
) -> Uuid {
    let state = Arc::new(dapple_prompt_api::AppState {
        db: Arc::new(db.clone()),
        conduit_url: None,
        flow_url: None,
    });
    let suffix = Uuid::now_v7().to_string();
    let ingested = ingest_guide_tarball(&state, &guide_tarball(&suffix), None, namespace)
        .await
        .unwrap_or_else(|e| panic!("ingest failed: {} {}", e.status, e.message));
    let guide_id = ingested.guide.id;
    let sql = db.get_pool();

    let (chapter_id, block_id, directive_type_id): (Uuid, Uuid, i64) = sqlx::query_as(
        "SELECT gc.id, gb.id, gb.directive_type_id::BIGINT FROM rev.guide_blocks gb
         JOIN rev.guide_chapters gc ON gc.id = gb.chapter_id
         WHERE gc.guide_id = $1 AND gb.directive_type_id =
             (SELECT id FROM rev.guide_block_directive_types WHERE key = 'prose')
         ORDER BY gb.id LIMIT 1",
    )
    .bind(guide_id)
    .fetch_one(sql)
    .await
    .expect("guide should have a prose block");

    let generation_id: Uuid = sqlx::query_scalar(
        "INSERT INTO rev.guide_embedding_generations (guide_id) VALUES ($1) RETURNING id",
    )
    .bind(guide_id)
    .fetch_one(sql)
    .await
    .expect("insert generation");

    let embedding_id: Uuid = sqlx::query_scalar(
        "INSERT INTO rev.guide_content_embeddings
             (guide_id, chapter_id, block_id, directive_type_id, chunk_text, embedding,
              metadata, generation_id)
         VALUES ($1, $2, $3, $4, $5, $6::TEXT::vector, '{}'::jsonb, $7)
         RETURNING id",
    )
    .bind(guide_id)
    .bind(chapter_id)
    .bind(block_id)
    .bind(directive_type_id as i16)
    .bind(text)
    .bind(format!("[{}]", vec!["0.1"; 768].join(",")))
    .bind(generation_id)
    .fetch_one(sql)
    .await
    .expect("insert embedding");

    sqlx::query(
        "INSERT INTO rev.guide_embedding_tags (embedding_id, tag_id)
         SELECT $1, id FROM rev.guide_tags WHERE key = ANY($2)",
    )
    .bind(embedding_id)
    .bind(tags.iter().map(|t| t.to_string()).collect::<Vec<_>>())
    .execute(sql)
    .await
    .expect("tag embedding");
    sqlx::query(
        "INSERT INTO rev.guide_embedding_locales (embedding_id, locale_id)
         SELECT $1, id FROM rev.fluent_message_locales WHERE tag = 'en'",
    )
    .bind(embedding_id)
    .execute(sql)
    .await
    .expect("locale embedding");

    guide_id
}

/// A journey owned by `company` and pinned to `guide_id`, with one dispatch.
async fn seed_dispatch(db: &DbPool, company: Uuid, guide_id: Uuid) -> Uuid {
    let sql = db.get_pool();
    let playbook_id = support::any_playbook(sql).await;
    let principal_id: Uuid = sqlx::query_scalar(
        "INSERT INTO rev.principals (owner_company_id) VALUES ($1) RETURNING id",
    )
    .bind(company)
    .fetch_one(sql)
    .await
    .expect("seed principal");
    let journey_id: Uuid = sqlx::query_scalar(
        "INSERT INTO rev.journeys
             (playbook_id, owner_company_id, principal_id, name, guide_id, created_at)
         VALUES ($1, $2, $3, $4, $5, now())
         RETURNING id",
    )
    .bind(playbook_id)
    .bind(company)
    .bind(principal_id)
    .bind(format!("GuideSearchScoping-{}", Uuid::now_v7()))
    .bind(guide_id)
    .fetch_one(sql)
    .await
    .expect("seed journey");
    sqlx::query_scalar(
        "INSERT INTO rev.dispatches (journey_id, intent, owner_company_id, principal_id, created_at)
         VALUES ($1, '{}'::jsonb, $2, $3, now())
         RETURNING id",
    )
    .bind(journey_id)
    .bind(company)
    .bind(principal_id)
    .fetch_one(sql)
    .await
    .expect("seed dispatch")
}

async fn search(db: &DbPool, dispatch_id: Uuid, guide_ids: &[Uuid]) -> Vec<String> {
    search_with_tags(db, dispatch_id, guide_ids, &["universal"]).await
}

async fn search_with_tags(
    db: &DbPool,
    dispatch_id: Uuid,
    guide_ids: &[Uuid],
    tags: &[&str],
) -> Vec<String> {
    search_guide_content_embeddings_for_dispatch(
        db,
        dispatch_id,
        &[0.1_f32; 768],
        guide_ids,
        &tags.iter().map(|t| t.to_string()).collect::<Vec<_>>(),
        "en",
        100,
        &[],
    )
    .await
    .expect("search")
    .into_iter()
    .map(|r| r.chunk_text)
    .collect()
}

#[tokio::test]
async fn guide_search_only_sees_the_dispatch_companys_guides() {
    let db = pool();
    let sql = db.get_pool();
    let dapple = Uuid::parse_str(DAPPLE_COMPANY).unwrap();
    let tag = Uuid::now_v7().simple().to_string();

    let customer: Uuid =
        sqlx::query_scalar("INSERT INTO rev.companies (slug, name) VALUES ($1, $1) RETURNING id")
            .bind(format!("s{}", &tag[tag.len() - 24..]))
            .fetch_one(sql)
            .await
            .expect("seed customer company");

    let dapple_text = format!("DAPPLE-INTERNAL-{tag}");
    let customer_text = format!("CUSTOMER-OWN-{tag}");
    let dapple_guide = seed_embedded_guide(&db, None, &dapple_text).await;
    let customer_guide = seed_embedded_guide(
        &db,
        Some(NamespaceOverride {
            namespace_company_id: customer,
            scope: "external".to_string(),
        }),
        &customer_text,
    )
    .await;

    let customer_dispatch = seed_dispatch(&db, customer, customer_guide).await;
    let dapple_dispatch = seed_dispatch(&db, dapple, dapple_guide).await;

    // A customer's dispatch finds its own guide, and nothing of Dapple's — neither by
    // searching everything nor by naming the Dapple guide's id.
    let hits = search(&db, customer_dispatch, &[]).await;
    assert!(hits.contains(&customer_text), "own guide missing: {hits:?}");
    assert!(
        !hits.contains(&dapple_text),
        "Dapple guide leaked: {hits:?}"
    );
    assert!(
        hits.iter().all(|t| t == &customer_text),
        "customer search returned another company's text: {hits:?}"
    );
    let hits = search(&db, customer_dispatch, &[dapple_guide]).await;
    assert!(hits.is_empty(), "named Dapple guide leaked: {hits:?}");
    let hits = search(&db, customer_dispatch, &[customer_guide]).await;
    assert_eq!(hits, vec![customer_text.clone()]);

    // A Dapple dispatch still searches Dapple's guides, and never a customer's.
    let hits = search(&db, dapple_dispatch, &[]).await;
    assert!(
        hits.contains(&dapple_text),
        "Dapple guide missing: {hits:?}"
    );
    assert!(
        !hits.contains(&customer_text),
        "customer guide leaked: {hits:?}"
    );
    let hits = search(&db, dapple_dispatch, &[customer_guide]).await;
    assert!(hits.is_empty(), "named customer guide leaked: {hits:?}");

    // An unknown dispatch finds nothing.
    let hits = search(&db, Uuid::now_v7(), &[]).await;
    assert!(hits.is_empty(), "unknown dispatch found guides: {hits:?}");
}

/// A block carrying two of the requested audience tags is one result, not two. Search
/// used to join an embedding to its tags, so it came back once per matching tag, and
/// the duplicates counted against `limit`.
#[tokio::test]
async fn a_block_with_two_matching_tags_is_returned_once() {
    let db = pool();
    let dapple = Uuid::parse_str(DAPPLE_COMPANY).unwrap();
    let text = format!("TWO-TAGS-{}", Uuid::now_v7().simple());
    let guide = seed_embedded_guide_with_tags(&db, None, &text, &["agent", "universal"]).await;
    let dispatch = seed_dispatch(&db, dapple, guide).await;

    let hits = search_with_tags(&db, dispatch, &[guide], &["agent", "universal"]).await;
    assert_eq!(
        hits,
        vec![text.clone()],
        "expected the block once: {hits:?}"
    );

    // The internal API's search over named guides had the same join.
    let rows =
        dapple_data::query::guide_content_embeddings::search_guide_content_embeddings_by_guide_ids(
            &db,
            &[0.1_f32; 768],
            &[guide],
            &["agent".to_string(), "universal".to_string()],
            "en",
            100,
        )
        .await
        .expect("search by guide ids");
    let texts: Vec<&str> = rows.iter().map(|r| r.chunk_text.as_str()).collect();
    assert_eq!(
        texts,
        vec![text.as_str()],
        "expected the block once: {texts:?}"
    );

    // And its search over every guide. Other guides in the database may match too,
    // so count only this block's text.
    let rows = dapple_data::query::guide_content_embeddings::search_guide_content_embeddings(
        &db,
        &[0.1_f32; 768],
        &["agent".to_string(), "universal".to_string()],
        "en",
        100,
    )
    .await
    .expect("search all guides");
    let n = rows.iter().filter(|r| r.chunk_text == text).count();
    assert_eq!(n, 1, "expected the block once across all guides, got {n}");
}
