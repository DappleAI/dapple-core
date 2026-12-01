# Resume Guide -- Full Example

> **Audience:** Guide Authors - Prompt Engineers

This example shows a complete guide directory: value slots, a brief pack with its brief and group, a playbook with three stages, four tasks, an inference profile, a promotional card, and a full set of Fluent messages. It also shows how data moves through a playbook: from the user's answers, through task payloads and computed outputs, to a rendered PDF asset.

This replaces the earlier `resume-playbook.md` and `ordered-setup-step.md` examples, which predated the guide ingest system.

---

## Directory Structure

```
build-resume/
├── guide.toml
├── SUMMARY.md
├── CONDUITS.md
├── intro.md
├── building.md
├── review.md
├── locales/
│   └── en.ftl
└── assets/
    └── images/
        └── resume-card.jpg
```

---

## File Contents

### guide.toml

A fully populated metadata file demonstrating all supported sections.

```toml
title = "Build a Resume"
description = "Answer a few questions and get a polished PDF resume."
author = "Product Team"
classification = "workflow"
version = "1.0.0"

[card]
image = "assets/images/resume-card.jpg"
color = "#2D6A4F"
accent = "#95D5B2"
```

Field reference:

| Field | Required | Purpose |
|-------|----------|---------|
| `title` | Yes | Guide title, also used as the derived playbook name |
| `description` | No | Short summary for listings and search results |
| `author` | No | Provenance metadata |
| `classification` | No | Freeform category string (e.g., "workflow", "reference") |
| `version` | No | Semantic version string, validated as semver (e.g., "1.0.0", "0.1.0-dev") |
| `[card]` | No | Promotional card for UI display |
| `card.image` | No | Relative path to an image file in the guide's `assets/` directory |
| `card.color` | No | Primary card background color (hex) |
| `card.accent` | No | Accent color (hex) |

Note that `card.subtitle` and `card.category` are not TOML fields. Under the Fluent-native model, these are Fluent attributes on the brief pack message (`.card-subtitle` and `.card-category` in the `.ftl` file). Legacy TOML files that still contain these fields will have them silently ignored.

---

### SUMMARY.md

Three chapters spanning the full resume workflow.

```markdown
# Summary

- [Introduction](./intro.md)

# Building

- [Building Your Resume](./building.md)

# Review

- [About the Review](./review.md)
```

---

### CONDUITS.md

Required at the guide root. It is the model's key to this guide: what each binding means and how to read the prose. It is sent with every prompt the guide's tasks make.

```markdown
# Conduit Context -- Build a Resume

## Bindings

- `full_name`, `email` (text): entered by the user.
- `work_history` (text): entered by the user, one job per line.
- `profile` (json): the user's answers, checked and structured by `collect-personal-data`.
- `resume_markdown` (text): the formatted resume.
- `resume_pdf` (asset): the rendered PDF.
- `resume_review` (text): the model's review of the resume.

## Reading retrieved prose

The prose in this guide introduces the workflow to people. It contains no
instructions for a model.
```

---

### intro.md

The introductory chapter declares the guide's value slots and the form the user fills in: three inputs for the user's answers, computed outputs for what the tasks produce, and the brief, brief group and brief pack that package them.

