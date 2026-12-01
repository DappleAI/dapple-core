# Examples

| Guide | Shows | Model |
|---|---|---|
| [`hello-dapple`](guides/hello-dapple/) | The smallest complete guide: one question, one task, one computed answer | No |
| [`trip-budget`](guides/trip-budget/) | Two stages, `int` and `number` inputs, an optional answer, and a later stage reading an earlier one | No |
| [`tagline-studio`](guides/tagline-studio/) | Generate → pick → refine on one pane: a model drafts options, you pick one, the model polishes it | Yes |

## Run any example

`run-guide.py` runs a guide the way a client app would: it ingests the guide, starts a journey, walks the steps in order answering from a JSON file, and prints each task's payload and signals. It needs Python 3 and the API from the [Docker quick start](../README.md#with-docker):

```bash
export DAPPLE_TOKEN=$(docker compose exec api dapple-admin create-token --email me@example.com)
examples/run-guide.py examples/guides/trip-budget examples/answers/trip-budget.json
```

Each guide's answers are in [`answers/`](answers/). For a pick between generated options, the answer is the index of the option to choose.

`tagline-studio` calls a model. Without an API key, the quick start's conduit answers from a stub model that echoes the prompt; the guide's tasks notice and fall back to placeholder options, reporting `"model": "stub"` in their signals. Put `ANTHROPIC_API_KEY=sk-ant-...` in `.env` and restart the stack for real taglines.

CI runs every guide here with a dry-run ingest, and runs each one that has an answers file end to end in the Docker quick start.

## hello-dapple

[`guides/hello-dapple/`](guides/hello-dapple/) is the smallest complete guide: one stage, one step and one Nushell task. It asks for a name and computes a greeting. No LLM is involved, so it runs without an API key.

