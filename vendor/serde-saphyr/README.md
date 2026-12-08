# serde-saphyr (vendored)

A copy of [serde-saphyr](https://github.com/bourumir-wyngs/serde-saphyr) 0.0.16, used through
`[patch.crates-io]` in the workspace `Cargo.toml`.

`mistralrs-core` 0.8 depends on this exact release line, which caps `regex` below 1.13.
Nushell 0.115 and later need `regex` 1.13.1, and Cargo can't build both in one workspace.

Changes from the published crate:

- `Cargo.toml`: the `regex` requirement is `"1"`, without the upper bound.
- `Cargo.toml`: `publish = false`, and no dev-dependencies, examples or benchmarks.
- Only `src/` and the license files are included. `src/` is unmodified.

Delete this directory, the `[patch.crates-io]` entry and the `COPY vendor vendor` line in the
root `Dockerfile` once `mistralrs-core` uses serde-saphyr 0.0.24 or later, which no longer
depends on `regex`.