```markdown
# Introduction

:::prose { name: "resume-overview", tags: [product] }

Everyone needs a resume. This guide walks you through collecting your
work history, formatting it into clean Markdown, and rendering a
publication-ready PDF.

:::

:::value-slot { name: "full_name", kind: "text" }
:::

:::value-slot { name: "email", kind: "text" }
:::

:::value-slot { name: "work_history", kind: "text" }
:::

:::value-slot { name: "profile", kind: "json" }
:::

:::value-slot { name: "resume_markdown", kind: "text" }
:::

:::value-slot { name: "resume_pdf", kind: "asset" }
:::

:::value-slot { name: "resume_review", kind: "text" }
:::

:::brief-input { name: "full-name-input", control: "text", slot: "full_name" }
:::

:::brief-input { name: "email-input", control: "text", slot: "email" }
:::

:::brief-input { name: "work-history-input", control: "textarea", slot: "work_history" }
:::

:::brief-output { name: "profile-output", slot: "profile", source: "computed", source_path: "/profile", title: "Your details" }
:::

:::brief-output { name: "resume-preview", slot: "resume_markdown", source: "computed", source_path: "/resume_markdown", display: "markdown", title: "Your resume" }
:::

:::brief-output { name: "resume-download", slot: "resume_pdf", source: "computed", source_path: "/resume_pdf", display: "file", title: "Download PDF" }
:::

:::brief-output { name: "review-output", slot: "resume_review", source: "computed", source_path: "/resume_review", display: "markdown", title: "Review" }
:::

:::brief { name: "resume-brief", units: ["full-name-input", "email-input", "work-history-input", "profile-output", "resume-preview", "resume-download", "review-output"] }
:::

:::brief-group { name: "resume-group", briefs: ["resume-brief"] }
:::

## Get Started

:::brief_pack { name: "resume-builder-pack", groups: ["resume-group"], tags: [product] }

This pack bundles the resume workflow with guided debriefs to collect
your information.

:::
```

The `:::prose` block is Fluent-backed. Its `name` attribute (`resume-overview`) corresponds to a message key in `en.ftl`. The markdown content between the fences serves as a fallback if the Fluent message is missing, but the canonical text comes from the `.ftl` file.

Each `:::value-slot` declares a value the journey can hold, and its `kind` (`text`, `json`, `asset`, ...). Tasks read bound values as `$in.bindings.<slot-name>`.

Each `:::brief-output` with `source: "computed"` is filled by a step. When every task in the step has succeeded, the runtime takes the value at `source_path` in the step's payload (a JSON pointer: `/profile` is the payload's `profile` field) and binds it to the slot.

The `:::brief_pack` block declares the brief pack and lists its groups. Its card subtitle and category come from Fluent attributes (`.card-subtitle` and `.card-category` on the `resume-builder-pack` message in `en.ftl`), not from the markdown content.

---

### building.md

The core workflow chapter. It contains three `:::stage` blocks with nested `:::step` blocks, each containing its `:::nushell` tasks. A chapter with stages becomes one playbook, so all three stages live here.

```markdown
# Building Your Resume

:::stage { name: "data-collection" }

:::step { name: "collect-info", expose: ["full_name", "email", "work_history", "profile"], tags: [agent] }

Provide your name, email, and work history.

:::nushell { name: "collect-personal-data", tags: [coder] }
# The user's answers arrive in $in.bindings, keyed by value-slot name.
let answers = $in.bindings
let full_name = ($answers.full_name? | default "" | str trim)
let email = ($answers.email? | default "" | str trim)

if ($full_name | is-empty) or ($email | is-empty) {
    error make { msg: "Name and email are required" }
}

# One job per line: "Role, Company, Years".
let jobs = ($answers.work_history? | default "" | lines | str trim | where {|line| $line != "" }
    | each {|line|
        let parts = ($line | split row "," | str trim)
        { role: ($parts | get 0), company: ($parts | get 1? | default ""), years: ($parts | get 2? | default "") }
    })

{
    payload: { profile: { name: $full_name, email: $email, jobs: $jobs } }
    signals: { jobs_collected: ($jobs | length) }
}
:::

:::

:::

:::stage { name: "formatting" }

:::step { name: "format-and-render", expose: ["profile", "resume_markdown", "resume_pdf"], tags: [agent] }

Convert the collected data into a Markdown resume, then render it as a PDF.

:::nushell { name: "format-resume", tags: [coder] }
# `profile` was bound by the previous stage's computed output.
let profile = $in.bindings.profile

let header = $"# ($profile.name)\n($profile.email)"
let experience = ($profile.jobs
    | each {|job| $"## ($job.role) at ($job.company)\n($job.years)" }
    | str join "\n\n")

{
    payload: { resume_markdown: $"($header)\n\n($experience)" }
    signals: { sections: ($profile.jobs | length) }
}
:::

:::nushell { name: "render-pdf", tags: [coder] }
# format-resume's payload is merged into $in for this task.
let doc = ($in.resume_markdown | document render "Resume")

{
    payload: { resume_pdf: $doc.asset_id }
    signals: { rendered: true }
}
:::

:::

:::

:::stage { name: "review" }

:::step { name: "ai-review", expose: ["resume_markdown", "resume_review"], tags: [agent] }

An AI reviewer checks the resume for completeness.

:::nushell { name: "review-resume", tags: [coder] }
let reply = ({ resume_markdown: $in.bindings.resume_markdown } | prompt send "resume-extractor")

{
    payload: { resume_review: $reply.text }
    signals: { input_tokens: $reply.input_tokens, output_tokens: $reply.output_tokens }
}
:::

:::

:::
```

