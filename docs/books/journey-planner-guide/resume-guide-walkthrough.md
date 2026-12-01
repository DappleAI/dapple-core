# Build a Resume -- Guide Authoring Walkthrough

> **Audience:** Guide Authors -- Prompt Engineers

This walkthrough builds a "Build a Resume" scenario using the guide authoring approach. You author a guide directory and ingest it as a tarball. The ingest pipeline parses the content, extracts derived objects (tasks, stages, steps, playbook), and materializes everything atomically.

---

## What We Are Building

A guide called "Build a Resume" that, when ingested, produces:

| Entity | Name | Source |
|--------|------|--------|
| Guide | Build a Resume | `guide.toml` + chapters |
| Value Slots | `full_name`, `email`, `work_history`, `resume_markdown`, `resume_pdf`, `review_notes` | `:::value-slot` blocks |
| Brief Pack | `resume-input` | `:::brief_pack` block, with its brief and brief group |
| Task | `collect-personal-data` | `:::nushell` block |
| Task | `format-resume` | `:::nushell` block |
| Task | `render-pdf` | `:::nushell` block |
| Task | `record-review` | `:::nushell` block |
| Step | `build-resume-step` | `:::step` block |
| Step | `review-step` | `:::step` block |
| Stage | `build` | `:::stage` block |
| Stage | `review` | `:::stage` block |
| Playbook | Build a Resume | Derived from the stage/step hierarchy |
| Inference Profile | `resume-reviewer` | `:::inference_profile` block |
| Guide Card | -- | `[card]` section in `guide.toml` |

The user answers three questions (name, email, work history). One step then checks the answers, lays them out as Markdown, and renders a PDF. A second stage asks a reviewer for notes.

---

## Step 1: Create the Directory Structure

```
build-resume/
  guide.toml
  SUMMARY.md
  CONDUITS.md
  src/
    intro.md
    building.md
  locales/
    en.ftl
  assets/
    images/
      resume-card.jpg
```

The `src/` directory contains chapter markdown files. The `locales/` directory contains Fluent translation files. The `assets/` directory holds images and other binary files that will be uploaded through the asset pipeline. `CONDUITS.md` is required at the root of every guide: it tells the model how to read this guide's bindings and prose, and is sent with every prompt the guide's tasks make.

---

## Step 2: Write `guide.toml`

The guide metadata file defines the guide's identity and card configuration:

```toml
title = "Build a Resume"
description = "Builds a professional PDF resume from user input"
author = "Dapple Team"
classification = "workflow"
version = "1.0.0"

[card]
image = "assets/images/resume-card.jpg"
color = "#2D6A4F"
accent = "#95D5B2"
```

**Field reference:**

| Field | Required | Description |
|-------|----------|-------------|
| `title` | Yes | Guide title. Becomes the guide's display name and slug source. |
| `description` | No | Short description for search and card display. |
| `author` | No | Author name for attribution. |
| `classification` | No | Guide type: `"workflow"`, `"reference"`, `"tutorial"`, etc. |
| `version` | No | Semver string. Defaults to `0.0.1` if omitted. |
| `[card].image` | No | Relative path to the card image file within the guide directory. |
| `[card].color` | No | Primary card background color (CSS hex). |
| `[card].accent` | No | Secondary accent color (CSS hex). |

Note: The `[card]` section contains only locale-independent visual properties. Subtitle and category text are Fluent attributes on the `:::brief_pack` message (see Step 5).

---

## Step 3: Write `SUMMARY.md`

The `SUMMARY.md` file defines the chapter structure, mirroring mdBook conventions:

```markdown
# Summary

- [Introduction](./src/intro.md)
- [Building the Resume](./src/building.md)
```

Each line maps to a chapter in the ingested guide. Nesting (indentation) creates parent-child chapter relationships:

```markdown
- [Getting Started](./src/getting-started.md)
  - [Prerequisites](./src/prerequisites.md)
  - [Installation](./src/installation.md)
```

A directive block must open and close within one chapter file. Each chapter that contains `:::stage` blocks becomes its own playbook, so the stages of one playbook belong in the same chapter. That is why both stages live in `building.md`.

---

## Step 4: Write Chapter Files with Directives

Chapter files use fenced directive blocks (`:::directive { attrs }`) to define content that maps to platform entities.

