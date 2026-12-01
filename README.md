<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/logo-dark.svg">
    <img src="docs/assets/logo.svg" alt="Dapple" width="320">
  </picture>
</p>

<h1 align="center">Dapple Core</h1>

<p align="center"><strong>The open-source engine for AI workflows that people move through, step by step.</strong></p>

<p align="center">
  <a href="https://github.com/DappleAI/dapple-core/actions/workflows/rust-tests.yml"><img alt="CI" src="https://github.com/DappleAI/dapple-core/actions/workflows/rust-tests.yml/badge.svg?branch=main"></a>
  <a href="https://github.com/DappleAI/dapple-core/actions/workflows/quickstart.yml"><img alt="Docker quick start" src="https://github.com/DappleAI/dapple-core/actions/workflows/quickstart.yml/badge.svg?branch=main"></a>
  <a href="https://github.com/DappleAI/dapple-core/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/DappleAI/dapple-core"></a>
  <a href="LICENSE"><img alt="License: Apache-2.0" src="https://img.shields.io/badge/license-Apache--2.0-blue"></a>
</p>

<p align="center">
  <a href="#quick-start">Quick start</a> ·
  <a href="examples/README.md">Example</a> ·
  <a href="https://dappleai.github.io/dapple-core/">Docs</a> ·
  <a href="https://github.com/DappleAI/dapple-core/discussions">Discussions</a> ·
  <a href="#roadmap">Roadmap</a>
</p>

Dapple Core runs multi-step AI workflows that a person works through, like a guided interview that does real work at each step. You describe the workflow in a **guide**, a set of Markdown files with a few small scripts, and Dapple turns it into a backend your app can call. It asks the user for what each step needs, runs the step, calls a language model with the right context, and keeps every answer and result.

## Why Dapple

- **Workflows are documents, not code.** A guide is Markdown that a writer can read and review. Its text lives in translation files, so one workflow can speak many languages.
- **People stay in the loop.** Dapple knows what each step needs. It asks for exactly that, and runs the step only once it has it.
- **Nothing is lost or silently changed.** Every version of a workflow, every answer and every result is kept. A session stays on the version it started with, even after the workflow is updated.
- **No lock-in to one model.** The same workflow runs on Claude, OpenAI or a local model. Switching is a configuration change.

## Key capabilities

