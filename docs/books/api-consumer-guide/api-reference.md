# OpenAPI Reference

> **Audience:** SDK Consumers · Frontend Developers · Agents

The complete reference for every endpoint, request body and response type is generated from the API's own code as an OpenAPI 3.1 document. It's always in step with the server it came from.

## The published reference

- **[Browse the API reference](../api-reference/)**: every endpoint, rendered with Redoc.
- **[Download `openapi.json`](../api-reference/openapi.json)**: the raw document, for code generators, Postman or Insomnia.

Both are rebuilt from the `main` branch every time it changes, so they describe the latest code, not necessarily the release you run.

## From your own server

Every running API serves its own document, describing exactly the version it runs. Neither route needs a token:

| Route | What it returns |
|-------|-----------------|
| `GET /api.json` | The OpenAPI document as JSON. |
| `GET /docs` | The same document rendered with Redoc. |

To get the document without running a server, for example in a build script, use `dapple-admin`. It needs no database:

```bash
cargo run -p dapple-prompt-api --bin dapple-admin -- openapi > openapi.json
```

## What it covers

The document describes the API this guide is about, served by `dapple-prompt-api`. The separately authenticated API for third-party companies has its own surface; see the [External API Consumer Guide](../external-api-consumer-guide/preface.md).

For how the endpoints fit together (batch envelopes, query variants, ordering), read [API Patterns and Semantics](./api-patterns.md) first. [Endpoint Reference](./endpoint-reference.md) groups the most-used endpoints by task.
