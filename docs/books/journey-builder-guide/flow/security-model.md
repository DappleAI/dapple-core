# Security Model

> **Audience:** Backend Developers · Platform Engineers

The StepEngine limits what a Nushell script from a guide can do. A script works on values; anything outside the script goes through a Dapple command.

## Security Modes

| Mode | Description |
|------|-------------|
| **Allowlist** (default) | Only the listed commands, and commands the script defines itself |
| **Permissive** | Internal Nushell commands, except those always blocked. Not for scripts from guides |

Guide ingest and task runs both use the default policy, so a script that ingests also passes the check when it runs.

## The Standard Allowlist

`STANDARD_COMMANDS` in `crates/dapple-prompt-flow/src/engine/security.rs` is the list. It holds:

- The language: `let`, `def`, `if`, `match`, `for`, `try`, `error make` and so on
- Commands on lists, records, tables, text, numbers, dates and bytes
- Conversions and data formats (`into int`, `from json`, `to csv`)
- `path` commands that only work on the name, such as `path basename`
- Every Dapple command

These are left out:

| Left out | Examples |
|----------|----------|
| Files | `open`, `save`, `ls`, `glob`, `rm`, `path exists`, `into sqlite` |
| Network | `http get`, `port` |
| System information | `sys host`, `ps`, `whoami` |
| State and work outside the script | `job spawn`, `stor open`, `load-env`, `with-env` |
| Command names computed at run time | `run-internal`, which `%$name` uses |

## Always Blocked

These are blocked in both modes:

| Operation | Error |
|-----------|-------|
| External commands (`^curl`, `^ls`) | `ExternalCommandNotAllowed` |
| Built-ins that start a process (`run-external`, `exec`, `start`) | `DisallowedCommand` |
| Built-ins that load code from a file (`source`, `use`, `overlay use`) | `DisallowedCommand` |

No plugins are registered, so nothing raises `PluginNotAllowed` today.

## How It Is Enforced

1. **Before a run**, `SecurityPolicy::validate_ast` walks the parsed script, including closures, subexpressions and the bodies of commands it defines. It also rejects redirecting to a file (`o> file`) unless `save` is allowed, with `FileRedirectionNotAllowed`, and setting an environment variable (`$env.NAME = ...`) unless `load-env` is allowed, with `EnvMutationNotAllowed`. Dapple commands read their settings from the environment.
2. **During a run**, forbidden commands are not there. `SecurityPolicy::restrict_engine` replaces each one with a stub that fails and hides its name.

Redirection and assignment are syntax and not commands, so only the first step covers them.

## Configuration

The policy is set per `StepEngine`:

```rust
// The standard allowlist
let engine = StepEngine::new();

// A shorter list, for code that runs its own scripts
let commands = ["from csv", "headers"].map(String::from).into();
let engine = StepEngine::with_policy(SecurityPolicy::new_with_allowlist(commands, 0));
```

The second argument is the largest metadata, in bytes, a run accepts.

## Changing the List

- **A new Dapple command** must be added. A test fails until it is.
- **A Nushell command** belongs on the list only if it cannot reach anything outside the script. Check its flags and the types it accepts too.
- **When a guide needs something else**, write a Dapple command that does that one thing.
- **When upgrading Nushell**, check new commands against `BLOCKED_COMMANDS`, and check that listed commands have not gained file or network access.
