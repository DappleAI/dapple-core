# Appendix — File Map & Reference

> **Audience:** :wrench: Prompt Engineers · :robot: Agents

Quick reference for codebase locations and key concepts.

---

## File Map

### Data Layer (`dapple-data`)

| Location | Contents |
|----------|----------|
| `crates/dapple-data/migrations/` | Database migrations |
| `crates/dapple-data/assets/sqlc/**` | SQL query sources (`.sqlc`) |
| `crates/dapple-data/assets/.sql/**` | Generated SQL query files (do not edit) |
| `crates/dapple-data/src/model/**` | Rust model definitions |
| `crates/dapple-data/src/query/**` | Query functions |

### API Layer (`dapple-prompt-api`)

| Location | Contents |
|----------|----------|
| `crates/dapple-prompt-api/src/handler/**` | HTTP handlers |
| `crates/dapple-prompt-api/src/schema/**` | Request/response schemas |
| `crates/dapple-prompt-api/src/route/**` | Route definitions |
| `crates/dapple-prompt-api/tests/` | Integration tests |

### Guide Data

| Location | Contents |
|----------|----------|
| `crates/dapple-data/assets/sqlc/guides/**` | Guide SQL query sources |
| `crates/dapple-data/src/model/guides.rs` | Guide model definitions |
| `crates/dapple-data/src/query/guides.rs` | Guide query functions |
| `crates/dapple-prompt-api/src/handler/guides.rs` | Guide API handlers |
| `crates/dapple-prompt-api/src/schema/guides.rs` | Guide request/response schemas |

### Runtime (`dapple-prompt-flow`, `dapple-prompt-conduit`)

| Location | Contents |
|----------|----------|
| `crates/dapple-prompt-flow/` | Workflow execution engine |
| `crates/dapple-prompt-flow/src/dispatch_runner.rs` | Runs a dispatch's steps and tasks; builds each task's `$in` |
| `crates/dapple-prompt-flow/src/engine/` | Nushell engine, `{ payload, signals }` contract check, security policy |
| `crates/dapple-prompt-flow/src/commands/` | Dapple's built-in Nushell commands |
| `crates/dapple-prompt-conduit/` | LLM routing service |

---

## Guide Directory File Reference

| File/Directory | Required | Description |
|----------------|----------|-------------|
| `guide.toml` | Yes | Guide metadata (title, description, version, card, deprecation) |
| `SUMMARY.md` | Yes | Chapter ordering and hierarchy |
| `CONDUITS.md` | Yes | Guide frame given to the model on every prompt (guide root only) |
| `src/*.md` (or `*.md`) | Yes | Chapter content with directive blocks |
| `locales/*.ftl` | No | Fluent localization files (one per locale) |
| `assets/` | No | Binary assets (images, documents) |
| `scripts/<name>.nu` | No | Script for the `:::nushell` block named `<name>`, used instead of its inline content |

### Directive Block Types

| Type | Content Source | Creates |
|------|--------------|---------|
| `prose` | Fluent | -- (narrative content) |
| `stage` | Fluent | Stage in derived playbook |
| `step` | Fluent | Step in derived playbook |
| `nushell` | Inline | Task entity |
| `brief_pack` | Fluent | Brief pack entity |
| `inference_profile` | Fluent | Inference profile entity |
| `ref` | Inline | Shared content reference |
| `block` | Fluent | Generic content block |

---

## Quick Glossary

| Term | Definition |
|------|------------|
| **Journey** | Runtime instance of a Playbook assigned to a user |
| **Playbook** | Authored workflow composed of Stages, Steps, and Tasks |
| **Stage** | Major phase in a Playbook (e.g., data collection, review) |
| **Step** | Ordered group of Tasks within a Stage |
| **Task** | Atomic unit of work: one Nushell script that reads `$in` and returns `{ payload, signals }` |
| **Brief** | Versioned container for debrief UI elements |
| **BriefGroup** | Atomic grouping of Briefs (must complete together) |
| **BriefPack** | Versioned bundle of BriefGroups assigned to Journeys |
| **Dispatch** | A run of one or more Steps of a Journey |
| **Debrief** | User interview to collect input data |
| **Guide** | Versioned structured documentation entity (chapters, blocks, tags) |
| **Guide Directory** | On-disk structure containing `guide.toml`, `SUMMARY.md`, chapters, `locales/`, and `assets/` |
| **guide.toml** | Metadata file at the root of a guide directory defining title, description, version, card, and deprecation |
| **GuideChapter** | Ordered section within a Guide, can be nested |
| **GuideBlock** | Content unit with directive_type, content, attributes, and tags |
| **Directive Block** | A fenced content block in guide markdown (`:::type { attrs } ... :::`) that maps to a platform entity |
| **IngestPlan** | The pure transform output from `plan_guide()` containing all derived objects and metadata |
| **Dry Run** | Validation-only ingest mode (`dry_run=true`) that returns parsed results without writing to the database |
| **Dapple SDK** | Typed Rust HTTP client (`dapple-sdk` crate) providing ergonomic access to all API resources |

---

## Key Schemas

### Task return value

```nushell
{
    payload: { greeting: "Hello, Ada!" }   # stored as the attempt's context_data
    signals: { greeted: true }             # stored as context_metadata.signals
}
```

### Task attempt (`GET /api/dispatches/{id}/task_attempt`)

| Field | Contents |
|-------|----------|
| `status` | `queued`, `running`, `ok`, `failed`, `canceled` or `unsafe` |
| `context_data` | The task's `payload` |
| `context_metadata` | Includes `signals`, and `error_class` on failure |
| `error_detail` | The error message when the attempt failed |

Related: `.../task_attempt/{attempt_id}/events` (event history) and `.../task_attempt/{attempt_id}/prompt_responses` (every `prompt send` with its rendered messages and response).

---

## Known Gaps & Roadmap

See `AGENTS.md` for documented API gaps:

- BriefGroup fetch endpoint
- Batch fetch for BriefPacks
- Dispatch interrupt API
- Journey state transitions

---

## Related Documentation

- [Guide Directory Structure](./guide-directory-structure.md) -- Anatomy of a guide directory
- [Ingest Pipeline](./ingest-pipeline.md) -- How guide tarballs are parsed, transformed, and materialized
- [Directives and JSONLogic](./directives.md) -- Flow control with JSONLogic
- [Task Execution Runtime](./dapple-prompt-flow.md) -- Nushell task execution
- [Prompt Execution and Routing](./dapple-prompt-conduit.md) -- LLM routing layer
- **API Consumer Guide:** [SDK Overview](../api-consumer-guide/sdk-overview.md), [API Patterns](../api-consumer-guide/api-patterns.md), [API Cookbook](../api-consumer-guide/api-cookbook.md)
- [CLAUDE.md](https://github.com/DappleAI/dapple-core/blob/main/CLAUDE.md) -- Development guidelines
- [AGENTS.md](https://github.com/DappleAI/dapple-core/blob/main/AGENTS.md) -- Agent-specific guidance