- **Guide ingest.** Upload a guide and get versioned, content-addressed playbooks, with a dry-run mode that validates without saving.
- **Journeys, stages and steps.** Typed values (text, numbers, JSON, files, spreadsheets) flow between steps, and clients poll which step is waiting for input.
- **Sandboxed tasks.** Each step runs [Nushell](https://www.nushell.sh) scripts in order, with external commands blocked. A failed step can be re-run without losing history.
- **Model routing with context.** Prompts go to Anthropic, OpenAI or local models, framed by the guide's own instructions and by passages retrieved from it with pgvector.
- **Document rendering.** Markdown becomes branded PDF and HTML, with charts, diagrams and callouts.
- **APIs and an SDK.** A REST API with an OpenAPI 3.1 reference, a typed Rust SDK, and a separate, namespace-isolated API for third-party companies.

## How it works

```mermaid
flowchart LR
    author["Author writes a guide<br/>(Markdown + scripts)"] -->|ingest| api
    app["Your app"] <-->|"start a journey,<br/>answer questions,<br/>read results"| api["Dapple API"]
    api -->|run a step| flow["Flow engine<br/>(sandboxed tasks)"]
    flow -->|prompt with context| conduit["Conduit<br/>(Claude, OpenAI, local models)"]
    api --- db[("PostgreSQL<br/>+ pgvector")]
    flow --- db
```

An author writes a guide and ingests it. Your app starts a **journey** on it, which is one person's session. At each **step** the API reports what it still needs. Once your app sends those answers, the flow engine runs the step's tasks, which can call a model through the conduit. The results are stored, and later steps can use them. The [concepts](docs/CONCEPTS.md) page explains each of these terms.

## Quick start

There are two ways to run Dapple Core locally. Neither needs Kubernetes or Nushell.

- **With Docker:** one command builds and starts everything. You only need Docker.
- **From source:** build and run the API with cargo, which is the setup for working on the code.

### With Docker

You need [Docker](https://docs.docker.com/get-docker/) with Compose v2 (Docker Desktop includes it). From the repository root:

```bash
docker compose up -d --wait --build
```

This builds one image with every service, starts PostgreSQL with pgvector, applies the migrations, and starts the `conduit`, `flow` and `api` services. The first build compiles the whole workspace, which took about 8 minutes on a 12-core laptop and takes longer on smaller machines. Later starts take seconds. It's done when the command returns with every service `Healthy`. The API then listens on `http://localhost:8001`:

```bash
curl http://localhost:8001/api/health_check
```

Now run the [example](#example) inside the stack. It creates an API token, ingests a guide, runs a journey and prints the result:

```bash
docker compose run --rm example Ada
```

It ends with `== greeting: Hello, Ada! Welcome to Dapple.`

No API key is needed. Without one, conduit answers prompts from a stub model and serves stub embeddings, so guide ingest and search work offline, but search results aren't meaningful. To use Claude, put your key in a `.env` file next to `compose.yaml` and restart:

```bash
echo "ANTHROPIC_API_KEY=sk-ant-..." > .env
docker compose up -d --wait --build
```

To create a token for your own requests, run `docker compose exec api dapple-admin create-token --email me@example.com`. To see what a service is doing, run `docker compose logs -f api` (or `flow`, `conduit`, `db`). To stop everything, run `docker compose down`. Add `-v` to also delete the database.

The stack's database password and signing key are fixed, public values, and the API only listens on `127.0.0.1`. It's for trying Dapple Core on your own machine, not for deployment.

### From source

This gets the API server running against a local database and answering a request.

#### Requirements

- **Rust** via [rustup](https://rustup.rs). The repo pins Rust 1.98 in `rust-toolchain.toml`, and rustup installs it on the first `cargo` command.
- **A C compiler and linker**, which Rust needs to build: `build-essential` on Debian and Ubuntu, or the Xcode Command Line Tools (`xcode-select --install`) on macOS.
- **PostgreSQL 18 with the pgvector and PostGIS extensions.** The easiest way to get this is Docker, using the image defined in `assets/docker/prompt-db/Dockerfile` (step 1). To use your own server instead, install both extensions and skip to step 2.
- **sqlx-cli 0.9**, which runs the migrations:

  ```bash
  cargo install sqlx-cli --version 0.9.0 --no-default-features --features rustls,postgres
  ```

#### 1. Start Postgres

```bash
docker build -t dapple-db assets/docker/prompt-db
docker run -d --name dapple-db \
  -e POSTGRES_USER=dapple -e POSTGRES_PASSWORD=dapple -e POSTGRES_DB=dapple \
  -p 5432:5432 dapple-db
```

#### 2. Run the migrations

`sqlx` reads `DATABASE_URL`. The services read `DAPPLE_PROMPT_DATABASE_URL`. Set both to the same database:

```bash
export DATABASE_URL=postgres://dapple:dapple@localhost:5432/dapple
export DAPPLE_PROMPT_DATABASE_URL=$DATABASE_URL

sqlx migrate run --source crates/dapple-data/migrations
```

#### 3. Start the API server

`SQLX_OFFLINE=true` compiles against the query metadata committed in `.sqlx/`, so the build doesn't need to reach the database.

```bash
SQLX_OFFLINE=true cargo run -p dapple-prompt-api --bin dapple-prompt-api
```

The first build takes a few minutes. The server is up when it prints `Server started successfully`. It listens on port 8001.

#### 4. Check that it responds

In another terminal:

```bash
curl http://localhost:8001/api/health_check
```

It should return:

```json
{"status":"success","message":"REST-ful interface to orchestrate dapple-prompt workflows"}
```

The conduit service is optional at this stage. Without it, the API logs that `DAPPLE_PROMPT_CONDUIT_URL` is not set, and guide search, embeddings and TTS are turned off.

To stop and remove the database afterwards, run `docker rm -f dapple-db`.

## Example

[`examples/guides/hello-dapple/`](examples/guides/hello-dapple/) is the smallest complete guide. It has one step, which asks for a name and computes a greeting with this task:

```nushell
# The person's answer arrives in $in.bindings, keyed by value-slot name.
let name = ($in.bindings.name | str trim)
{
    payload: {
        greeting: $"Hello, ($name)! Welcome to Dapple."
        letters: ($name | str length)
        shout: ($name | str upcase)
    }
    signals: { greeted: true }
}
```

With the API from the quick start running, this script creates a token, ingests the guide, starts a journey, answers its question and prints the result:

```bash
examples/run-hello-dapple.sh Ada     # with Docker: docker compose run --rm example Ada
```

```
== greeting: Hello, Ada! Welcome to Dapple.
```

[`examples/README.md`](examples/README.md) walks through the same run one API call at a time.

## Core methods

The calls an app makes to run a journey. Every endpoint needs a bearer token, which `dapple-admin create-token` creates.

| Call | What it does |
|---|---|
| `POST /api/guides/ingest` | Upload a guide as a tarball. Returns the guide and the playbook it produced. |
| `POST /api/journeys` | Start a journey on an exact guide and playbook version. |
| `GET /api/journeys/{id}/steps` | List each step, whether it's done, and which values it still needs, with what to show the user. |
| `POST /api/dispatches` | Ask to run one or more steps. A dispatch waits until its inputs are bound. |
| `POST /api/dispatch-intent-bindings` | Send the user's answers. Binding the last missing input starts the dispatch. |
| `GET /api/dispatches/{id}/task_attempt` | Read each task's status and output. |

The [API reference](https://dappleai.github.io/dapple-core/api-reference/) documents every endpoint, and a running API serves the same OpenAPI 3.1 reference at `/docs`. The [API consumer guide](https://dappleai.github.io/dapple-core/api-consumer-guide/) covers authentication, errors and the runtime loop, and [`dapple-sdk`](crates/dapple-sdk/) wraps the endpoints in a typed Rust client; [its quick start](https://dappleai.github.io/dapple-core/api-consumer-guide/sdk-getting-started.html) runs a journey from Rust.

## Architecture

Dapple Core is a Rust workspace. Several crates still carry the project's original name, `dapple-prompt-*`.

| Component | Crate | Role |
|---|---|---|
| API | `dapple-prompt-api` | REST API, guide ingest, journeys and dispatches |
| Flow | `dapple-prompt-flow` | Runs each step's tasks in a Nushell sandbox |
| Conduit | `dapple-prompt-conduit` | Builds prompts and routes them to models; embeddings and retrieval |
| Data | `dapple-data` | PostgreSQL schema, migrations and compile-time-checked queries |
| Parser | `dapple-parser` | Turns a guide's files into an ingest plan |
| Render | `dapple-render` | Markdown to PDF and HTML |

Everything is stored in PostgreSQL 18 with pgvector. Redis is an optional cache. [DEVELOPMENT.md](docs/DEVELOPMENT.md) lists every crate and explains how to build and test them.

## Roadmap

Planned work is tracked as [issues labelled `roadmap`](https://github.com/DappleAI/dapple-core/issues?q=is%3Aissue+is%3Aopen+label%3Aroadmap). Next up:

- More example guides, including ones that use datasets and documents.
- Monthly releases with signed, attested artifacts.
- OpenSSF Scorecard and Best Practices.
- Flow control: conditions, retries and branches authored in the guide.

Ideas and requests are welcome in [Discussions › Ideas](https://github.com/DappleAI/dapple-core/discussions/categories/ideas).

## Team

Dapple Core is built and maintained by [DappleAI Co.](https://dappleai.com) Its co-founders are the maintainers:

- **Ebony Belhumeur** ([@BelleEbony](https://github.com/BelleEbony)): vision, product, roadmap and community
- **Kenny Flegal** ([@soulstompp](https://github.com/soulstompp)): the engine, data layer and architecture
- **Brian Belhumeur** ([@BrianBelhumeur](https://github.com/BrianBelhumeur)): UX, infrastructure, tooling and developer docs

We want community maintainers too. [MAINTAINERS.md](MAINTAINERS.md) explains how to become one.

## Open source and hosted

This repository is the whole engine: the API, the flow engine, the conduit, the parser and the renderer, under the Apache-2.0 license. You can run it yourself, in production, without asking anyone.

DappleAI Co. builds its own products on Dapple Core at [dappleai.com](https://dappleai.com). Their user interfaces aren't part of this repository.

## Contributing

Issues and pull requests are welcome. Start with [CONTRIBUTING.md](CONTRIBUTING.md) and issues labelled [`good first issue`](https://github.com/DappleAI/dapple-core/issues?q=is%3Aissue+is%3Aopen+label%3A%22good+first+issue%22). Every commit needs a DCO sign-off (`git commit -s`).

Report security issues privately, as described in [SECURITY.md](SECURITY.md). Everyone taking part follows the [Code of Conduct](CODE_OF_CONDUCT.md).

## License and trademarks

Dapple Core is licensed under the [Apache License, Version 2.0](LICENSE). Copyright 2025-2026 DappleAI Co. Third-party notices are in [NOTICE](NOTICE).

"Dapple", "DappleAI" and the Dapple logos are trademarks of DappleAI Co. and aren't covered by the Apache license. See [TRADEMARK.md](TRADEMARK.md).

## Support

Ask questions in [Discussions](https://github.com/DappleAI/dapple-core/discussions) and report bugs as [issues](https://github.com/DappleAI/dapple-core/issues). [SUPPORT.md](SUPPORT.md) explains which channel fits. A maintainer replies within one week.