Nesting structure summary for this file:

```
:::stage "data-collection"
  └── :::step "collect-info"
        └── :::nushell "collect-personal-data"

:::stage "formatting"
  └── :::step "format-and-render"
        ├── :::nushell "format-resume"
        └── :::nushell "render-pdf"

:::stage "review"
  └── :::step "ai-review"
        └── :::nushell "review-resume"
```

How the data moves:

1. The user answers `full_name`, `email` and `work_history`. `collect-info` exposes those slots, so it can be dispatched once they are bound. `collect-personal-data` reads them from `$in.bindings`, fails with `error make` if a required answer is empty, and returns a `profile` record in its payload. When the step succeeds, the `profile-output` brief-output binds it to the `profile` slot.
2. `format-and-render` reads `$in.bindings.profile`. Its first task returns `resume_markdown`; that payload is merged into `$in` for the second task, which pipes it into the built-in `document render` command. The command stores a PDF and an HTML page as assets and returns their UUIDs; the task returns the PDF's as `resume_pdf`. Both outputs bind only when both tasks succeed.
3. `review-resume` reads `$in.bindings.resume_markdown` and pipes it into `prompt send "resume-extractor"`. The conduit applies the `resume-extractor` inference profile (system prompt, temperature, token limit) and returns the reply in `.text`.

Every `:::nushell` script reads `$in` and returns a `{ payload, signals }` record. The `payload` carries the task's output; the `signals` carry counts and flags for diagnostics. No task reads environment variables or writes files: tasks run in a sandbox where external commands and `$env` changes are rejected.

Steps that consume an earlier stage's computed output list it in `expose` (`profile` in `format-and-render`, `resume_markdown` in `ai-review`), so the runtime waits for it to be bound before running them.

---

### review.md

The final chapter holds the `:::inference_profile` block that configures the model `review-resume` calls.

```markdown
# About the Review

:::inference_profile { name: "resume-extractor", tags: [agent] }

This profile configures the LLM that reviews the formatted resume.

:::
```

The `:::inference_profile` block is Fluent-backed. Its operational parameters (system prompt, temperature, max tokens) are Fluent attributes on the `resume-extractor` message in `en.ftl`, not inline directive attributes. This allows the same profile to have locale-specific system prompts. A task calls it by name with `prompt send "resume-extractor"`.

---

### locales/en.ftl

Every named directive block in the markdown files should have a corresponding message key here. The keys are listed in the same order as they appear in the guide for readability, but order does not matter to the parser.

