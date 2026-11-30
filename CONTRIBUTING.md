# Contributing to Dapple Core

Thanks for your interest in improving Dapple Core. (The crates still carry their historical `dapple-prompt-*` names.) Bug reports, fixes, documentation and new features are all welcome. This guide explains how to report issues, how to send a pull request, how contributions are licensed, and how to become a maintainer.

Everyone taking part is expected to follow the [Code of Conduct](CODE_OF_CONDUCT.md).

**What to expect from us:** a maintainer replies to every new issue, pull request and discussion within **one week**, usually sooner. If you've heard nothing after a week, a polite ping on the thread is welcome.

## Reporting issues

- **Security vulnerabilities:** don't open a public issue. Follow [SECURITY.md](SECURITY.md).
- **Questions:** ask in [Discussions › Q&A](https://github.com/DappleAI/dapple-core/discussions/categories/q-a), not in an issue.
- **Bugs:** open an issue with the bug report form. Include what you did, what you expected, what happened instead, and the relevant logs or error output. Include the commit you're on (`git rev-parse --short HEAD`), your OS, and which service (api, conduit, flow, …) is involved. A minimal guide or request that reproduces the problem helps most.
- **Feature ideas:** talk them through in [Discussions › Ideas](https://github.com/DappleAI/dapple-core/discussions/categories/ideas), or open an issue with the feature request form once the idea is concrete.

### Before you start work

- **Small fixes** (typos, docs, a clear bug with an obvious fix) can go straight to a pull request.
- **Anything larger:** comment on the issue first, or open one, and say you'd like to take it. A maintainer will confirm the approach, and assign it to you so nobody duplicates the work. This saves you from writing a change we can't merge.
- Issues labelled [`good first issue`](https://github.com/DappleAI/dapple-core/issues?q=is%3Aopen+label%3A%22good+first+issue%22) are scoped for a first contribution, and a maintainer will help you through them.

Search existing issues first; adding detail to an existing one is better than a duplicate.

## Development setup

You don't need Kubernetes or Nushell to contribute. A Rust toolchain and Postgres in Docker are enough to build, lint and test almost everything.

### The no-cluster path

1. Follow the [quick start from source](README.md#from-source). It installs sqlx-cli, starts Postgres 18 with pgvector in Docker, runs the migrations and starts the API.
2. Keep both database variables set in your shell:

   ```bash
   export DATABASE_URL=postgres://dapple:dapple@localhost:5432/dapple   # sqlx-cli and #[sqlx::test]
   export DAPPLE_PROMPT_DATABASE_URL=$DATABASE_URL                      # the services
   ```

3. Create a user and an API token. Every endpoint except health and docs needs one, and a fresh database has no users. This prints only the token:

   ```bash
   export DAPPLE_TOKEN=$(cargo run -q -p dapple-prompt-api --bin dapple-admin -- \
     create-token --email you@example.com --user-name "Your Name" --token-name quickstart)
   curl -s -H "Authorization: Bearer $DAPPLE_TOKEN" "http://localhost:8001/api/guides/?query=all"
   ```

   It talks to the database directly (there's no HTTP route for it), reuses the user if the email already exists, and accepts `--expires-in-secs <N>`.

4. Build and lint against the committed query cache, so builds don't need the database:

   ```bash
   export SQLX_OFFLINE=true
   ```

5. If you'll change SQL, install the composer the repo uses. Pin this version: newer releases generate a different layout (upgrade tracked in [#37](https://github.com/DappleAI/dapple-core/issues/37)).

   ```bash
   cargo install cargo-sqlc --version 0.0.3 --locked
   ```

### The full stack (maintainers)

The maintainers run every service in a local microk8s cluster driven by Nushell. [ONBOARDING.md](ONBOARDING.md) covers it. On macOS, microk8s runs in an OrbStack VM: see `docs/books/journey-builder-guide/development/orbstack-setup.md`. You only need this to work on the deployment tooling in `assets/`.

### Where to read more

- [README.md](README.md) gives an overview of the workspace, and [docs/books/](docs/books/README.md) has the long-form documentation.
- Every crate has an `AGENTS.md` describing its conventions. [CLAUDE.md](CLAUDE.md) collects the cross-cutting rules. They're written for coding agents, and they're also the most precise statement of the project's conventions for humans.

### Before you open a pull request

CI runs these, none of which needs a database:

```bash
cargo fmt --all
SQLX_OFFLINE=true cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test -p dapple-data --locked
cargo test -p dapple-render --locked
```

CI also runs the `dapple-prompt-api` tests against a fresh Postgres. They need the project's database image (it adds pgvector and PostGIS), with the migrations applied. Some tests create their own throwaway database, but others write to the one you point them at, so use a scratch database, not one holding data you care about. To run them the way CI does:

```bash
docker build -t dapple-test-db assets/docker/prompt-db
docker run -d --rm --name dapple-test-db -p 127.0.0.1:55432:5432 -e POSTGRES_USER=dapple -e POSTGRES_PASSWORD=dapple -e POSTGRES_DB=dapple dapple-test-db
export DATABASE_URL=postgres://dapple:dapple@127.0.0.1:55432/dapple
export DAPPLE_PROMPT_DATABASE_URL=$DATABASE_URL SQLX_OFFLINE=true DAPPLE_PROMPT_API_SIGNING_KEY=local-test-key DAPPLE_REDIS_HOST=redis://127.0.0.1:1
cargo run -p dapple-prompt-api --bin dapple-admin -- migrate
cargo test -p dapple-prompt-api
docker stop dapple-test-db
```

While you work, run just the test file covering your change, for example `cargo test -p dapple-prompt-api --test guide_ingest_test`.

If you have [Nushell](https://www.nushell.sh) installed, the repo's pre-commit hook runs the format, SQL-drift and clippy checks before each commit:

```bash
git config core.hooksPath assets/git-hooks
```

Things reviewers will check:

- **SQL:** edit the `.sqlc` sources in `crates/dapple-data/assets/sqlc/`, never the generated `assets/.sql/`. Then regenerate both the SQL and the offline query cache, and commit the `.sql` and `.sqlx/` changes together:

  ```bash
  (cd crates/dapple-data && cargo sqlc compose --skip-prepare --source assets/sqlc/ --target assets/.sql/)
  cargo sqlx prepare --workspace -- --all-targets
  ```

  The maintainers' `dapple sqlc compose` Nushell command runs the same two steps.
- **Migrations** are append-only. Never edit a migration that has already merged; add a new one.
- **Tests:** new behaviour comes with a test. Tests for repair or backfill endpoints must corrupt the database state first and verify the repair with a query (see "Testing Repair Operations" in `crates/dapple-prompt-api/AGENTS.md`).
- **No secrets:** CI scans the full history with gitleaks. Use obviously fake placeholder values in docs and tests.

## Pull requests

1. Fork the repository and create a branch from `main`.
2. Keep each PR focused on one change. Separate refactors from behaviour changes when you can.
3. Write commit messages that say what changed and why.
4. **Sign off every commit** (see below).
5. Open the PR against `main`. Describe the change, why it's needed, and how you tested it, and link the issue it addresses.
6. CI must pass: Rust tests and clippy, the secrets scan, the dependency license check and the DCO check. A maintainer will review; please respond to feedback by pushing new commits rather than force-pushing over review history, until the reviewer asks you to squash.

Maintainers merge PRs once they're approved and green. Every PR needs one maintainer approval. Workflows on PRs from first-time contributors need a maintainer's approval before they run, so don't worry if CI doesn't start immediately.

## Pull requests we're likely to decline

To save you time, these usually don't get merged:

- Large changes, new features or new dependencies that weren't discussed in an issue first.
- Changes that edit an already-merged migration, or the generated `assets/.sql/` files directly.
- Pure reformatting, renames or style changes across files you aren't otherwise changing.
- Behaviour changes without tests.
- Changes that weaken tenant isolation between companies, or the Nushell task sandbox.
- Code that wasn't reviewed by its author, including AI-generated code the submitter can't explain.

If yours is declined, we'll say why, and often suggest a version we would take.

## Licensing of contributions

Dapple Prompt is licensed under the [Apache License 2.0](LICENSE). By contributing, you agree that your contribution is licensed under the Apache License 2.0, as described in section 5 of the license ("inbound = outbound"). You keep the copyright to your work; there is no copyright assignment and no Contributor License Agreement.

### Developer Certificate of Origin (DCO)

We use the [Developer Certificate of Origin](https://developercertificate.org/) to record that you have the right to submit your contribution. Every commit must carry a `Signed-off-by` line with your real name and an email address you can be reached at:

```
Signed-off-by: Jane Developer <jane@example.com>
```

`git commit -s` adds it for you. If the DCO check fails on your pull request, fix it like this.

For the most recent commit only:

```bash
git commit --amend --signoff --no-edit
git push --force-with-lease
```

For every commit on your branch:

```bash
git fetch origin
git rebase --signoff origin/main
git push --force-with-lease
```

Use the same name and email as the commit author. A force-push is fine here: it only rewrites your own branch.

The sign-off means you certify the following:

```
Developer Certificate of Origin
Version 1.1

Copyright (C) 2004, 2006 The Linux Foundation and its contributors.

Everyone is permitted to copy and distribute verbatim copies of this
license document, but changing it is not allowed.


Developer's Certificate of Origin 1.1

By making a contribution to this project, I certify that:

(a) The contribution was created in whole or in part by me and I
    have the right to submit it under the open source license
    indicated in the file; or

(b) The contribution is based upon previous work that, to the best
    of my knowledge, is covered under an appropriate open source
    license and I have the right under that license to submit that
    work with modifications, whether created in whole or in part
    by me, under the same open source license (unless I am
    permitted to submit under a different license), as indicated
    in the file; or

(c) The contribution was provided directly to me by some other
    person who certified (a), (b) or (c) and I have not modified
    it.

(d) I understand and agree that this project and the contribution
    are public and that a record of the contribution (including all
    personal information I submit with it, including my sign-off) is
    maintained indefinitely and may be redistributed consistent with
    this project or the open source license(s) involved.
```

If your employer has rights to code you write, make sure you're allowed to contribute it before signing off.

Code generated with AI assistants is welcome, but you're responsible for it as if you wrote it: review it, test it, and only sign off if you have the right to submit it.

## Trademarks

The license covers the code, not the Dapple names and logos. See [TRADEMARK.md](TRADEMARK.md) before naming a fork or a hosted service.

## Becoming a maintainer

The project is maintained by the DappleAI Co. team (see [MAINTAINERS.md](MAINTAINERS.md)), and we want community maintainers too. The path is:

1. **Contributor:** you've had pull requests merged.
2. **Triager:** after several good contributions and helpful participation in issues and reviews, a maintainer may invite you to the triage role. Triagers label, close and reproduce issues, and review pull requests.
3. **Maintainer:** triagers who show sustained, good-judgment reviews in an area of the codebase (for example a crate, the docs, or the Nushell tooling) can be nominated by an existing maintainer. Maintainers can approve and merge PRs. Nominations are discussed among the current maintainers and accepted by consensus.

You can also ask: if you want to take on more responsibility, say so in an issue or to a maintainer. Maintainers who become inactive for an extended period may move to emeritus status, and can return at any time.

Maintainers are expected to follow the Code of Conduct, review promptly and kindly, and keep sensitive matters (security reports, conduct reports) private.

## Questions

Ask in [Discussions](https://github.com/DappleAI/dapple-core/discussions), and see [SUPPORT.md](SUPPORT.md) for the other channels. Thanks for contributing!
