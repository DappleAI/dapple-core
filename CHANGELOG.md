# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).
Until 1.0, minor versions (0.x.0) may contain breaking changes; patch versions will not.

## [Unreleased]

### Added

- A Docker quick start: `docker compose up -d --wait --build` builds and starts Postgres and
  the api, flow and conduit services with no API key, and
  `docker compose run --rm example` runs the hello-dapple example inside the stack.
  A weekly CI job runs it exactly as the README describes ([#17]).
- `dapple-admin migrate` applies the database migrations without `sqlx-cli`.
- `EMBEDDING_BACKEND=stub` makes conduit serve stub embeddings with no model files.

### Changed

- Upgraded Nushell from 0.114 to 0.117. Some task scripts need edits:
  - `filter` is gone; use `where`. `get`, `select` and `reject` no longer take
    `-i`/`--ignore-errors`; use `-o`/`--optional`.
  - `not $a == $b` now means `not ($a == $b)`, and `-$x` negates `$x`.
  - Repeated keys in a record literal, and an unclosed `{` in a `parse` or `format pattern`
    pattern, are errors.
  - `from yaml` follows YAML 1.2, so `yes`, `no`, `on` and `off` stay strings.

  The Nushell release notes for
  [0.115](https://www.nushell.sh/blog/2026-08-15-nushell_v0_115_0.html) onward have the rest.

- Task scripts can call only Nushell commands that work on data, every Dapple command, and
  commands they define themselves. Files (including `o> file`), the network, system
  information, background jobs and setting `$env` are no longer available. A guide whose
  script uses them is rejected when it is ingested, and one that is already ingested fails
  when that task runs. The flow guide's
  [security policy](docs/books/journey-planner-guide/dapple-prompt-flow.md#security-policy)
  has the details.

### Removed

- The `prompt retry` and `prompt reset` task commands. `prompt retry` always failed and
  `prompt reset` did nothing. A guide whose script calls either is now rejected when it is
  ingested. To try a prompt again, call `prompt send` again; to retry a step, create a new
  dispatch ([#89]).

### Security

- The task script policy is checked for every command and expression in a script, and
  commands it doesn't allow are also removed from the script engine.

### Fixed

- The database image (`assets/docker/prompt-db`) is back on PostgreSQL 18. A
  Dependabot update had moved it to 19 while it still installed the extensions
  built for 18, which a 19 server can't load.
- `.env` files are ignored by git and kept out of Docker build contexts.
- Guide ingest no longer reports `embeddings_generated: true` when conduit's embedding
  service answers 503. No embeddings are written in that case, so the response now says
  `embeddings_generated: false` with an `embeddings_error` naming the 503.
- Conduit no longer answers from the stub model when `HF_TOKEN` is the only model setting.
  A standard build treated the token as a local Mistral model it couldn't run, so steps
  succeeded with an echo of the prompt. Those prompts now fail with an error naming the
  settings to use, unless `LLM_BACKEND=stub` is set. Blank model settings, such as
  `HF_TOKEN=`, count as unset.
- Conduit no longer answers from the stub model when an inference profile names a model it
  has no backend for, such as Claude without `ANTHROPIC_API_KEY`. The prompt now fails with
  an error naming the model and the settings to use. `LLM_BACKEND=stub` still answers any
  model, but only when no real model is configured.
- When no model can run a prompt, the reason reaches the task's error. It used to appear only
  in conduit's log, behind a generic "LLM service error".

## [0.1.0] - 2026-11-30

First public release of Dapple Core under the Apache-2.0 license.

### Added

- **Services**
  - `dapple-prompt-api`: the internal REST API (Axum, OpenAPI 3.1 via `aide`) for guides,
    playbooks, journeys, dispatches and value-slot bindings.
  - `dapple-prompt-external-api`: a separate customer-facing API surface with its own
    signing key and token table. Every query is scoped to the caller's company.
  - `dapple-prompt-flow`: the workflow engine. It runs each step's tasks in order as
    sandboxed Nushell scripts, stops on the first failure, and supports an `unsafe` veto.
  - `dapple-prompt-conduit`: prompt assembly and LLM routing (Anthropic Claude, local
    Mistral), embeddings, RAG retrieval, summarization and TTS.
  - `conduit-llm` and `conduit-onnx` inference sub-services, plus the opt-in
    `conduit-media-gateway` and `conduit-oximedia` media services.
  - `dapple-prompt-mock-api`: an in-memory, fixture-driven mock API for client development.
- **Libraries**
  - `dapple-data`: PostgreSQL schema migrations, sql-composer query sources and
    SQLx models for an append-only, content-addressed, versioned data model.
  - `dapple-parser`: the guide parser (markdown directives, `guide.toml`, `SUMMARY.md`,
    `CONDUITS.md`, Fluent `.ftl` messages) and its pure ingest-plan transform.
  - `dapple-render`: Typst-based PDF and themed HTML rendering, with charts, diagrams,
    admonitions, tag-filtered output and a provenance manifest.
  - `dapple-fluent`, `dapple-hash`, `dapple-types`, `dapple-sdk` (a typed Rust client),
    and `fluent-syntax-unicode` (a vendored `fluent-syntax` fork that allows Unicode identifiers).
- **Tooling**
  - The `dapple-admin create-token` command, which creates the first user and an API
    token on a fresh database ([#48]).
  - The `hello-dapple` worked example, with an end-to-end script in
    `examples/run-hello-dapple.sh` ([#40], [#52]).
  - Nushell deployment tooling and Kubernetes manifests for a local MicroK8s cluster.
- **Project**
  - Contributor docs: `CONTRIBUTING.md` (DCO sign-off), `CODE_OF_CONDUCT.md`,
    `SECURITY.md`, `SUPPORT.md`, `MAINTAINERS.md` and `CODEOWNERS` ([#33], [#38], [#39]).
  - Issue forms, question routing and a pull request template ([#36]).
  - A gitleaks secrets scan in CI.
  - Weekly Dependabot updates for Rust crates, GitHub Actions and Docker images. Crates
    that only work at matching versions (the `nu-*` crates, and `dataflow-rs` with
    `datalogic-rs`) are updated together ([#54], [#61]).
  - A failing DCO check now shows the exact commands to fix the sign-off ([#54]).

### Changed

- `GET /api/journeys/{id}/steps` now lists each step's tasks, including the
  `step_task_id` that a dispatch needs ([#47]).
- Every API route accepts the path with or without a trailing slash ([#49]).
- `POST /api/guides/ingest` returns `409 GUIDE_ALREADY_EXISTS` with the existing
  guide's `path_id` instead of a server error, so clients know to `PATCH` that path
  instead ([#50]).
- **The minimum supported Rust version is now 1.98** (pinned in `rust-toolchain.toml`),
  up from 1.95, because `dataflow-rs` 4 and `datalogic-rs` 5 require it ([#64]).
- Upgraded Nushell from 0.109 to 0.114 ([#63]), and `dataflow-rs` to 4.0.3 with
  `datalogic-rs` 5.9 ([#64]).
- Routine dependency and Docker base-image updates ([#55], [#56], [#58], [#60]).
  `zune-core`, `ort` and `notify` stay on their current versions because newer
  releases don't yet compile with the crates that use them. `ort` is tracked in [#62].

### Fixed

- The README quick start now works on a clean machine without Kubernetes or Nushell ([#26]).
- Guide ingest ignores macOS `._*` and `__MACOSX/` files in tarballs, which previously
  broke ingest of guides packed on a Mac ([#46]).
- Fixed rustfmt drift, dead-code warnings and a stale SQLx offline cache, so
  `cargo fmt --check`, `cargo clippy` and offline builds pass on `main` ([#51]).
- GitHub now recognises the code of conduct as Contributor Covenant 2.1 ([#54]).

### Known limitations

- Stage and step directives (`retry`, `skip`, branching) are not yet evaluated on the
  live dispatch path ([#28]).
- Journeys have no terminal state ([#31]).
- On the external API, a customer guide's assets are stored in the dapple namespace
  rather than the customer's ([#32]).
- Crates are not published to crates.io, and there is no prebuilt binary or
  one-command Docker quick start yet ([#17]).

[Unreleased]: https://github.com/DappleAI/dapple-core/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/DappleAI/dapple-core/releases/tag/v0.1.0
[#17]: https://github.com/DappleAI/dapple-core/issues/17
[#26]: https://github.com/DappleAI/dapple-core/pull/26
[#28]: https://github.com/DappleAI/dapple-core/issues/28
[#31]: https://github.com/DappleAI/dapple-core/issues/31
[#32]: https://github.com/DappleAI/dapple-core/issues/32
[#33]: https://github.com/DappleAI/dapple-core/pull/33
[#36]: https://github.com/DappleAI/dapple-core/pull/36
[#38]: https://github.com/DappleAI/dapple-core/pull/38
[#39]: https://github.com/DappleAI/dapple-core/pull/39
[#40]: https://github.com/DappleAI/dapple-core/pull/40
[#46]: https://github.com/DappleAI/dapple-core/pull/46
[#47]: https://github.com/DappleAI/dapple-core/pull/47
[#48]: https://github.com/DappleAI/dapple-core/pull/48
[#49]: https://github.com/DappleAI/dapple-core/pull/49
[#50]: https://github.com/DappleAI/dapple-core/pull/50
[#51]: https://github.com/DappleAI/dapple-core/pull/51
[#52]: https://github.com/DappleAI/dapple-core/pull/52
[#54]: https://github.com/DappleAI/dapple-core/pull/54
[#55]: https://github.com/DappleAI/dapple-core/pull/55
[#56]: https://github.com/DappleAI/dapple-core/pull/56
[#58]: https://github.com/DappleAI/dapple-core/pull/58
[#60]: https://github.com/DappleAI/dapple-core/pull/60
[#61]: https://github.com/DappleAI/dapple-core/pull/61
[#62]: https://github.com/DappleAI/dapple-core/issues/62
[#63]: https://github.com/DappleAI/dapple-core/pull/63
[#64]: https://github.com/DappleAI/dapple-core/pull/64
[#89]: https://github.com/DappleAI/dapple-core/issues/89
