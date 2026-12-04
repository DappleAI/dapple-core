# Concepts

> **Audience:** :wrench: Prompt Engineers · :robot: Agents
>
> *Product readers: Scan for "Example:" or "Author checklist" sections for actionable guidance. Technical details can be skipped.*

## Introduction

This chapter expands the concise definitions in the Glossary into practical, author-facing concept pages. Use the [Glossary](./glossary.md) for quick lookups; each glossary term links to the matching section in this chapter for more detail, examples, and author guidance.

**Important:** Chapter 02 (Concepts) intentionally follows Chapter 01 (Glossary) one-for-one. If you add, rename, or remove a glossary term, update both files so links remain accurate.

---

## Guide Lifecycle

Everything in the dapple-prompt platform begins with a **guide**. Guides are authored as directories, parsed into structured data, and materialized into the database entities that power workflows. The lifecycle is:

```
guide directory --> parse --> IngestPlan --> materialize --> entities
```

Each stage is deterministic and inspectable. Authors write content once; the platform derives all the objects it needs.

<a id="guide-directory"></a>
### Guide Directory

A guide directory is the on-disk representation of a guide. It contains:

| Path | Purpose |
|------|---------|
| `guide.toml` | Metadata: title, author, version, classification, source path |
| `SUMMARY.md` | Chapter ordering and nesting (mdBook format) |
| `chapters/*.md` | Markdown content with directive blocks |
| `locales/*.ftl` | Fluent localization files (one per locale) |
| `assets/` | Images, documents, and other binary files referenced by content |

The directory is packaged as a tarball for ingest. See [Guide Directory Structure](./guide-directory-structure.md) for the full specification.

<a id="ingest-plan"></a>
### IngestPlan

The `IngestPlan` is the pure transform output produced by `plan_guide()`. It contains everything the materializer needs to create database entities, with no side effects or database access required to produce it.

**Contents of an IngestPlan:**
- Title, description, author, classification, source path (from `guide.toml`)
- Chapters and their blocks (from parsed markdown)
- Card metadata (from `:::brief_pack` Fluent attributes)
- Asset file entries (from `assets/` directory)
- Derived brief packs, playbooks, tasks, inference profiles, and refs (from directive blocks)
- Fluent message sets (from `locales/*.ftl` files, grouped by message key)
- Warnings (non-fatal issues discovered during transform)

The `IngestPlan` is the boundary between parsing and persistence. Use `dry_run=true` on the ingest endpoint to produce an `IngestPlan` without writing to the database.

<a id="derived-objects"></a>
### Derived Objects

Directive blocks in guide chapters are transformed into platform entities during the `plan_guide()` phase:

| Directive Block | Derived Object | Description |
|-----------------|---------------|-------------|
| `:::stage` | Stage in `derived_playbook` | A phase in the playbook |
| `:::step` | Step within a stage | A subgoal within a phase |
| `:::nushell` | Task in `derived_tasks` | A Nushell script to execute |
| `:::brief_pack` | BriefPack in `derived_brief_packs` | A package of debrief forms |
| `:::inference_profile` | InferenceProfile in `derived_inference_profiles` | Model configuration for prompts |
| `:::ref` | Ref in `derived_refs` | Cross-reference to shared content |

The `derived_playbook` captures the full stage/step hierarchy. Stages contain steps, steps reference tasks. The entire structure is extracted from the nesting of directive blocks in the markdown source.

<a id="dapple-sdk"></a>
### The Dapple SDK

The `dapple-sdk` crate provides typed Rust access to the platform. The primary entry point is `DappleClient`, which handles authentication, request batching, and response parsing. See the [API Consumer Guide - SDK Overview](../api-consumer-guide/sdk-overview.md) for usage details.

---

## Core Execution Model

<a id="task"></a>
### Task

A Task is the smallest unit of work: one Nushell script that does one clear job (for example: `collect-personal-data`, `format-resume`). It reads its input from `$in`, where `$in.bindings` holds every value the journey has bound, keyed by value-slot name, and returns a record `{ payload, signals }`. The `payload` is its output; `signals.unsafe = true` vetoes the step.