The quickest way to run it is with the [Docker quick start](../README.md#with-docker):

```bash
docker compose run --rm example Ada
```

Against an API you started [from source](../README.md#from-source), run the script instead:

```bash
examples/run-hello-dapple.sh Ada
```

Either way it ends with `== greeting: Hello, Ada! Welcome to Dapple.`

The rest of this page does the same thing by hand, one API call at a time, so you can see what each call does. It needs `curl` and `jq`, and the API from the quick start running on `localhost:8001`.

### The guide

The step exposes two value slots. The operator fills in `name`, and the task computes `greeting` from it:

```nushell
# The operator's answer arrives in $in.bindings, keyed by value-slot name.
let name = ($in.bindings.name | str trim)
{
    payload: {
        greeting: $"Hello, ($name)! Welcome to Dapple."
        letters: ($name | str length)
        shout: ($name | str upcase)
    }
    signals: { greeted: true }
}
```

A `:::brief-output` with `source_path: "/greeting"` binds the payload's `greeting` field to the `greeting` slot once the task succeeds. The rest of the guide is its metadata (`guide.toml`, `SUMMARY.md`, `CONDUITS.md`) and display text (`locales/en.ftl`).

### 1. Create an API token

Every endpoint needs a bearer token. A fresh database has no users, so create the first user and a token with the `dapple-admin` CLI. It connects to the database directly (there is no HTTP route for this, by design) and prints only the token:

```bash
export DAPPLE_TOKEN=$(SQLX_OFFLINE=true cargo run -q -p dapple-prompt-api --bin dapple-admin -- \
  create-token --email me@example.com)
AUTH="Authorization: Bearer $DAPPLE_TOKEN"
API=http://localhost:8001
```

It reads `DAPPLE_PROMPT_DATABASE_URL` from the quick start. Running it again with the same email reuses the user and adds another token.

### 2. Ingest the guide

Ingest takes a tarball of the guide directory:

```bash
tar czf hello-dapple.tar.gz -C examples/guides hello-dapple
curl -s -H "$AUTH" -F file=@hello-dapple.tar.gz $API/api/guides/ingest > ingest.json
GUIDE_ID=$(jq -r '.guide.id' ingest.json)
PLAYBOOK_ID=$(jq -r '.derived_objects.playbook_ids[0]' ingest.json)
```

Ingest turns the guide into a versioned playbook, its stage, step and task, and the brief pack that describes the inputs. The ids are exact versions: a journey is pinned to the guide version it starts on.

Ingesting the same guide a second time returns `409 GUIDE_ALREADY_EXISTS`, with the existing guide's `path_id`. To update it, use `PATCH /api/guides/{path_id}/ingest`, as [the script](run-hello-dapple.sh) does.

### 3. Start a journey and see what it needs

```bash
JOURNEY_ID=$(curl -s -H "$AUTH" -H 'Content-Type: application/json' $API/api/journeys \
  -d "{\"objs\":[{\"name\":\"My first journey\",\"guide_id\":\"$GUIDE_ID\",\"playbook_id\":\"$PLAYBOOK_ID\"}]}" \
  | jq -r '.objs[0].id')

curl -s -H "$AUTH" $API/api/journeys/$JOURNEY_ID/steps > steps.json
jq '.objs[0] | {stage_name, done, slots: [.exposed_slots[] | {name, producer, bound, label: .input.label_text}]}' steps.json
```

```json
{
  "stage_name": "say-hello",
  "done": false,
  "slots": [
    { "name": "name", "producer": "operator", "bound": false, "label": "What should we call you?" },
    { "name": "greeting", "producer": "computed", "bound": false, "label": null }
  ]
}
```

`operator` slots are the ones a client asks the user for, using the `input` render spec. `computed` slots are filled in by the server.

### 4. Create a dispatch, then answer

A dispatch runs one or more steps. It names each step's tasks by `step_task_id`, which `/steps` lists:

```bash
STAGE_STEP_ID=$(jq -r '.objs[0].stage_step_id' steps.json)
NAME_SLOT_ID=$(jq -r '.objs[0].exposed_slots[] | select(.name=="name") | .value_slot_id' steps.json)
STEP_TASK_ID=$(jq -r '.objs[0].tasks[0].step_task_id' steps.json)

DISPATCH_ID=$(curl -s -H "$AUTH" -H 'Content-Type: application/json' $API/api/dispatches \
  -d "{\"objs\":[{\"journey_id\":\"$JOURNEY_ID\",\"intent\":{},\"steps\":[{\"stage_step_id\":\"$STAGE_STEP_ID\",\"params\":{},\"tasks\":[{\"step_task_id\":\"$STEP_TASK_ID\"}]}]}]}" \
  | jq -r '.objs[0].id')
```

The dispatch waits, because `name` isn't bound yet. Binding the answer is what starts it:

```bash
curl -s -H "$AUTH" -H 'Content-Type: application/json' $API/api/dispatch-intent-bindings \
  -d "{\"objs\":[{\"dispatch_id\":\"$DISPATCH_ID\",\"value_slot_id\":\"$NAME_SLOT_ID\",\"text_items\":[{\"value\":\"Ada\"}]}]}"
```

### 5. Read the result

The task runs in the background inside the API process, and takes about a second. Poll its attempts until `status` is `ok`:

```bash
curl -s -H "$AUTH" $API/api/dispatches/$DISPATCH_ID/task_attempt \
  | jq '.objs[-1] | {status, context_data, computed_outputs: .context_metadata.computed_outputs}'
```

```json
{
  "status": "ok",
  "context_data": { "greeting": "Hello, Ada! Welcome to Dapple.", "letters": 3, "shout": "ADA" },
  "computed_outputs": [ { "name": "greeting", "outcome": "produced", "value_slot_id": "…" } ]
}
```

`context_data` is the task's payload. `computed_outputs` shows that the `greeting` slot was bound from it. Fetching `/api/journeys/$JOURNEY_ID/steps` again now shows both slots bound and the step `done`. `/api/journeys/$JOURNEY_ID/bindings` returns every value the journey holds.

