# Architecture Overview

> **Audience:** Backend Developers · Platform Engineers

This chapter provides a high-level view of the dapple-prompt platform architecture.

## System Components

```mermaid
graph TB
    subgraph "External"
        Client[Web/Mobile Client]
        LLM[LLM Providers]
        SDK[dapple-sdk<br/>Typed Client]
    end

    subgraph "dapple-prompt"
        API[dapple-prompt-api<br/>REST API]
        Parser[dapple-parser<br/>Guide Parser]
        Render[dapple-render<br/>PDF Renderer]
        Flow[dapple-prompt-flow<br/>Workflow Engine]
        Conduit[dapple-prompt-conduit<br/>LLM Router]
        Fluent[dapple-fluent<br/>Template Engine]
        Data[dapple-data<br/>Data Layer]
    end

    subgraph "Infrastructure"
        PG[(PostgreSQL)]
        Redis[(Redis)]
    end

    Client -->|HTTP| API
    SDK -->|HTTP| API
    API -->|Parse| Parser
    API -->|Render| Render
    API -->|Query| Data
    API -->|Dispatch| Flow
    Flow -->|Prompt| Conduit
    Conduit -->|Resolve| Fluent
    Conduit -->|API Call| LLM
    Data -->|SQL| PG
    Flow -->|Cache| Redis
```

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

The PDF rendering crate.

| Component | Purpose |
|-----------|---------|
| Tag filter (`filter.rs`) | Block selection by audience |
| Markdown renderer (`markdown.rs`) | Content to PDF elements |
| Style system (`style.rs`) | Branding configuration |

**Key patterns:**
- Render profiles define tag filter + style config
- Untagged blocks always included; tagged blocks filtered by profile
- Three branding styles: consumer, technical, internal

### dapple-sdk

The typed Rust SDK for the API.

| Component | Purpose |
|-----------|---------|
| `DappleClient` | Main client with resource accessors |
| Resource clients (`resource/`) | Typed sub-clients per endpoint |
| Code generation (`generated.rs`) | typify from OpenAPI spec |

**Key patterns:**
- Three auth methods: API token, Bearer JWT, Ed25519 service token
- Standard CRUD + non-standard endpoints (multipart ingest, binary render)
- `client.guides().ingest_from_dir()` for guide ingest

### dapple-prompt-conduit

The LLM routing and template service.

| Component | Purpose |
|-----------|---------|
| LlmBackend trait | Provider abstraction |
| TemplateEngine | Handlebars rendering |
| OverlayService | Value-slot visibility (expose/mask) for a task's prompts |

**Key patterns:**
- Backend selection via `lineage_key` in ModelConfig
- Templates use Handlebars with context data
- Overlays (stage → step → task, expose/mask) decide which value slots and bindings a prompt sees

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

The primary way objects enter the platform is through guide ingest. A guide directory is parsed, transformed, and materialized into database entities in a single transaction.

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

| Derived Object | Source Directive | Database Target |
|---------------|-----------------|-----------------|
| Playbook + Stages + Steps | `:::stage` / `:::step` | `rev.playbooks`, `rev.stages`, `rev.steps` |
| Tasks | `:::nushell` | `rev.tasks` |
| Brief Packs | `:::brief_pack` | `rev.brief_packs` |
| Inference Profiles | `:::inference_profile` | `rev.inference_profiles` |
| Fluent Messages | `locales/*.ftl` | `rev.fluent_messages` |
| Assets | Non-markdown files | `rev.assets`, `rev.chunks` |

For full details, see [Guide System Internals](../guide-system/parser-architecture.md).

## Data Flow Examples

### Creating a Journey

```
POST /api/journeys/
     ↓
JourneyHandler::create()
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
| `web` | User-facing features, sessions, API tokens |
| `rev` | Analytics, billing, audit logs |
| `auth` | NextAuth.js tables |

**Key tables:**
- `web.journeys` — User workflow sessions
- `web.playbooks` — Workflow templates
- `rev.briefs` — Versioned brief definitions
- `rev.brief_groups` — Atomic brief bundles
- `rev.dispatches` — Workflow execution runs

## Configuration

### Environment Variables

| Variable | Service | Purpose |
|----------|---------|---------|
| `DAPPLE_PROMPT_DATABASE_URL` | All | PostgreSQL connection |
| `DAPPLE_PROMPT_API_SIGNING_KEY` | API | JWT signing |
| `ANTHROPIC_API_KEY` | Conduit | Claude API access |
| `MISTRAL_ENABLED` | Conduit | Enable local Mistral |

### Feature Flags

Conduit LLM backends are enabled via Cargo features:
- `anthropic` — Anthropic Claude (default)
- `mistral` — Local Mistral via Candle
- `cuda` / `metal` — GPU acceleration

## Next Steps

- [Flow Engine Overview](../flow/overview.md) — Detailed execution model
- [Conduit Overview](../conduit/overview.md) — LLM routing details
- [Data Layer Patterns](../data-layer/query-patterns.md) — SQL conventions
