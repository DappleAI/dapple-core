# Getting Started with the Rust SDK

> **Audience:** SDK Consumers · Agents

This chapter takes you from an empty project to a finished journey with `dapple-sdk`, the typed Rust client for the Dapple Core API. You'll ingest a guide, start a journey, answer its one question, and read the result.

The code is the SDK's `hello_dapple` example, which CI compiles on every change. It runs the same guide as the repository's `examples/run-hello-dapple.sh`.

## Before you start

You need a running Dapple Core and an API token. [Running Dapple Core](./getting-started/self-hosting.md) covers both; with the Docker quick start it's:

```bash
docker compose up -d --wait --build
export DAPPLE_TOKEN=$(docker compose exec api dapple-admin create-token --email me@example.com)
```

To run the example straight from a clone of the repository:

```bash
cargo run -p dapple-sdk --example hello_dapple --features tarball -- Ada
```

It ends with `== greeting: Hello, Ada! Welcome to Dapple.`

## Add the SDK to your project

`dapple-sdk` isn't on crates.io yet. Depend on it from the repository, pinned to a release tag:

```toml
[dependencies]
dapple-sdk = { git = "https://github.com/DappleAI/dapple-core", tag = "v0.1.0", features = ["tarball"] }
tokio = { version = "1", features = ["macros", "rt-multi-thread"] }
serde_json = "1"
uuid = "1"
```

The `tarball` feature adds the helpers that pack a guide directory for upload. See [SDK Overview](./sdk-overview.md#optional-features) for the other features.

## 1. Connect and ingest a guide

`DappleClient::with_api_token` takes the API's base URL and a `dpl_` token. `upsert_from_dir` packs a guide directory and ingests it: the first time it creates the guide, and after that it adds a new version, or does nothing new if the content hasn't changed. A journey then needs the exact guide version and playbook to run, which the guide record lists.

```rust,ignore
{{#include ../../../crates/dapple-sdk/examples/hello_dapple.rs:ingest}}
```

## 2. Start a journey and find what it's waiting for

A journey is one run of one playbook, pinned to the guide version you give it. `steps()` reports each step of the playbook: whether it's done, the value slots it exposes, and the tasks it runs. Slots whose `producer` is `"operator"` are questions for the user; `"computed"` slots are filled by the step's tasks.

```rust,ignore
{{#include ../../../crates/dapple-sdk/examples/hello_dapple.rs:journey}}
```

## 3. Dispatch the step and answer the question

A dispatch is a request to run one or more steps. It waits until every input those steps need is bound, then runs. Binding the `name` slot is what starts it.

```rust,ignore
{{#include ../../../crates/dapple-sdk/examples/hello_dapple.rs:dispatch}}
```

## 4. Read the result

Each task run is a task attempt. When the attempt ends `ok`, its `context_data` holds the task's payload, and the step's computed outputs are bound to the journey. If it ends `failed` or `unsafe`, `error_detail` says why.

```rust,ignore
{{#include ../../../crates/dapple-sdk/examples/hello_dapple.rs:result}}
```

## The whole program

<details>
<summary>hello_dapple.rs</summary>

```rust,ignore
{{#include ../../../crates/dapple-sdk/examples/hello_dapple.rs:all}}
```

</details>

## Next steps

- [SDK Overview](./sdk-overview.md) lists every resource client and the authentication options.
- [Journey-Centric Workflows](./runtime-operations.md) explains the runtime loop in more depth: polling `steps`, multi-step stages, and computed outputs.
- The [API reference](./api-reference.md) documents every endpoint the SDK calls.
