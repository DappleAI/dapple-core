# Development

How to build, test and change Dapple Core. Start with the [quick start from source](../README.md#from-source), then read [CONTRIBUTING.md](../CONTRIBUTING.md).

## The crates

Dapple Core is one Cargo workspace. Several crates still carry the project's original name, `dapple-prompt-*`.

**Services**

- **[dapple-prompt-api](../crates/dapple-prompt-api/README.md)**: the REST API (Axum, OpenAPI 3.1). It also runs dispatches in-process.
- **[dapple-prompt-external-api](../crates/dapple-prompt-external-api/AGENTS.md)**: a second, separately authenticated API surface for third-party companies, isolated by signing key and by namespace.
- **[dapple-prompt-conduit](../crates/dapple-prompt-conduit/AGENTS.md)**: prompt assembly and LLM routing (Anthropic, OpenAI, local models), embeddings, RAG, image, video and speech.
- **[dapple-prompt-flow](../crates/dapple-prompt-flow/README.md)**: the workflow engine. Runs each step's Nushell tasks in a sandbox.
- **[dapple-prompt-mock-api](../crates/dapple-prompt-mock-api/)**: an in-memory, fixture-driven mock of the API for client development.
- **[conduit-llm](../crates/conduit-llm/AGENTS.md)**, **[conduit-onnx](../crates/conduit-onnx/AGENTS.md)**: inference sub-services behind conduit (local LLM, ONNX models).
- **[conduit-media-gateway](../crates/conduit-media-gateway/AGENTS.md)**, **[conduit-oximedia](../crates/conduit-oximedia/AGENTS.md)**: opt-in media pipeline and audio-analysis services.

**Libraries**

- **[dapple-data](../crates/dapple-data/README.md)**: the data layer: SQLx queries, models, migrations.
- **[dapple-parser](../crates/dapple-parser/AGENTS.md)**: parses guides (Markdown directives, TOML metadata, Fluent messages).
- **[dapple-render](../crates/dapple-render/AGENTS.md)**: renders Markdown to PDF (Typst) and HTML.
- **[dapple-fluent](../crates/dapple-fluent/AGENTS.md)**: Fluent template parsing and rendering.
- **[dapple-hash](../crates/dapple-hash/README.md)**: content hashing for versioned objects.
- **[dapple-types](../crates/dapple-types/README.md)**: public DTO types shared by the API and the SDK.
- **[dapple-sdk](../crates/dapple-sdk/)**: a typed Rust client for the API.
- **[fluent-syntax-unicode](../crates/fluent-syntax-unicode/README.md)**: a vendored `fluent-syntax` fork with Unicode identifiers.

## Running the tests

These are the commands CI runs, in [`.github/workflows/rust-tests.yml`](../.github/workflows/rust-tests.yml).

Unit tests need no services:

```bash
cargo test -p dapple-data --locked
cargo test -p dapple-render --locked
```

The API crate's tests are integration tests. They need Postgres with the project's extensions, which the quick start's database image provides:

```bash
docker build -t dapple-db assets/docker/prompt-db
docker run -d --name dapple-db -p 127.0.0.1:5432:5432 \
  -e POSTGRES_USER=dapple -e POSTGRES_PASSWORD=dapple -e POSTGRES_DB=dapple dapple-db

export DATABASE_URL=postgres://dapple:dapple@127.0.0.1:5432/dapple
export DAPPLE_PROMPT_DATABASE_URL=$DATABASE_URL
export DAPPLE_PROMPT_API_SIGNING_KEY=local-test-signing-key
export SQLX_OFFLINE=true
# No Redis needed: a closed port makes the tests use their no-op cache.
export DAPPLE_REDIS_HOST=redis://127.0.0.1:1

cargo run -p dapple-prompt-api --bin dapple-admin -- migrate
cargo test -p dapple-prompt-api
```

Add `RUST_LOG=debug` to any of these for logs.

## Formatting and linting

CI fails on either:

```bash
cargo fmt --all --check
SQLX_OFFLINE=true cargo clippy --workspace --all-targets --locked -- -D warnings
```

## Database and SQL

Migrations live in `crates/dapple-data/migrations/`. Apply them with sqlx, which records each one in `_sqlx_migrations` and runs it exactly once. Never apply them with `psql -f`.

```bash
sqlx migrate run --source crates/dapple-data/migrations    # reads DATABASE_URL
sqlx migrate info --source crates/dapple-data/migrations
```

`dapple-admin migrate` does the same without needing `sqlx-cli`.

Queries are written as `.sqlc` files under `crates/dapple-data/assets/sqlc/` and composed into `assets/.sql/` with `cargo sqlc`. Never edit `assets/.sql/` by hand. After changing any query, refresh the offline cache and commit the `.sqlx/` changes with it:

```bash
cargo sqlx prepare --workspace -- --all-targets
```

The conventions, including how `:bind()` parameters are ordered, are in [`crates/dapple-data/AGENTS.md`](../crates/dapple-data/AGENTS.md).

## Conventions

The codebase follows conventions documented in [CLAUDE.md](../CLAUDE.md) and in each crate's `AGENTS.md`. The most important:

1. All SQL lives in `.sqlc` source files. There is no inline SQL in Rust.
2. Batch operations preserve the caller's order.
3. The data layer is append-only. Versioned objects change by creating a new version.
4. Integration tests check that what a POST returns matches what a GET reads back.

## Environment variables

| Variable | Description | Required |
|----------|-------------|----------|
| `DAPPLE_PROMPT_DATABASE_URL` | PostgreSQL connection string the services use | Yes |
| `DATABASE_URL` | The same connection string, read by `sqlx-cli` and by `#[sqlx::test]` integration tests | For migrations and tests |
| `DAPPLE_PROMPT_API_SIGNING_KEY` | Key the API signs and verifies its JWTs with | For the API and its tests |
| `DAPPLE_PROMPT_CONDUIT_URL` | Conduit's URL. Without it, guide search and embeddings are off | No |
| `SQLX_OFFLINE` | Compile against the committed `.sqlx/` cache instead of a live database | No |
| `RUST_LOG` | Logging level (`debug`, `info`, `warn`) | No |
| `DAPPLE_REDIS_HOST` | Redis URL for the object cache. Without a reachable Redis the cache is a no-op | No |
| `ANTHROPIC_API_KEY` | Anthropic API key for Claude models | No |
| `HF_TOKEN` | Hugging Face token for gated models | No |

Every variable the services read is listed in [environment variables](books/_foundation/concepts/environment-variables.md).

## Project layout

```
crates/            the Rust workspace (see above)
assets/docker/     the quick start and database images
assets/k8s/, assets/nu/   the maintainers' Kubernetes deployment and Nushell tooling
examples/          example guides and the hello-dapple script
docs/books/        long-form books (API consumer, guide authoring, internals)
docs/plans/        design notes and history
```

The maintainers run the services on a local Kubernetes cluster with Nushell tooling, described in [ONBOARDING.md](../ONBOARDING.md). You don't need any of it to work on the code.
