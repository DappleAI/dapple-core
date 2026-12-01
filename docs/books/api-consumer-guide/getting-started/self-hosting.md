# Running Dapple Core

> **Audience:** Operators · SDK Consumers · Frontend Developers

This page shows how to run Dapple Core yourself: on your own machine to try it, and on a server for real use. Everything here is open source under Apache-2.0.

## What runs

| Component | Binary | Port | Role |
|-----------|--------|------|------|
| API | `dapple-prompt-api` | 8001 | The REST API your client talks to. Ingests guides and stores journeys, bindings and dispatches. |
| Flow | `dapple-prompt-flow` | 8082 | Runs dispatches: executes each step's Nushell tasks in a sandbox. |
| Conduit | `dapple-prompt-conduit` | 8081 | Calls models, generates embeddings, and assembles the context for every prompt. |
| Database | PostgreSQL 18 | 5432 | Holds everything. Needs the `pgvector` and `PostGIS` extensions. |

Only the API needs to be reachable by clients. Flow and conduit are internal services that the API and each other call.

Flow is optional. When the API has no `DAPPLE_PROMPT_FLOW_URL`, it runs dispatches in its own process. A separate flow service lets you scale and restart execution independently of the API.

Conduit is optional too. Without `DAPPLE_PROMPT_CONDUIT_URL`, the API starts and serves requests, but guide search and embedding generation are turned off and tasks can't call a model.

## On your machine, with Docker

From a clone of the repository, with Docker and Compose v2:

```bash
docker compose up -d --wait --build
```

This builds one image with every service, starts PostgreSQL, applies the migrations and starts conduit, flow and the API. The first build compiles the whole workspace and takes several minutes; later starts take seconds. The API listens on `http://localhost:8001`:

```bash
curl http://localhost:8001/api/health_check
```

Create an API token for your requests:

```bash
docker compose exec api dapple-admin create-token --email me@example.com
```

It prints only the token (`dpl_...`), so `export DAPPLE_TOKEN=$(docker compose exec api dapple-admin create-token --email me@example.com)` works.

Without a model key, conduit answers prompts from a stub model and serves stub embeddings, so everything runs offline but search results aren't meaningful. To use Claude, put `ANTHROPIC_API_KEY=sk-ant-...` in a `.env` file next to `compose.yaml` and run `docker compose up -d --wait` again.

The Compose stack is for trying Dapple Core, not for deployment: its database password and signing key are fixed, public values. It listens only on `127.0.0.1`.

## From source

You need Rust (via [rustup](https://rustup.rs); the repository pins the version in `rust-toolchain.toml`), a C toolchain, and PostgreSQL 18 with `pgvector` and `PostGIS`. The image in `assets/docker/prompt-db` provides that database:

```bash
docker build -t dapple-db assets/docker/prompt-db
docker run -d --name dapple-db -p 127.0.0.1:5432:5432 \
  -e POSTGRES_USER=dapple -e POSTGRES_PASSWORD=dapple -e POSTGRES_DB=dapple dapple-db
```

Set the environment every service reads, then apply the migrations:

```bash
export DAPPLE_PROMPT_DATABASE_URL=postgres://dapple:dapple@127.0.0.1:5432/dapple
export DAPPLE_PROMPT_API_SIGNING_KEY=$(openssl rand -hex 32)
export SQLX_OFFLINE=true    # build against the committed query cache

cargo run -p dapple-prompt-api --bin dapple-admin -- migrate
```

Start each service in its own terminal, with the same environment:

```bash
# conduit (listens on 8081)
LLM_BACKEND=stub EMBEDDING_BACKEND=stub DAPPLE_PROMPT_API_URL=http://localhost:8001 cargo run -p dapple-prompt-conduit

# flow
DAPPLE_PROMPT_CONDUIT_URL=http://localhost:8081 cargo run -p dapple-prompt-flow

# API
DAPPLE_PROMPT_CONDUIT_URL=http://localhost:8081 DAPPLE_PROMPT_FLOW_URL=http://localhost:8082 \
  cargo run -p dapple-prompt-api --bin dapple-prompt-api
```

Then create a token with `cargo run -p dapple-prompt-api --bin dapple-admin -- create-token --email me@example.com`.

Flow and the API must share the same `DAPPLE_PROMPT_API_SIGNING_KEY`. To run without a separate flow service, leave out the flow terminal and `DAPPLE_PROMPT_FLOW_URL`.

## Check that it works

The repository's `examples/run-hello-dapple.sh` ingests a small guide, runs a journey and prints its result, using only `curl` and `jq`. [Getting Started with the Rust SDK](../sdk-getting-started.md) does the same from Rust.

## Running it for real

Before you put Dapple Core in front of users:

- **Use your own secrets.** Generate a long random `DAPPLE_PROMPT_API_SIGNING_KEY`, and give the database a real password. Anyone who knows the signing key can mint tokens the API accepts.
- **Put TLS in front of the API.** The services speak plain HTTP. Terminate TLS at a reverse proxy or load balancer, and expose only the API.
- **Keep flow and conduit private.** Clients never call them directly.
- **Use real models.** Set a model key such as `ANTHROPIC_API_KEY`, and don't set `LLM_BACKEND=stub`: the stub model echoes prompts instead of answering them.
- **Turn on real embeddings.** `EMBEDDING_BACKEND=stub` makes search results meaningless. Configure a real embedding model on conduit (below) so guide search and retrieval work.
- **Apply migrations on every upgrade.** Run `dapple-admin migrate` before starting the new version. It records each migration in `_sqlx_migrations` and applies it exactly once.
- **Back up the database.** All state is in PostgreSQL. The data model is append-only, so history is never overwritten, but it is not a backup.

## Configuration

{{#include ../../_foundation/concepts/environment-variables.md:service-env-vars}}

Also set on the services, and not in the tables above:

| Variable | Used by | Description |
|----------|---------|-------------|
| `DAPPLE_PROMPT_FLOW_URL` | API | URL of the flow service. When unset, the API runs dispatches itself. |
| `CONDUIT_PORT` | Conduit | Port conduit listens on (default `8081`). |
| `EMBEDDING_BACKEND` | Conduit | Set to `stub` for fake embeddings that need no model files. For trying Dapple Core only. |