### `src/intro.md` -- Value Slots, Briefs, and the Brief Pack

```markdown
# Build a Resume

Welcome to the Build a Resume guide. This workflow collects your personal
information, formats it into a professional layout, and renders a PDF.

:::value-slot { name: "full_name", kind: "text" }
:::

:::value-slot { name: "email", kind: "text" }
:::

:::value-slot { name: "work_history", kind: "text" }
:::

:::value-slot { name: "resume_markdown", kind: "text" }
:::

:::value-slot { name: "resume_pdf", kind: "asset" }
:::

:::value-slot { name: "review_notes", kind: "text" }
:::

:::brief-input { name: "full-name-input", control: "text", slot: "full_name" }
:::

:::brief-input { name: "email-input", control: "text", slot: "email" }
:::

:::brief-input { name: "work-history-input", control: "textarea", slot: "work_history" }
:::

:::brief-output { name: "resume-preview", slot: "resume_markdown", source: "computed", source_path: "/resume_markdown", display: "markdown", title: "Your resume" }
:::

:::brief-output { name: "resume-download", slot: "resume_pdf", source: "computed", source_path: "/resume_pdf", display: "file", title: "Download PDF" }
:::

:::brief-input { name: "review-notes-input", control: "textarea", slot: "review_notes" }
:::

:::brief { name: "resume-brief", units: ["full-name-input", "email-input", "work-history-input", "resume-preview", "resume-download", "review-notes-input"] }
:::

:::brief-group { name: "resume-group", briefs: ["resume-brief"] }
:::

:::brief_pack { name: "resume-input", groups: ["resume-group"] }
:::

:::inference_profile { name: "resume-reviewer" }
:::
```

- Each `:::value-slot` declares a named value the journey can hold. Tasks read bound values as `$in.bindings.<slot-name>`.
- Each `:::brief-input` asks the user for a value and binds the answer to its slot.
- Each `:::brief-output` with `source: "computed"` is filled by a step: when the step succeeds, the runtime takes the value at `source_path` in the step's payload and binds it to the slot. `/resume_markdown` is a JSON pointer to the `resume_markdown` field.
- The brief, brief group and `:::brief_pack` package these units into the form the user fills in. Its content text, card subtitle and card category come from the Fluent file (see Step 5).
- The `:::inference_profile` block declares a model configuration named `resume-reviewer`. Its description, system prompt and model parameters are Fluent attributes.

### `src/building.md` -- Stages, Steps, and Nushell Tasks

```markdown
# Building the Resume

:::stage { name: "build", tags: [universal] }

:::step { name: "build-resume-step", expose: ["full_name", "email", "work_history", "resume_markdown", "resume_pdf"], tags: [agent] }

:::nushell { name: "collect-personal-data", version: "1.0.0", tags: [agent] }
# The operator's answers arrive in $in.bindings, keyed by value-slot name.
let answers = $in.bindings
let full_name = ($answers.full_name? | default "" | str trim)
let email = ($answers.email? | default "" | str trim)

if ($full_name | is-empty) or ($email | is-empty) {
    error make { msg: "Name and email are required" }
}

# One job per line, e.g. "Engineer, Acme Corp, 2019 - 2024".
let jobs = ($answers.work_history? | default "" | lines | str trim | where {|line| $line != "" })

{
    payload: { full_name: $full_name, email: $email, jobs: $jobs }
    signals: { job_count: ($jobs | length) }
}
:::

:::nushell { name: "format-resume", version: "1.0.0", tags: [agent] }
# The previous task's payload (full_name, email, jobs) is merged into $in.
let data = $in

let header = [$"# ($data.full_name)" "" $"**Email:** ($data.email)" "" "## Work History" ""]
let history = ($data.jobs | each {|job| $"- ($job)" })

{
    payload: { resume_markdown: ($header | append $history | str join "\n") }
    signals: { formatted: true }
}
:::

:::nushell { name: "render-pdf", version: "1.0.0", tags: [agent] }
# document render turns Markdown into a PDF asset (and an HTML one).
let data = $in
let doc = ($data.resume_markdown | document render $"Resume: ($data.full_name)")

{
    payload: { resume_pdf: $doc.asset_id }
    signals: { rendered: true }
}
:::

:::

:::

:::stage { name: "review", tags: [universal] }

:::step { name: "review-step", expose: ["review_notes"], tags: [universal] }

:::nushell { name: "record-review", version: "1.0.0", tags: [agent] }
# The reviewer's notes are an operator answer, so they arrive as a binding.
let notes = ($in.bindings.review_notes? | default "" | str trim)
{
    payload: { review_notes: $notes }
    signals: { has_notes: ($notes | is-not-empty) }
}
:::

:::

:::
```