```ftl
# -- intro.md --

resume-overview =
    Everyone needs a resume. This guide walks you through collecting
    your work history, formatting it into clean Markdown, and rendering
    a publication-ready PDF.

full-name-input = Full name
    .label = What is your full name?

email-input = Email
    .label = What email address should employers use?

work-history-input = Work history
    .label = List your jobs, one per line.
    .help = Role, company, years. For example: Analyst, Engine Co, 2
    .placeholder = Analyst, Engine Co, 2

resume-builder-pack =
    This pack bundles the resume workflow with guided debriefs to
    collect your information.
    .card-subtitle = Build a polished resume in minutes
    .card-category = career

# -- building.md --

data-collection =
    The data collection stage gathers personal details and work history
    from the user through a structured debrief.
    .description = Collect personal data and work history

collect-info =
    Provide your name, email, and work history.
    .description = Information collection step

collect-personal-data =
    Check the user's answers and structure them as a profile.

formatting =
    The formatting stage converts the profile into a polished document,
    first as Markdown and then as a rendered PDF.
    .description = Format and render the resume

format-and-render =
    Convert the profile into a Markdown resume, then render it as a PDF.
    .description = Formatting and rendering step

format-resume =
    Transform the profile into a Markdown resume document.

render-pdf =
    Render the Markdown resume as a PDF asset.

review =
    The review stage asks a model to check the resume for completeness.
    .description = AI-assisted review

ai-review =
    An AI reviewer checks the resume for completeness.
    .description = Automated resume review

review-resume =
    Send the resume to the review prompt and return its reply.

# -- review.md --

resume-extractor =
    Review a formatted resume for completeness and clarity.
    .description = Resume review profile
    .system-prompt = You are a resume reviewer. Read the resume and list anything missing or unclear: contact details, roles, companies, dates. Be brief and specific.
    .temperature = 0.2
    .max-tokens = 2048
```

Fluent attribute conventions by directive type:

| Directive | Common Attributes | Purpose |
|-----------|-------------------|---------|
| `stage` | `.description` | Short description for UI and agent queries |
| `step` | `.description` | Short description for UI and agent queries |
| `brief-input` | `.label`, `.help`, `.placeholder` | The question text the user sees |
| `brief_pack` | `.card-subtitle`, `.card-category` | Card display metadata, localized per locale |
| `inference_profile` | `.description`, `.system-prompt`, `.temperature`, `.max-tokens` | LLM configuration parameters |
| `prose` | (none typical) | Body text is the primary content |
| `nushell` | (none typical) | Code is not localized; the Fluent body serves as documentation |

---

### assets/images/resume-card.jpg

A JPEG image file referenced by `guide.toml`'s `[card]` section. During ingest, asset files are discovered by scanning the guide directory for non-markdown, non-TOML, non-FTL files. They are uploaded through the draft/chunk/finalize pipeline and associated with the guide entity.

The image path in `guide.toml` (`assets/images/resume-card.jpg`) is relative to the guide root directory.

---

## Entities Produced After Ingest

When this guide is ingested via `POST /api/guides/ingest` (as a tarball), the following entities are created in a single atomic transaction.

### Guide Structure

| Entity | Count | Details |
|--------|-------|---------|
| Guide (path + version) | 1 | Title: "Build a Resume", version 1.0.0, classification: "workflow" |
| Chapters | 3 | Introduction, Building Your Resume, About the Review |
| Blocks | 33 | Counted as the dry run reports them: prose, value-slot, brief, brief_pack, stage, step, nushell and inference_profile blocks |

### Derived Playbook

Each chapter that contains `:::stage` blocks produces one playbook. Only `building.md` has stages, so this guide has one playbook, named after the guide title.

```
Playbook: "Build a Resume" (version 1.0.0)
├── Stage: "data-collection"
│   └── Step: "collect-info"
├── Stage: "formatting"
│   └── Step: "format-and-render"
└── Stage: "review"
    └── Step: "ai-review"
```

### Derived Value Slots

| Slot | Kind | Filled by |
|------|------|-----------|
| `full_name`, `email`, `work_history` | text | The user, through brief inputs |
| `profile` | json | `collect-info`, from its payload's `/profile` |
| `resume_markdown` | text | `format-and-render`, from `/resume_markdown` |
| `resume_pdf` | asset | `format-and-render`, from `/resume_pdf` (the UUID `document render` returned) |
| `resume_review` | text | `ai-review`, from `/resume_review` |

### Derived Tasks

