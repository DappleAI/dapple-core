#!/usr/bin/env bash
# Runs the hello-dapple worked example end to end against a Quick Start
# setup: Postgres (migrated) + `dapple-prompt-api` on port 8001.
#
#   examples/run-hello-dapple.sh [NAME]
#
# Needs: curl, jq, openssl, tar, and psql (or the dapple-db container from the
# Quick Start, which it uses when psql is not installed).
# Optional env: DATABASE_URL (for psql), API (default http://localhost:8001),
# GUIDE_DIR (default guides/hello-dapple next to this script), DAPPLE_TOKEN (skip
# token creation and use this dpl_ token).
set -euo pipefail

API=${API:-http://localhost:8001}
HERE=$(cd "$(dirname "$0")" && pwd)
GUIDE_DIR=${GUIDE_DIR:-$HERE/guides/hello-dapple}
NAME=${1:-Ada}

die() { echo "error: $*" >&2; exit 1; }
for bin in curl jq openssl tar; do command -v "$bin" >/dev/null || die "$bin not found"; done

# Fail on any non-2xx and print the body.
call() {
  local out code
  out=$(mktemp)
  code=$(curl -sS -o "$out" -w '%{http_code}' -H "Authorization: Bearer $TOKEN" "$@") || { cat "$out" >&2; die "curl failed: $*"; }
  if [[ $code != 2* ]]; then cat "$out" >&2; echo >&2; rm -f "$out"; die "HTTP $code from: $*"; fi
  cat "$out"; rm -f "$out"
}

curl -sf "$API/api/health_check" >/dev/null || die "API not reachable at $API"

# ---------------------------------------------------------------- 1. auth
if [[ -z ${DAPPLE_TOKEN:-} ]]; then
  # Use local psql if there is one, otherwise the one inside the Quick Start container.
  if command -v psql >/dev/null; then
    : "${DATABASE_URL:?set DATABASE_URL (or DAPPLE_TOKEN)}"
    run_psql() { psql "$DATABASE_URL" "$@"; }
  elif docker inspect dapple-db >/dev/null 2>&1; then
    run_psql() { docker exec -i dapple-db psql -U dapple -d dapple "$@"; }
  else
    die "need psql or the dapple-db container (or set DAPPLE_TOKEN)"
  fi
  # dpl_ + 32 random bytes, base64url without padding (47 chars total).
  DAPPLE_TOKEN="dpl_$(openssl rand 32 | base64 | tr '+/' '-_' | tr -d '=\n')"
  run_psql -q -v ON_ERROR_STOP=1 -v token="$DAPPLE_TOKEN" >/dev/null <<'SQL'
WITH u AS (
  INSERT INTO auth.users (name, email) VALUES ('Example User', 'me@example.com') RETURNING id
), d AS (
  INSERT INTO rev.user_details (user_id) SELECT id FROM u RETURNING user_id
)
INSERT INTO web.api_tokens (user_id, name, token_hash, token_prefix)
SELECT user_id, 'quickstart', sha256(convert_to(:'token', 'UTF8')), left(:'token', 8) FROM d;
SQL
  echo "== created API token ${DAPPLE_TOKEN:0:8}..."
fi
TOKEN=$DAPPLE_TOKEN

# ---------------------------------------------------------------- 2. ingest
TARBALL=$(mktemp -d)/hello-dapple.tar.gz
# COPYFILE_DISABLE stops macOS tar adding ._* files, which the parser rejects.
COPYFILE_DISABLE=1 tar czf "$TARBALL" -C "$(dirname "$GUIDE_DIR")" "$(basename "$GUIDE_DIR")"

SLUG=hello-dapple
PATH_ID=$(call "$API/api/guides/?query=all" | jq -r --arg s "$SLUG" '[.objs[] | select(.slug == $s)][0].path_id // empty')
if [[ -z $PATH_ID ]]; then
  INGEST=$(call -F "file=@$TARBALL" "$API/api/guides/ingest")
  GUIDE_ID=$(jq -r '.guide.id' <<<"$INGEST")
  PLAYBOOK_ID=$(jq -r '.derived_objects.playbook_ids[0]' <<<"$INGEST")
  echo "== ingested guide $GUIDE_ID (playbook $PLAYBOOK_ID)"
else
  # Re-POSTing an existing guide fails (duplicate title); update it in place instead.
  call -X PATCH -F "file=@$TARBALL" "$API/api/guides/$PATH_ID/ingest" | jq -c '{status, guide_id}'
  read -r GUIDE_ID PLAYBOOK_ID < <(call "$API/api/guides/?query=all" |
    jq -r --arg s "$SLUG" '[.objs[] | select(.slug == $s)][0] | "\(.id) \(.playbooks[0].playbook_id)"')
  echo "== reusing guide $GUIDE_ID (playbook $PLAYBOOK_ID)"
fi
[[ $GUIDE_ID != null && $PLAYBOOK_ID != null ]] || die "could not read guide/playbook ids"

# ---------------------------------------------------------------- 3. journey
JOURNEY_ID=$(call -H 'Content-Type: application/json' "$API/api/journeys/" \
  -d "$(jq -n --arg g "$GUIDE_ID" --arg p "$PLAYBOOK_ID" \
        '{objs: [{name: "My first journey", guide_id: $g, playbook_id: $p}]}')" | jq -r '.objs[0].id')
echo "== journey $JOURNEY_ID"

# What does the step need? (one operator slot, one computed slot)
STEPS=$(call "$API/api/journeys/$JOURNEY_ID/steps")
jq '.objs[0] | {stage_name, done, exposed_slots: [.exposed_slots[] | {name, producer, bound, label: .input.label_text}]}' <<<"$STEPS"
STAGE_STEP_ID=$(jq -r '.objs[0].stage_step_id' <<<"$STEPS")
NAME_SLOT_ID=$(jq -r '.objs[0].exposed_slots[] | select(.name == "name") | .value_slot_id' <<<"$STEPS")
GREETING_SLOT_ID=$(jq -r '.objs[0].exposed_slots[] | select(.name == "greeting") | .value_slot_id' <<<"$STEPS")

# The dispatch names the step's tasks by step_task_id, read from the playbook.
STEP_TASK_ID=$(call -g "$API/api/playbooks/?query=by_object_ids&ids[0]=$PLAYBOOK_ID" |
  jq -r --arg ss "$STAGE_STEP_ID" '.objs[0].stages[].steps[] | select(.id == $ss) | .tasks[0].id')

# ---------------------------------------------------------------- 4. dispatch
DISPATCH_ID=$(call -H 'Content-Type: application/json' "$API/api/dispatches/" \
  -d "$(jq -n --arg j "$JOURNEY_ID" --arg ss "$STAGE_STEP_ID" --arg st "$STEP_TASK_ID" \
        '{objs: [{journey_id: $j, intent: {}, steps: [{stage_step_id: $ss, params: {}, tasks: [{step_task_id: $st}]}]}]}')" |
  jq -r '.objs[0].id')
echo "== dispatch $DISPATCH_ID (waiting for input)"

# ---------------------------------------------------------------- 5. answer -> runs
call -H 'Content-Type: application/json' "$API/api/dispatch-intent-bindings/" \
  -d "$(jq -n --arg d "$DISPATCH_ID" --arg vs "$NAME_SLOT_ID" --arg v "$NAME" \
        '{objs: [{dispatch_id: $d, value_slot_id: $vs, text_items: [{value: $v}]}]}')" |
  jq -c '.objs[0] | {value_slot_name, text_items: [.text_items[].value]}'

# ---------------------------------------------------------------- 6. poll
STATUS=""
for _ in $(seq 1 30); do
  ATTEMPTS=$(call "$API/api/dispatches/$DISPATCH_ID/task_attempt/")
  STATUS=$(jq -r '.objs[-1].status // empty' <<<"$ATTEMPTS")
  [[ $STATUS == ok || $STATUS == failed || $STATUS == unsafe || $STATUS == canceled ]] && break
  sleep 1
done
jq '.objs[-1] | {status, context_data, computed_outputs: .context_metadata.computed_outputs, error_detail}' <<<"$ATTEMPTS"
[[ $STATUS == ok ]] || die "task did not finish ok (status: ${STATUS:-none})"

# ---------------------------------------------------------------- 7. result
GREETING=$(call "$API/api/journeys/$JOURNEY_ID/bindings" |
  jq -r --arg vs "$GREETING_SLOT_ID" '.bindings[] | select(.value_slot_id == $vs) | .text_value')
[[ -n $GREETING ]] || die "greeting was not bound"
call "$API/api/journeys/$JOURNEY_ID/steps" | jq -c '.objs[0] | {done, exposed_slots: [.exposed_slots[] | {name, bound}]}'
echo "== greeting: $GREETING"
