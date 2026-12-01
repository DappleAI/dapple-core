# Documentation

## Start here

- **[Quick start](../README.md#quick-start)**: run Dapple Core with Docker or from source.
- **[Examples](../examples/README.md)**: the hello-dapple guide, run step by step against the API.
- **[Concepts](CONCEPTS.md)**: playbooks, journeys, stages and steps, guides, and the data model.
- **[Development](DEVELOPMENT.md)**: the crates, tests, linting, migrations and conventions.

## Books

Long-form documentation, each an [mdBook](https://rust-lang.github.io/mdBook/). The first three are published, with the API reference, at **[dappleai.github.io/dapple-core](https://dappleai.github.io/dapple-core/)**; `docs/site/build.sh` builds the same site locally. See the [books index](books/README.md).

- **[API consumer guide](books/api-consumer-guide/SUMMARY.md)**: using the REST API and the Rust SDK.
- **[External API consumer guide](books/external-api-consumer-guide/SUMMARY.md)**: the separately authenticated surface for third-party companies.
- **[Journey planner guide](books/journey-planner-guide/SUMMARY.md)**: writing guides: directives, Nushell tasks, Fluent text, ingest.
- **[Journey builder guide](books/journey-builder-guide/SUMMARY.md)**: internals: parser, data layer, flow engine, conduit, deployment.

## Project

- **[Contributing](../CONTRIBUTING.md)**, **[Maintainers](../MAINTAINERS.md)**, **[Support](../SUPPORT.md)**
- **[Security policy](../SECURITY.md)**, **[Code of Conduct](../CODE_OF_CONDUCT.md)**
- **[Changelog](../CHANGELOG.md)**, **[Trademarks](../TRADEMARK.md)**

## History

[`plans/`](plans/) holds design notes, both in flight and historical. They record why things are the way they are and are not kept current, so the code and the documents above win where they disagree.