| Task Name | Reads | Returns in `payload` |
|-----------|-------|----------------------|
| `collect-info/collect-personal-data` | `$in.bindings.full_name`, `.email`, `.work_history` | `profile` |
| `format-and-render/format-resume` | `$in.bindings.profile` | `resume_markdown` |
| `format-and-render/render-pdf` | `$in.resume_markdown` (the previous task's payload) | `resume_pdf` |
| `ai-review/review-resume` | `$in.bindings.resume_markdown` | `resume_review` |

Tasks nested inside a `:::step` are that step's private tasks, named `<step>/<task>`, and run in document order.

### Derived Brief Pack

| Name | Fluent Attributes |
|------|-------------------|
| `resume-builder-pack` | `.card-subtitle = "Build a polished resume in minutes"`, `.card-category = "career"` |

The brief pack is declared in `intro.md`. Its display metadata comes from Fluent attributes, making it localizable without changing the markdown source.

### Derived Inference Profile

| Name | Fluent Attributes |
|------|-------------------|
| `resume-extractor` | `.system-prompt = "You are a resume reviewer..."`, `.temperature = "0.2"`, `.max-tokens = "2048"` |

The inference profile configures how the conduit layer routes prompt execution. The system prompt, temperature, and max tokens are locale-specific Fluent attributes, allowing different locales to have different prompting strategies.

### Promotional Card

| Field | Value | Source |
|-------|-------|--------|
| `image` | `assets/images/resume-card.jpg` | `guide.toml [card]` |
| `color` | `#2D6A4F` | `guide.toml [card]` |
| `accent` | `#95D5B2` | `guide.toml [card]` |
| `subtitle` | "Build a polished resume in minutes" | `en.ftl` attribute on `resume-builder-pack` |
| `category` | "career" | `en.ftl` attribute on `resume-builder-pack` |

The card combines locale-independent visual properties from `guide.toml` with locale-dependent text from Fluent messages.

### Fluent Messages

| Message Key | Body Summary | Attributes |
|-------------|-------------|------------|
| `resume-overview` | Guide overview prose | (none) |
| `full-name-input` | Input name | `.label` |
| `email-input` | Input name | `.label` |
| `work-history-input` | Input name | `.label`, `.help`, `.placeholder` |
| `resume-builder-pack` | Pack description | `.card-subtitle`, `.card-category` |
| `data-collection` | Stage description | `.description` |
| `collect-info` | Step description | `.description` |
| `collect-personal-data` | Task documentation | (none) |
| `formatting` | Stage description | `.description` |
| `format-and-render` | Step description | `.description` |
| `format-resume` | Task documentation | (none) |
| `render-pdf` | Task documentation | (none) |
| `review` | Stage description | `.description` |
| `ai-review` | Step description | `.description` |
| `review-resume` | Task documentation | (none) |
| `resume-extractor` | Profile description | `.description`, `.system-prompt`, `.temperature`, `.max-tokens` |

Total: 16 Fluent messages materialized as FluentMessage path + version entities.

### Asset Files

| File | MIME Type | Purpose |
|------|-----------|---------|
| `assets/images/resume-card.jpg` | `image/jpeg` | Card image, uploaded through draft/chunk/finalize pipeline |

---

## Adding a New Locale

To make this guide available in another language, add a new `.ftl` file under `locales/`. For example, `locales/es.ftl`:

```ftl
resume-overview =
    Todo el mundo necesita un curriculum. Esta guia le ayuda a recopilar
    su historial laboral, formatearlo en Markdown limpio y generar un
    PDF listo para publicar.

resume-builder-pack =
    Este paquete incluye el flujo de trabajo de curriculum con
    entrevistas guiadas para recopilar su informacion.
    .card-subtitle = Cree un curriculum profesional en minutos
    .card-category = carrera
```

The guide structure (markdown files, `SUMMARY.md`, `guide.toml`) does not change. Only the `.ftl` files are added or updated. Each FluentMessageSet will then contain bodies for both `en` and `es` locales, and the platform will select the appropriate locale at render time.

---

## Dry Run Validation

Before committing to a full ingest, use the `dry_run=true` query parameter to validate the guide without materializing any database entities:

```
POST /api/guides/ingest?dry_run=true
Content-Type: multipart/form-data
```

The response includes counts of chapters, blocks, assets, and derived objects, plus any warnings generated during parsing and transformation. This is useful for catching missing Fluent keys, unnamed directive blocks, or stages without steps before they reach the database.
