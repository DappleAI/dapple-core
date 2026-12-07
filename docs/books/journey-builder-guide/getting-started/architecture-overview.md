# Architecture Overview

> **Audience:** Backend Developers · Platform Engineers

This chapter provides a high-level view of the dapple-prompt platform architecture.

## System Components

```mermaid
graph TB
    subgraph "Clients"
        Client[Apps and scripts<br/>HTTP or dapple-sdk]
        Customer[Customer systems]
    end

    subgraph "Services"
        API[dapple-prompt-api<br/>Internal REST API]
        Ext[dapple-prompt-external-api<br/>Customer REST API]
        Flow[dapple-prompt-flow<br/>Workflow engine]
        Conduit[dapple-prompt-conduit<br/>Prompts, models, RAG]
        Onnx[conduit-onnx<br/>Local embeddings, optional]
    end

    LLM[LLM providers]
    PG[(PostgreSQL + pgvector)]

    Client -->|HTTP| API
    Customer -->|HTTP| Ext
    API -->|Ready dispatches| Flow
    API -->|Embeddings| Conduit
    Flow -->|Prompts, documents| Conduit
    Conduit -->|Task context| API
    Conduit -->|Model calls| LLM
    Conduit -->|Embeddings| Onnx
    API --> PG
    Ext --> PG
    Flow --> PG
    Conduit --> PG
```

The external API runs dispatches in its own process, using `dapple-prompt-flow` as a library. The internal API does the same when `DAPPLE_PROMPT_FLOW_URL` is not set.

The services share these library crates:

| Crate | Used by | Purpose |
|-------|---------|---------|
| `dapple-data` | All of the services above except `conduit-onnx` | Queries, models and migrations |
| `dapple-parser` | API | Parses a guide directory into an ingest plan |
| `dapple-render` | API, conduit | Renders guides and reports to PDF and HTML |
| `dapple-fluent` | Conduit, flow, `dapple-data` | Locale and engine fallback chains, `$variable` substitution |
| `dapple-types`, `dapple-hash` | `dapple-data`, SDK | Public DTOs and content hashing, shared by server and SDK |

**Redis is not required.** `dapple-data` has a Redis-backed object cache and event publisher, but no service turns them on at startup; only tests do.

## Crate Responsibilities

### dapple-prompt-api

The REST API service built with Axum.

| Component | Purpose |
|-----------|---------|
| Handlers (`src/handler/`) | Request processing, validation, response |
| Routes (`src/route/`) | URL routing, middleware |
| Schemas (`src/schema/`) | Request/response DTOs with schemars |

**Key patterns:**
- Handlers call `dapple-data` query functions
- Responses use public DTOs (never expose internal `id` fields)
- Batch operations via `{ "objs": [...] }` request format

### dapple-prompt-flow

The workflow execution engine.

| Component | Purpose |
|-----------|---------|
| `dispatch_runner` (`execute_dispatch`) | Runs a dispatch: seeds `$in`, runs each step's tasks in order, records attempts, binds computed outputs |
| `StepEngine` (`engine/`) | Parses, security-checks and runs one Nushell script; enforces the `{ payload, signals }` contract |
| `NuFunction` (`func/nu_handler.rs`) | The `dataflow-rs` handler that hands a task's script and input to the `StepEngine` |
| Built-in commands (`commands/`) | `prompt send`, `document render`, `dataset open` and the other commands tasks can call |

**Key patterns:**
- Scripts read their input from `$in` (inputs live in `$in.bindings`) and must return a `{ payload, signals }` record
- A task's `payload` is merged into `$in` for the tasks after it; nothing is passed through files
- External commands are rejected when the script is validated (at ingest and again before it runs)
- A step's tasks run sequentially in authored order and **fail together** — the step stops on the first task failure (no log-and-continue)
- A step's computed outputs **publish once, together, at step completion** — a failed or vetoed step publishes nothing

### dapple-parser

The guide parsing and transformation crate.

| Component | Purpose |
|-----------|---------|
| Fence tokenizer (`fence.rs`) | `:::directive { attrs }` parsing |
| Block classifier (`block.rs`) | Tokens to `ParsedBlock` |
| Transform layer (`transform/`) | `ParsedGuide` to `IngestPlan` |

**Key patterns:**
- `parse_guide()` reads guide directories into `ParsedGuide` AST
- `plan_guide()` transforms to `IngestPlan` (pure, no DB access)
- Derived objects (playbooks, tasks, inference profiles) extracted from directive blocks

### dapple-render