**Good Tasks:**
- Have a single responsibility
- Read their inputs from `$in.bindings`, not from files or the environment
- Return everything downstream needs in `payload`
- Are safe to run again, because a retry re-runs the whole step

**Example responsibilities:** Extract structured data from free text, render Markdown to PDF, validate an email address.

In the guide authoring workflow, tasks are defined using `:::nushell` directive blocks. The block content becomes the task script, and the block name becomes the task slug.

<a id="step"></a><a id="setup-step"></a>
### Step

A Step is a **dynamic sub-interaction within a [Stage](#stage)** — one round-trip of work (and any operator input it needs) that happens *before* the user navigates to the next stage. If a Stage is the form/pane, its Steps are the AJAXy interactions on that pane: the canonical shape is **generate → pick → refine** (a task generates candidates, the operator picks one, a later step refines the pick). The pick is normally one option; for a fan-out (curate *which subset* survives — "keep these 3") declare the pick slot `cardinality: "multi"` and the refine step receives an array. See [Multi-select picks (keep-N)](./value-slot-overlays.md#multi-select-picks-keep-n--curate-a-subset). A Step runs its Tasks one at a time in authored order, passing each task's `payload` to the next. It stops at the first failure, and its computed outputs are bound only when every task succeeds.

**Multi-step stages are the norm** — that is what Steps are *for*. A single-step stage is the degenerate case (a form with one round-trip), not the model. Author the value slots a *specific* step needs or **produces** at the step level (`:::step { expose: [...] }`).

**Author checklist:**
- [ ] Define the ordered Task list
- [ ] Decide which bindings (`$in.bindings.<slot>`) each Task reads and which payload fields it returns
- [ ] For each computed `:::brief-output`, set the `source_path` that picks its value out of the step's payload
- [ ] Expose at the step level the slots this step needs/produces (including any computed `:::brief-output`) — see [Value-Slot Overlays](./value-slot-overlays.md)

**Example:** `build-resume-step` runs `collect-personal-data` -> `format-resume` -> `render-pdf`.

In guide authoring, steps are defined using `:::step` blocks nested inside `:::stage` blocks.

<a id="authoring-a-steps-tasks"></a>
#### Authoring a step's tasks

A step is an **ordered set of tasks executed as one fail-together unit** — a coherence + retry boundary (it is *not* a database transaction: nothing rolls back, and task attempts, payloads, and assets are always recorded as history). **Multiple tasks per step is the norm.** There are two ways to give a step its tasks, concatenated **nested-first**:

- **Nested (recommended).** Write `:::nushell` blocks as **children inside the `:::step` fence**. They are the step's private tasks, auto-scoped to the step name (`<step-name>/<task-name>`), and run in document order:

  ```
  :::step { name: "Build the menu", expose: ["menu"] }

  :::nushell { name: "get" }
  { payload: { ... }, signals: { } }
  :::

  :::nushell { name: "mangle" }
  { payload: { ... }, signals: { } }
  :::

  :::nushell { name: "check-safety" }
  { payload: { ... }, signals: { } }   # return signals.unsafe = true to veto
  :::

  :::
  ```

- **Referenced.** A `tasks: ["shared-a", "shared-b"]` attribute references shared `:::nushell` blocks defined at stage/chapter level. `task: "x"` is single-task sugar. (There is **no** `task_ref:` attribute.)

Every step needs at least one task; ingest rejects a step with none, even one that only collects operator input. A `:::nushell` with `role: "directive"` is flow control, not a task — see [Directives](./directives.md).

**Runtime rules authors must know:**

- Tasks run in **authored order**; the **first task failure stops the step** (later tasks do not run).
- A task may **veto** with `signals.unsafe = true` (plus an optional `reason`) → the step ends in a terminal `unsafe` phase, **do-not-retry**. An ordinary failure retries via re-dispatch.
- A computed `:::brief-output` (`source_kind: "computed"`) **publishes only when the whole step completes successfully**. Put a safety/validation check **after** the producer task, **in the same step**, or the unsafe value would already be live.

<a id="stage"></a>
### Stage

A Stage is a **static form / pane** the user lands on; advancing to the next stage (stage N → stage N+1) is the real navigation to the next pane. It holds one or more [Steps](#step) — the dynamic sub-interactions on that pane before the user navigates on. A stage's completion is the **roll-up of its steps**: it is `done` when every step is.

In guide authoring, stages are defined using `:::stage` blocks. The nesting of `:::step` blocks within a `:::stage` block defines the stage's step sequence.

<a id="playbook"></a>
### Playbook

A Playbook is the runnable orchestration authors build and package. It contains Stages and Steps arranged to produce a user-visible result. Every playbook belongs to a guide; a guide holds a single playbook, or a group of playbooks related by topic or function.

**Design guidance:** Keep Playbooks focused; prefer several small, related playbooks in one guide over one large playbook.

In the guide authoring workflow, the playbook is a derived object extracted from the hierarchy of `:::stage` and `:::step` directive blocks. Authors do not create playbooks directly; they emerge from the guide structure.

<a id="journey"></a>
### Journey

A Journey is one user's run of one playbook, pinned to an exact guide version: the session in which the user answers what the playbook needs and receives its results. Running a playbook *is* creating a journey; there is no separate run object. A journey stays on its guide version even after the guide is re-ingested.

```mermaid
flowchart LR
  A[User picks Playbook] --> B[Create Journey]
  B --> C[Debrief BriefPack]
  C --> D[Dispatch]
  D --> E[Review & Iterate]
```

---

## Briefs & Debrief Content

<a id="brief"></a>
### Brief / BriefGroup / Brief Pack

| Concept | Description |
|---------|-------------|
| **Brief** | A versioned container for UI elements (inputs, outputs, markdown) used in debrief interviews |
| **BriefGroup** | An atomic collection of related Briefs that must be completed together |
| **Brief Pack** | The top of the form hierarchy: a set of BriefGroups declared in a guide with `:::brief-pack`, linked to that guide version and attached to Journeys at creation time |

**Key rule -- BriefGroup atomicity:** Users must complete all Briefs in a BriefGroup together. Your UI should present all BriefUnits from a single BriefGroup as one form section/screen. A debrief form-screen (a BriefGroup) is distinct from a playbook **step** — a step is a generate→pick→refine sub-interaction within a stage, surfaced via `GET /api/journeys/{id}/steps`.

**Hierarchy:**
```
Brief Pack
  +-- BriefGroup (atomic)
        +-- Brief (versioned)
              +-- BriefUnit (UI element: input, output, markdown, notice)
```

In guide authoring, brief packs are derived from `:::brief_pack` directive blocks. The block's Fluent attributes (`.card-subtitle`, `.card-category`) provide card metadata.

<a id="debrief-ux"></a>
### Debrief UX Patterns

When designing debrief interviews:

- **Never surface internal terms** like "Brief" -- use user-friendly labels like "form" or "step"
- **Structure questions** to minimize ambiguous free-text; prefer constrained inputs (selects, enums) where possible
- **Respect BriefGroup atomicity:** Either all questions in the group are answered or none are accepted

---

## Guides & Structured Content

{{#include ../_foundation/glossary.md:guides-and-content}}

**Key rule -- Guides are setup entities:** Guides provide reference content for journey workflows. They are not runtime execution objects -- no playbook or journey references a guide directly. Instead, agents and users query guide content as needed during journey execution.

**Block directive types vs flow-control directives:** Block directive types (prose, stage, step, nushell, ref) classify *content*. Flow-control directives (JSONLogic) control *execution*. These are distinct systems that share the word "directive." See [Directives and JSONLogic](./directives.md) for flow control; see [Directive Blocks](./directive-blocks.md) for block types.

**Audience tags replace emoji markers in API:** The :wrench:/:clipboard:/:robot: audience markers used in this documentation map to `agent`/`product`/`universal` tags when guide content is stored in the API.

**Guide lifecycle in context:** A guide directory is authored, ingested as a tarball, parsed by `dapple-parser` into a `ParsedGuide`, transformed by `plan_guide()` into an `IngestPlan`, and materialized into database entities. The derived objects (playbooks, tasks, inference profiles, brief packs) become the platform entities that power workflows. See [Ingest Pipeline](./ingest-pipeline.md) for the full pipeline.

**Hierarchy:**
```
Guide (versioned, path-level title + slug)
  +-- Chapter (ordered, nestable)
       +-- Block (directive_type, content, attributes, tags)
```

---

## Artifacts & Files

Tasks don't write files. A task's results are the payload it returns, the bindings made from that payload, and any assets created by built-in commands.

<a id="artifact"></a>
### Payload, Bindings & Assets

A task returns `{ payload, signals }`. The **payload** is its output: it is stored as the task attempt's `context_data` and merged into `$in` for the next task in the step. When the whole step succeeds, each computed `:::brief-output` the step exposes takes its value from the step's payload by `source_path` and **binds** it to a value slot, where every later task reads it as `$in.bindings.<slot>`.

```markdown
:::value-slot { name: "greeting", kind: "text" }
:::

:::brief-output { name: "greeting-output", slot: "greeting", source: "computed", source_path: "/greeting" }
:::
```

Files are **assets**. A task produces one with a built-in command, such as `document render` for Markdown to PDF and HTML, and puts the returned asset UUID in its payload:

```nushell
let doc = ($in.bindings.resume_markdown | document render "Resume")
{ payload: { resume_pdf: $doc.asset_id }, signals: {} }
```

Bind that UUID to an `asset` value slot with a computed `:::brief-output` to show it to the user.

<a id="checkpoint"></a>
### Human Review

Human review is a step that exposes an operator input (for example a `textarea` bound to a `review_notes` slot). The step can't be dispatched until the user answers, and the answer becomes a binding that the step's own task and later tasks read from `$in.bindings`. Like every step, it needs at least one task, even if that task only returns the answer in its payload. There is no checkpoint file.

<a id="logs"></a>
### Logging & Traces

Report counts and flags in `signals`. Everything else is recorded for you: each task attempt's status, payload, signals and error are available from `GET /api/dispatches/{id}/task_attempt`, and the messages and replies of every `prompt send` from `GET /api/dispatches/{id}/task_attempt/{attempt_id}/prompt_responses`.

<a id="async"></a>
### Long-Running Work

A task runs until it returns; `prompt send` waits for the model's reply. Clients follow progress by polling the dispatch and `GET /api/journeys/{id}/steps`. There is no pending file or resume worker.

<a id="errors"></a>
### Errors

A script error fails the task attempt; its message is stored in the attempt's `error_detail`, the step stops, and nothing is bound. Fail on purpose with `error make { msg: "..." }`. To reject a result that ran fine but must not be used, return `signals.unsafe = true` instead. Retry a failed step by creating a new dispatch.

---

## Environment Variables

<a id="env-vars"></a>
### Tasks Get No Environment Variables

Tasks have no environment variables to read and cannot change `$env`. Inputs come from `$in.bindings`; outputs go in the returned `payload`; model settings come from inference profiles. The services themselves are configured with environment variables, but operators set those, not guide authors.

---

## Prompts & LLM Integration

<a id="prompt"></a>
### Prompt, Prompt Template, Prompt ID

| Term | Description |
|------|-------------|
| **Prompt** | The concrete text sent to a model after substitution |
| **Prompt Template** | A reusable file with placeholders like `{{user_text}}` |
| **Prompt ID** | A stable identifier pointing to a specific prompt template and version (e.g., `resume-data-extractor.v1`) |

Place templates in your pack under `prompts/<id>/template.txt` and include example inputs and expected outputs.

In the guide authoring workflow, inference profiles replace hardcoded model references. Authors define `:::inference_profile` directive blocks that specify model configuration via Fluent attributes (`.system-prompt`, `.temperature`, `.max-tokens`), making playbooks model-agnostic.

<a id="conduit"></a>
### Conduit (dapple-prompt-conduit)

The conduit is the runtime bridge that routes prompt text to configured providers and returns model responses. Tasks reach it through the `prompt send` built-in command; the model and its settings come from the journey's inference profiles, so the task itself names only the prompt. See [Prompt Execution and Routing](./dapple-prompt-conduit.md).

<a id="overlays"></a>
### Overlays

Value-slot overlays use `expose` and `mask` on stages and steps to select which value slots a node needs or produces; a task inherits them down the stage → step → task cascade and cannot carry its own. They drive stage and step completion roll-ups, the dispatch-ready gate, and which inputs the operator form shows. When a task's cascade carries at least one overlay, they also filter the binding context available to the conduit; with none, the conduit sees every binding the journey holds. They do not change prompt routing or provider options.

See [Value-Slot Overlays](./value-slot-overlays.md) for authoring and inheritance details.

<a id="fluent"></a>
### Fluent Message

Fluent Messages are a structured exchange model (system/user/assistant/tool) for LLM interactions. The rendered messages of every `prompt send` are stored with the task attempt and can be read back from the API.

In the guide authoring workflow, all localizable text lives in Fluent `.ftl` files under `locales/`. Message keys use kebab-case and correspond to directive block `name` attributes. See [Fluent Localization](./fluent-localization.md) for the full specification.

---

## Model Configuration

<a id="lineage"></a>
### Lineage (Prompting Paradigm)

A Lineage represents how you communicate with a family of models. Think of it as a "language" that models in the same family understand.

| Lineage | Prompting Style | Example Models |
|---------|-----------------|----------------|
| `claude-3-5` | Pseudo-XML structured prompts | Claude Sonnet, Opus, Haiku |
| `gpt-4` | Pseudo-JSON role definitions | GPT-4, GPT-4-turbo |
| `vits` | Speaker config with `speaker_id` | VITS TTS models |
| `flan-t5` | Task prefix + text | FLAN-T5 summarization |

**Key insight:** When you write a prompt template for a lineage, it works for any tier in that lineage. Switching from Sonnet to Opus doesn't require new templates.

<a id="provider"></a>
### Provider

A Provider is where a model is hosted and billed. The same lineage can be hosted by multiple providers:

- **anthropic** - Anthropic's hosted API
- **self-hosted** - Your own infrastructure
- **nvidia-nim** - NVIDIA's inference microservices

<a id="inference-profile"></a>
### InferenceProfile

An InferenceProfile maps prompts to models at Journey creation time. This makes Playbooks model-agnostic.

**Three-Part Journey Composition:**
```
Journey = Playbook + BriefPacks + InferenceProfiles
```

| Component | Purpose |
|-----------|---------|
| Playbook | What tasks to run |
| BriefPacks | What forms users fill out |
| InferenceProfiles | Which models to use |

**Benefits:**
1. Same Playbook works with different InferenceProfiles
2. A/B test model quality without changing workflow logic
3. Self-hosted vs API-hosted is a deployment choice

**Author guidance:**
- Don't hardcode model references in Playbooks
- Design prompt templates for lineages, not specific tiers
- Let InferenceProfiles handle model selection at Journey creation
- In guide authoring, use `:::inference_profile` directive blocks to define profiles declaratively

---

## Best Practices

<a id="idempotency"></a>
### Idempotency & Versioning

- **Idempotency:** Design Tasks so retries are safe or detect and resume partial work
- **Versioning:** Use stable naming patterns for prompts and packs (`resume-data-extractor.v1`, `brief-pack-0.1.0`) and archive incompatible changes

<a id="naming"></a>
### Naming Conventions

Use short kebab-case identifiers for Task/Step/Stage/Playbook names:

| Type | Example |
|------|---------|
| Task | `format-resume`, `render-pdf` |
| Step | `build-resume-step` |
| Stage | `stage-1`, `data-collection` |
| Playbook | `build-resume-playbook` |

In guide authoring, these names come from the `name` attribute in directive blocks and must match the corresponding Fluent message keys in `locales/*.ftl`.

---

## Testing

<a id="scenariocontext"></a>
### ScenarioContext (testing)

`ScenarioContext` is a testing helper referenced in lifecycle tests. It records named batches, created objects, and helps tests wait for required shared dependents.

**Guidance for authors reviewing tests:**
- Name the first batch for an endpoint `"{endpoint}-init"`
- Preserve ordering for multi-row inserts
- Prefer polling `ScenarioContext` for shared dependents rather than sleeping
- When tests fail, log the `CreateXSchema` payload and the lengths of constructed `InsertXArgs`

**Key files:**
- `crates/dapple-prompt-api/tests/`
- `crates/dapple-prompt-api/tests/consumer/mod.rs`
