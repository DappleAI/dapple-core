# Concepts

The ideas you need to read Dapple Core's API and code. For the full treatment, see the [books](books/README.md); for how a dispatch runs, see [core execution model](books/_foundation/concepts/core-execution-model.md).

## Journey-centric design

People who use a Dapple-powered app see journeys, not internal objects:

1. **Pick a workflow** (a playbook).
2. **Answer what it needs to know** (the debrief interview).
3. **Let it run** (a dispatch executes in the background).
4. **Review the results**, and iterate if needed.

| Internal object | What the user experiences |
|---|---|
| Playbook | The workflow they pick |
| Journey | Their session |
| Stage | A form or pane they move between |
| Step | An interaction on a pane, such as generate → pick → refine |
| Brief, BriefPack, BriefGroup | The debrief interview |
| Dispatch | Background execution |

API consumers should keep the internal names out of their user interface. The [API consumer guide](books/api-consumer-guide/SUMMARY.md) shows how.

### Stages are panes; steps are the interactions on them

A **stage** is a static form or pane the user lands on. Moving to the next stage is real navigation to the next pane. **Steps** are the interactions within a pane before the user moves on: generate candidates, pick one, refine it. Multi-step stages are the norm; that is what steps are for.

Clients poll `GET /api/journeys/{id}/steps` to learn which interaction is waiting for input, and `GET /api/journeys/{id}/stages` for the per-pane roll-up.

Value slots are the named values a journey collects and produces. Guides decide which slots each node shows (`expose`) or hides (`mask`). A slot that one step needs or produces is exposed on that step; stage-level `expose` is for a slot the whole pane shares.

## Guides

A **guide** is the unit an author writes and ingests: a directory of Markdown with directives (`:::stage`, `:::step`, `:::nushell`, `:::brief-pack`, …), a `guide.toml`, a `SUMMARY.md`, a `CONDUITS.md` that frames every LLM call the guide makes, and Fluent `.ftl` files for all display text. Ingest turns a guide into a versioned playbook, its stages, steps and tasks, and the brief packs that describe its inputs. The [journey planner guide](books/journey-planner-guide/SUMMARY.md) covers authoring.

## Data model principles

1. **Append-only.** Changes create new records instead of updating existing ones.
2. **Batch operations.** Every operation is set-wise, using `UNNEST WITH ORDINALITY`, and preserves the caller's order.
3. **Versioned objects.** Immutable versions with path tracking, so history stays queryable.
4. **Content-addressed.** Versions carry a content hash; re-ingesting unchanged content returns the existing version.
5. **Pinned references.** A journey is pinned to the exact guide version it started on, so a later re-ingest never changes a running journey.
6. **Type safety.** SQL is verified at compile time with SQLx.

### Object types

- **Principal objects.** Top-level entities with their own lifecycle: playbook, journey, step, task.
- **Owned dependents.** Share their parent's lifecycle.
- **Shared dependents.** Referenced by many principals.
- **Versioned objects.** Immutable versions with `(major, minor, patch)` numbering.

## Model taxonomy

Models are described in a hierarchy that separates concerns:

```
Provider → Lineage → Tier → Release → Variant
```

- **Provider.** Where the model is hosted (Anthropic, self-hosted).
- **Lineage.** The "prompting language" a model family understands (claude, vits, flan-t5).
- **Tier.** Capability level within a lineage (sonnet, opus, haiku).
- **Release.** A version snapshot.
- **Inference profile.** The model configuration a journey uses.

Playbooks stay model-agnostic: the same workflow can run on Claude, Mistral or a self-hosted model by changing the inference profile. See [model taxonomy](books/_foundation/concepts/model-taxonomy.md).

## API design

REST endpoints follow one pattern:

- `POST /api/{resource}` creates a batch (`{"objs": [...]}`).
- `GET /api/{resource}` queries with filters.
- `PATCH /api/{resource}` updates; for versioned objects it creates a new version.

Results come back in the same order as the inputs. The API publishes its OpenAPI 3.1 document at `/api.json`, with a browsable reference at `/docs`.
