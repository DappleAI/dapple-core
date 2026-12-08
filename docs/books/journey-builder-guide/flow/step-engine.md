# StepEngine Internals

> **Audience:** Backend Developers · Platform Engineers

The StepEngine (`crates/dapple-prompt-flow/src/engine/mod.rs`) is the execution environment for one Nushell task script. It parses the script, checks it against the security policy, evaluates it with the task's input as `$in`, and checks that the result follows the `{ payload, signals }` contract.

## Architecture

```mermaid
flowchart LR
    A[Script] --> H{Hash in error cache?}
    H -- yes --> X[Cached Parse error]
    H -- no --> B[Parse]
    B --> C[Security Check]
    C --> D[Evaluate with $in]
    D --> E[Validate Contract]
    E --> F[NuOutput]
    B -. parse error .-> G[Error Cache]
```

| Component | Purpose |
|-----------|---------|
| Engine state | `nu_cmd_lang` core language + `nu_command` standard commands + Dapple's commands (`commands::register_dapple_commands`) |
| Parser | `nu_parser::parse` into a `StateWorkingSet` |
| Security policy (`engine/security.rs`) | Walks the AST and rejects external commands |
| Error cache | Parse errors keyed by the script's SHA-256 |
| Contract validator | `validate_and_extract_contract` turns the result into `NuOutput { payload, signals }` |

## Execution Flow

`StepEngine::execute_script(script, input, metadata)`:

1. **Error cache check** — If this exact script previously failed to parse, return that error.
2. **Parse** — Parse the script. On parse errors, cache the joined messages and return `NuError::Parse`.
3. **Security validation** — `SecurityPolicy::validate_ast` walks the block and every closure, subexpression and block it references.
4. **Merge** — Merge the working-set delta into the engine state so closure blocks are available at run time.
5. **Evaluate** — `execute_block` creates a fresh `Stack`, sets `PWD`, puts `metadata` in the environment as `DAPPLE_METADATA` (rejecting it if it is larger than the policy's `max_metadata_size`, 512 KB by default), and evaluates the block with `input` as the pipeline input (`$in`).
6. **Contract validation** — Convert the result to JSON and extract `payload` and `signals`.

`StepEngine::validate_script` runs steps 2 and 3 only. Guide ingest calls it for every task script (`validate_ingest_plan` in `dapple-prompt-api`), so parse errors and external commands are normally rejected at ingest, before any dispatch runs. The `guide-validate` binary runs the same check locally.

## Parse Error Cache

```rust
pub struct StepEngine {
    engine_state: EngineState,
    error_cache: HashMap<[u8; 32], String>,
    security_policy: SecurityPolicy,
}
```

- Only parse errors are cached; security rejections and runtime errors are not.
- The key is the SHA-256 of the script text.
- The cache lives on the `StepEngine` instance and is not persisted.

In the live path, `execute_dispatch` registers a new `NuFunction::default()` for each task, and each one owns a new `StepEngine`. The cache therefore only helps when one engine runs the same script more than once (for example in tests).

## Security Policy

`SecurityPolicy` (`engine/security.rs`) has two modes, `Allowlist` (the default, with `STANDARD_COMMANDS`) and `Permissive`. See [Security Model](./security-model.md). In short:

- **Only allowed commands run.** The check before a run rejects other commands, and the engine replaces them with stubs that fail, so they cannot be reached by a name computed at run time either.
- **External commands are rejected** in both modes, wherever they appear: top level, inside closures (`each {|r| ... }`), subexpressions, blocks, row conditions and the `Collect` wrapper Nushell puts around any script that reads `$in`. The error names the command and line: ``External commands are not permitted: `and` on line 12``. A line that starts with `and` or `or` is the usual cause: Nushell parses it as a call to an external command.
- **Plugins are not available**: the engine registers no plugin commands, so plugin management commands do not exist for a script.
- **Scripts cannot set `$env`** under the default policy. In any mode, environment changes do not leak: each evaluation gets a fresh `Stack`, so anything a script sets in `$env` is discarded when it returns.

The policy also defines a `PluginNotAllowed` error, but nothing raises it today.

## Contract Validation

```rust
fn validate_and_extract_contract(&self, value: JsonValue) -> Result<NuOutput, NuError> {
    let obj = value
        .as_object()
        .ok_or_else(|| NuError::ContractViolation("Script must return a record".to_string()))?;

    let payload = obj.get("payload").cloned().ok_or_else(|| {
        NuError::ContractViolation(
            "Script must return a record with 'payload' field".to_string(),
        )
    })?;

    let signals = obj
        .get("signals")
        .cloned()
        .unwrap_or(JsonValue::Object(Map::new()));
    // 'signals' must be a record ...
}
```

## Error Types

```rust
pub enum NuError {
    Security(SecurityError),
    Parse(String),
    Runtime { message: String, class: NuErrorClass },
    ContractViolation(String),
}
```

`NuError::error_class()` returns `Deterministic` for `Security`, `Parse` and `ContractViolation`. A `Runtime` error carries the class `classify_shell_error` gave it: language and shape errors are deterministic, and everything else (including every error a Dapple command raises) is transient. Unknown variants default to transient on purpose: misclassifying a conduit failure as deterministic would strand a healthy step, while misclassifying a script bug as transient only spends the bounded retry budget.

`NuFunction` turns the class into the engine error code `NU_DETERMINISTIC_ERROR` or `NU_TRANSIENT_ERROR`; `execute_dispatch` stores it as `context_metadata.error_class` on the failed attempt event.

## Best Practices

### Script Design

1. **Always return the contract** — `{ payload, signals }` as the last expression; no `def main`.
2. **Read inputs from `$in.bindings`** — bind `$in` to a variable if you need it more than once.
3. **Use signals for metadata** — Don't embed control data in the payload.
4. **Fail loudly** — Let errors propagate or use `error make`; a caught error that returns a payload counts as success.
5. **Keep scripts focused** — One task per script.

### Performance

1. **Keep payloads small** — Every later task in the journey receives prior payloads in `$in`, and the whole seed is converted to Nushell values for each task.
2. **Avoid re-reading large bindings** — Bind once, then work on the variable.

### Debugging

1. **Run `guide-validate`** — catches parse errors and external commands before ingest.
2. **Inspect the attempt** — `GET /api/dispatches/{id}/task_attempt` shows `context_data`, `context_metadata.signals`, `error_class` and `error_detail`.
3. **Put diagnostics in `signals`** — they are stored with the attempt; see [Debugging](../development/debugging.md).