Key points about this chapter:

- The `:::stage` block opens a stage. Everything until its closing `:::` belongs to it.
- The `:::step` block declares a step. Its tasks are the `:::nushell` blocks written **as children inside the step fence** -- the recommended "nested" form. Nested tasks are the step's private tasks, auto-scoped to the step name (`build-resume-step/collect-personal-data`), and run in document order. A step is an ordered set of tasks that runs as one fail-together unit; multiple tasks per step is the norm.
- `expose` lists the value slots the step needs or produces. `build-resume-step` can't be dispatched until the user has answered `full_name`, `email` and `work_history`; it produces `resume_markdown` and `resume_pdf`.
- **How data flows.** Each task reads `$in` and returns `{ payload, signals }`. `collect-personal-data` reads the user's answers from `$in.bindings`. Its payload (`full_name`, `email`, `jobs`) is merged into `$in` for `format-resume`, whose payload (`resume_markdown`) is in turn merged into `$in` for `render-pdf`. Nothing is written to disk.
- **Files are assets.** `render-pdf` can't run external programs (tasks run in a sandbox). It pipes the Markdown into the built-in `document render` command, which stores a PDF and an HTML page as assets and returns their UUIDs. The task returns the PDF's UUID as `resume_pdf`.
- **Computed outputs bind at the end.** Only when all three tasks have succeeded does the runtime bind `resume_markdown` and `resume_pdf` from the step's payload. If any task fails (for example, `error make` when the name is missing), the step stops and nothing is bound.
- **Every step needs a task.** Ingest rejects a step with no task, so the review step has a small one: the reviewer's notes are an operator answer, and `record-review` returns them as its payload.
- The `:::nushell` blocks include `name` and `version` attributes for slug-based deduplication -- if a task with the same slug and version already exists in the database, the existing task is reused.
- Nushell blocks keep their inline content (scripts are not localized). All other directive types defer their content to Fluent messages.
- The `tags` attribute controls audience filtering: `[agent]` means the block is relevant to LLM agents and technical consumers.

### `CONDUITS.md`

```markdown
# Conduit Context -- Build a Resume

## Bindings

- `full_name`, `email` (text): entered by the user.
- `work_history` (text): entered by the user, one job per line.
- `resume_markdown` (text): the resume, computed by `format-resume`.
- `resume_pdf` (asset): the rendered PDF.
- `review_notes` (text): entered by the reviewer.
```

---

## Step 5: Write the Fluent Locale File

Create `locales/en.ftl` with message keys matching the directive `name` attributes:

```ftl
# locales/en.ftl

# Stage descriptions
build = Build
    .description = Collect your details, format them, and render the PDF.

review = Review
    .description = A reviewer reads the resume and leaves notes.

# Step descriptions
build-resume-step = Build the resume
    .description = Check your details, lay them out in Markdown, and render a PDF.

review-step = Review the resume
    .description = Read the generated resume and note anything to change.

# Brief inputs
full-name-input = Full name
    .label = What is your full name?

email-input = Email
    .label = What email address should employers use?

work-history-input = Work history
    .label = List your jobs, one per line.
    .help = For example: Engineer, Acme Corp, 2019 - 2024
    .placeholder = Engineer, Acme Corp, 2019 - 2024

review-notes-input = Review notes
    .label = Anything to change?

# Brief pack content
resume-input =
    The Resume Input pack collects your personal details and work history
    to generate a professional PDF resume.
    .card-subtitle = Ready to build your resume?
    .card-category = workflow

# Inference profile
resume-reviewer =
    Review generated resumes for completeness, formatting quality, and
    professional tone.
    .description = AI-assisted resume quality review
    .system-prompt = You are a professional resume reviewer. Evaluate the
        resume for completeness, formatting consistency, and professional
        tone. Provide specific, actionable feedback.
    .temperature = 0.3
    .max-tokens = 1024
```