Renders markdown to branded documents with [Typst](https://typst.app), used as a library.

| Component | Purpose |
|-----------|---------|
| Guide books (`lib.rs`, `render_guide_pdf`) | Tag-filtered chapters, cover and bibliography as a PDF |
| Reports (`document.rs`) | `render_document_pdf` and `render_document_html`, behind the `document render` task command |
| Typst backend (`typeset/`) | Markdown to Typst markup, then to PDF, with no file or network access |
| HTML backend (`html.rs`) | Markdown to one self-contained themed page |
| Figures (`chart.rs`, `diagram.rs`) | `chart` and `diagram` code fences to SVG |
| Theme (`theme.rs`) | Palette and branding sizes shared by both backends |
| Tag filter (`filter.rs`) | Block selection by audience |

**Key patterns:**
- Render profiles define tag filter + style config
- Untagged blocks always included; tagged blocks filtered by profile
- Three branding styles: consumer, technical, internal
- A chart or diagram that can't be drawn is shown as its code block; it never fails the render

See [Render Pipeline](../guide-system/render-pipeline.md).

### dapple-sdk

The typed Rust SDK for the API.

| Component | Purpose |
|-----------|---------|
| `DappleClient` | Main client with resource accessors |
| Resource clients (`resource/`) | Typed sub-clients per endpoint |
| `ExternalDappleClient` | The same, for the customer-facing API |
| DTOs (`types.rs`) | Re-exported from `dapple-types`, the crate the server uses |

**Key patterns:**
- Three auth methods: API token, Bearer JWT, Ed25519 service token
- Standard CRUD + non-standard endpoints (multipart ingest, binary render)
- `client.guides().ingest_from_dir()` for guide ingest

### dapple-prompt-conduit

Builds each prompt, picks the model and streams the reply.

| Component | Purpose |
|-----------|---------|
| `TemplateService` (`service/template.rs`) | Picks the prompt body for the model and fills in `$variable` placeholders |
| `ModelService` (`service/model.rs`) | Resolves the model and sampling settings from the journey's inference profiles |
| `LlmService` and the `LlmBackend` trait (`service/llm/`) | Sends the prompt to Anthropic, a local Mistral model or the stub |
| `OverlayService` (`service/overlay.rs`) | Lists the value slots visible to a task's prompts |
| `RagService` (`service/rag.rs`) | Finds relevant guide content with pgvector |
| Other handlers (`handler/`) | Embeddings, summarization, masked-text fill, image composition and document rendering |

**Key patterns:**
- Templates are Fluent messages with `$variable` placeholders. There are no conditionals or loops
- Each backend's `supports()` checks the model's `lineage_key` and `provider_key`
- A prompt sent from a dispatch gets a stack of system messages: the platform frame, the guide's `CONDUITS.md`, the dispatch context, then retrieved guide content
- Overlays (stage → step → task, expose/mask) decide which value slots and bindings a prompt sees

### Other services

| Crate | Purpose |
|-------|---------|
| `dapple-prompt-external-api` | The customer-facing API, with its own signing key and token table. Every query is scoped to the caller's company |
| `dapple-prompt-mock-api` | In-memory mock of the internal API, for client development |
| `conduit-onnx` | Runs embeddings, summarization and masked-text models outside the conduit process. The conduit uses it when `CONDUIT_ONNX_URL` is set |
| `conduit-llm` | Local LLM inference service. The conduit reads `CONDUIT_LLM_URL` but doesn't send prompts to it yet |
| `conduit-media-gateway`, `conduit-oximedia` | Optional video and audio services behind the `vod`, `twitch`, `av` and `audio` task commands |

### dapple-data

The data access layer.

| Component | Purpose |
|-----------|---------|
| Models (`src/model/`) | Internal and DTO types |
| Queries (`src/query/`) | SQLx query functions |
| SQL Sources (`assets/sqlc/`) | `.sqlc` source files (edit these) |
| Generated SQL (`assets/.sql/`) | Compiled output from sql-composer |

**Key patterns:**
- Append-only (no UPDATE in normal flow)
- UNNEST with ordinality for batch inserts
- UUIDv7 primary keys, UUID FKs used directly in JOINs
- sql-composer pipeline: `.sqlc` sources -> `cargo sqlc compose` -> `.sql` output

## Guide Ingest Pipeline

The primary way objects enter the platform is through guide ingest. A guide directory is parsed, transformed, and materialized into database entities. The guide and its derived objects are written in one transaction; asset files are uploaded before it, and embeddings are generated after it commits.

```mermaid
flowchart LR
    A[Guide Directory] --> B[dapple-parser<br/>parse_guide]
    B --> C[ParsedGuide]
    C --> D[plan_guide]
    D --> E[IngestPlan]
    E --> F[dapple-prompt-api<br/>materialize_guide]
    F --> G[(PostgreSQL)]
    G --> H[dapple-sdk<br/>Query API]
```

The `IngestPlan` carries all derived objects:

| Derived Object | Source | Database Target |
|---------------|-----------------|-----------------|
| Playbook + Stages + Steps | `:::stage` / `:::step` | `rev.playbooks`, `rev.stages`, `rev.steps` |
| Tasks | `:::nushell` | `rev.tasks` |
| Brief Packs | `:::brief_pack` | `rev.brief_packs` |
| Inference Profiles | `:::inference_profile` | `rev.inference_profiles` |
| Value Slots | `:::value_slot` | `rev.value_slots` |
| Prompts | `prompts/<name>/*.md` | `rev.prompts` |
| Fluent Messages | `locales/*.ftl` | `rev.fluent_messages` |
| Assets | Non-markdown files | `rev.assets`, `rev.chunks` |

For full details, see [Guide System Internals](../guide-system/parser-architecture.md).

## Data Flow Examples

### Creating a Journey

```
POST /api/journeys/
     ↓
journeys_post_handler()
     ↓
dapple_data::query::journeys::insert_journeys()
     ↓
assets/.sql/journeys/insert_journeys.sql
     ↓
PostgreSQL INSERT ... RETURNING
     ↓
InsertedJourneyModel → Journey DTO
     ↓
JSON Response
```

### Executing a Dispatch

```
POST /api/dispatches/
     ↓
dispatches handler (once the dispatch is ready, hands it to the flow service,
                    or runs it in-process if no flow URL is configured)
     ↓
dapple_prompt_flow::dispatch_runner::execute_dispatch()
     ↓
Seed $in: dispatch intent, prior task payloads, $in.bindings, stage/step params
     ↓
For each step, for each task (in authored order):
  StepEngine::execute_script(script, $in)
       ↓
  Script returns { payload, signals }
       ↓
  Attempt event recorded (payload → context_data, signals → context_metadata)
       ↓
  If the script calls `prompt send`:
    conduit POST /prompt → LlmBackend::execute_streaming()
     ↓
Step cohered → computed outputs bound from the step's payload
```

## Database Schema

The database uses multiple schemas for organization:

| Schema | Purpose |
|--------|---------|
| `rev` | Everything the platform versions and runs: guides, playbooks, briefs, value slots, prompts, journeys, dispatches, assets, companies and usage records |
| `web` | API and service tokens, roles, favorites |
| `auth` | NextAuth.js tables |

**Key tables:**
- `rev.versioned_objects`, `rev.object_paths` — Version and identity records behind every versioned object
- `rev.guides` — Ingested guide versions
- `rev.playbooks`, `rev.stages`, `rev.steps`, `rev.tasks` — Versioned workflow definitions
- `rev.briefs`, `rev.brief_groups`, `rev.brief_packs` — Versioned interview definitions
- `rev.journeys` — User sessions, each pinned to one guide version
- `rev.dispatches` — Workflow execution runs
- `rev.dispatch_intent_bindings` — Values given by the operator or computed by a step
- `rev.dispatch_task_attempts`, `rev.dispatch_task_attempt_events` — What each task did

## Configuration

### Environment Variables

| Variable | Service | Purpose |
|----------|---------|---------|
| `DAPPLE_PROMPT_DATABASE_URL` | API, external API, flow, conduit | PostgreSQL connection |
| `DAPPLE_PROMPT_API_SIGNING_KEY` | API, flow, conduit | JWT signing, and calls between these services |
| `DAPPLE_PROMPT_EXTERNAL_API_SIGNING_KEY` | External API | JWT signing; must differ from the internal key |
| `DAPPLE_PROMPT_FLOW_URL` | API | Flow service; unset runs dispatches in the API process |
| `DAPPLE_PROMPT_CONDUIT_URL` | API, flow | Conduit service |
| `DAPPLE_PROMPT_API_URL` | Conduit, flow | API, for task context |
| `ANTHROPIC_API_KEY` | Conduit | Claude API access |
| `MISTRALRS_MODEL_ID` | Conduit | Run a local GGUF model with mistral.rs |
| `LLM_BACKEND=stub` | Conduit | Answer from the stub model when no real one is configured |
| `EMBEDDING_BACKEND=stub` | Conduit | Serve stub embeddings with no model files |

### Cargo Features

The Anthropic and mistral.rs backends are always compiled in and are turned on by the variables above. `dapple-prompt-conduit` has three optional features, all off by default:

- `candle` — The older Candle-based Mistral backend
- `cuda` / `metal` — GPU acceleration for `candle`

## Next Steps

- [Flow Engine Overview](../flow/overview.md) — Detailed execution model
- [Conduit Overview](../conduit/overview.md) — LLM routing details
- [Data Layer Patterns](../data-layer/query-patterns.md) — SQL conventions