**Key conventions:**

- Message keys use **kebab-case** and must match the `name` attribute in directive blocks.
- The message body (indented text after the key) becomes the localized content for that entity.
- **Fluent attributes** (lines starting with `.key = value`) carry structured metadata:
  - `.card-subtitle` and `.card-category` on brief pack messages provide card UI metadata.
  - `.label`, `.help` and `.placeholder` on brief input messages are the question text the user sees.
  - `.description`, `.system-prompt`, `.temperature`, `.max-tokens` on inference profile messages configure the model.

To support additional locales, add more `.ftl` files (e.g., `locales/pt-BR.ftl`) with the same message keys and translated bodies.

---

## Step 6: Validate with a Dry Run

Before committing to a full ingest, run a dry-run validation to check for errors and review the planned entity counts.

### Using the Rust SDK

```rust
use dapple_sdk::{DappleClient, types::IngestParams};
use std::path::Path;

let client = DappleClient::with_api_token(
    "https://api.example.com",
    "dpl_your_token",
);

let response = client.guides().ingest_from_dir(
    &Path::new("./build-resume"),
    IngestParams { dry_run: true, source_path: None },
).await?;

println!("Status: {}", response.status);
println!("Details: {}", serde_json::to_string_pretty(&response.extra)?);
```

### Using curl

```bash
cd build-resume
tar czh -f ../build-resume.tar.gz .
cd ..

curl -X POST https://api.example.com/api/guides/ingest?dry_run=true \
  -H "Authorization: Bearer dpl_your_token" \
  -F "file=@build-resume.tar.gz"
```

### Expected Dry-Run Output

```json
{
  "valid": true,
  "errors": [],
  "warnings": [],
  "summary": {
    "title": "Build a Resume",
    "chapters": 2,
    "blocks": 26,
    "assets": 1,
    "derived_playbook_stages": 2,
    "derived_brief_packs": 1,
    "derived_tasks": 4,
    "derived_inference_profiles": 1,
    "deprecation_level": null,
    "deprecation_reason": null
  }
}
```

Review the summary to confirm the entity counts match your expectations. Check the `warnings` array for any issues with unnamed blocks, missing Fluent keys, or other non-fatal problems.

---

## Step 7: Full Ingest

Once validation passes, run the full ingest to materialize everything to the database.

### Using the Rust SDK

```rust
let response = client.guides().ingest_from_dir(
    &Path::new("./build-resume"),
    IngestParams {
        dry_run: false,
        source_path: Some("guides/build-resume".into()),
    },
).await?;

println!("Guide object_id: {:?}", response.extra.get("guide"));
println!("Derived objects: {:?}", response.extra.get("derived_objects"));
```

The `source_path` parameter records where this guide lives in your source repository. It is stored as metadata on the guide entity and used for traceability.

### Using curl

```bash
curl -X POST "https://api.example.com/api/guides/ingest?source_path=guides/build-resume" \
  -H "Authorization: Bearer dpl_your_token" \
  -F "file=@build-resume.tar.gz"
```

### Response

The response includes the created guide and all derived object IDs:

```json
{
  "status": "success",
  "guide": {
    "object_id": "019...",
    "path_object_id": "019...",
    "title": "Build a Resume",
    "slug": "build-resume",
    "version_major": 1,
    "version_minor": 0,
    "version_patch": 0,
    "chapters": [ ... ],
    "created_at": "2026-02-18T..."
  },
  "derived_objects": {
    "playbook_object_id": "019...",
    "task_object_ids": ["019...", "019...", "019...", "019..."],
    "inference_profile_object_ids": ["019..."],
    "brief_pack_object_ids": []
  }
}
```

---

## Step 8: Verify Derived Entities

After ingest, confirm that the derived entities were created correctly.

### Verify the Guide

```rust
let guide = client.guides().get_by_slug("build-resume").await?;
println!("Guide: {} (v{}.{}.{})",
    guide.title,
    guide.version_major,
    guide.version_minor,
    guide.version_patch,
);
```

### Verify Tasks

Nested tasks are named after their step (`build-resume-step/collect-personal-data`). Slugs keep only letters, digits, `-` and `_`, so the slash disappears:

```rust
let tasks = client.tasks().list_by_slugs(
    vec![
        "build-resume-stepcollect-personal-data".into(),
        "build-resume-stepformat-resume".into(),
        "build-resume-steprender-pdf".into(),
        "review-steprecord-review".into(),
    ],
    None,
).await?;
println!("Tasks created: {}", tasks.len());
for task in &tasks {
    println!("  - {} ({})", task.name, task.object_id);
}
```

### Verify the Playbook

```rust
let playbooks = client.playbooks().list_by_slugs(
    vec!["build-a-resume".into()],
    None,
).await?;
if let Some(pb) = playbooks.first() {
    println!("Playbook: {} with {} stages",
        pb.name,
        pb.stages.len(),
    );
}
```

### Verify Guide Cards

```rust
let cards = client.guides().cards(None).await?;
for card in &cards {
    println!("Card: {} - color: {:?}", card.title, card.color);
}
```

---

## Step 9: Publish a New Version

When you update the guide content, ingest a new version under the existing path:

1. Update `guide.toml` with a new version:
   ```toml
   version = "1.1.0"
   ```

2. Make your content changes (edit chapters, add blocks, update locales).

3. Ingest as a PATCH:
   ```rust
   let tarball = std::fs::read("build-resume-v1.1.tar.gz")?;
   let response = client.guides().ingest_version(
       existing_path_object_id,
       tarball,
       IngestParams { dry_run: false, source_path: None },
   ).await?;
   ```

   Or via curl:
   ```bash
   curl -X PATCH "https://api.example.com/api/guides/<path_object_id>/ingest" \
     -H "Authorization: Bearer dpl_your_token" \
     -F "file=@build-resume-v1.1.tar.gz"
   ```

The path (and slug) remain stable. The new version is accessible via the same slug query, while older versions can be retrieved via `list_by_path_ids`.

---

## Guide Authoring vs Manual API Approach

| Aspect | Guide Authoring (this walkthrough) | Manual API (Nushell-first walkthrough) |
|--------|-----------------------------------|---------------------------------------|
| Entity creation | Automatic from directives | Explicit POST per entity |
| Localization | Built-in via Fluent `.ftl` files | Not applicable |
| Versioning | `guide.toml` version field | Manual PATCH calls |
| Deduplication | Automatic slug+version matching | Caller must check |
| Atomicity | Single transaction | Multiple API calls |
| Card creation | `[card]` section in `guide.toml` | Not covered |
| Asset upload | Automatic from `assets/` directory | Separate draft/chunk/finalize |
| Validation | `dry_run=true` pre-flight check | No equivalent |

The guide authoring approach is recommended for workflows where the content, tasks, and playbook structure are tightly coupled and authored together. The manual API approach is better suited for programmatic entity creation where each component is managed independently.

---

## Checklist

Before ingesting your guide, verify:

- [ ] `guide.toml` has a `title` field (required)
- [ ] `guide.toml` `version` is valid semver (if present)
- [ ] `SUMMARY.md` lists all chapter files with correct relative paths
- [ ] Every `:::nushell` block has a `name` attribute
- [ ] Every `:::stage` and `:::step` block has a `name` attribute
- [ ] `CONDUITS.md` exists at the guide root
- [ ] Every step has at least one task -- nested `:::nushell` children (recommended), or a `tasks: ["a","b"]` / `task: "x"` reference to a `:::nushell` block name that exists in the guide
- [ ] Each directive block opens and closes in the same chapter file, and each playbook's stages are in one chapter
- [ ] Every task reads its inputs from `$in.bindings` (or from earlier tasks' payload fields in `$in`) and returns `{ payload, signals }`
- [ ] Every slot a task reads or a computed output fills is declared with `:::value-slot` and listed in the step's `expose`
- [ ] Every computed `:::brief-output` has a `source_path` that matches a field of the step's payload
- [ ] `locales/en.ftl` contains a message key for every named non-nushell directive block
- [ ] Fluent message keys use kebab-case and match directive `name` attributes exactly
- [ ] Asset files referenced in `guide.toml` (card image) exist in the guide directory
- [ ] No symlinks in the directory (or use `tar czh` to dereference)
- [ ] Dry run passes with expected entity counts and no unexpected warnings
