#!/usr/bin/env python3
"""Run any example guide end to end against a running Dapple Core API.

    examples/run-guide.py GUIDE_DIR ANSWERS_JSON

It does what a client app does: ingests the guide, starts a journey, and walks
the playbook's steps in order. For each step it answers the operator questions
from ANSWERS_JSON, dispatches the step, waits for its tasks, and prints their
payloads and signals. At the end it prints every value the journey holds.

ANSWERS_JSON maps value-slot names to answers. For a pick between generated
options, give the 0-based index of the option to choose (default 0). An
optional input with no answer is left unbound.

Environment:
  API            the API's base URL (default http://localhost:8001)
  DAPPLE_TOKEN   a dpl_ API token, e.g. from `dapple-admin create-token`

Needs only Python 3.9+; no third-party packages. Exits non-zero if any step
fails or the journey doesn't finish.
"""

import io
import json
import os
import sys
import tarfile
import time
import urllib.error
import urllib.request
import uuid

API = os.environ.get("API", "http://localhost:8001").rstrip("/")
TERMINAL = {"ok", "failed", "unsafe", "canceled"}
ITEM_FIELD = {
    "text": "text_items",
    "int": "int_items",
    "number": "number_items",
    "bool": "bool_items",
    "json": "json_items",
}


def die(msg):
    print(f"error: {msg}", file=sys.stderr)
    sys.exit(1)


def call(method, path, body=None, raw=None, content_type="application/json"):
    data = raw if raw is not None else (json.dumps(body).encode() if body is not None else None)
    req = urllib.request.Request(API + path, data=data, method=method)
    req.add_header("Authorization", f"Bearer {TOKEN}")
    if data is not None:
        req.add_header("Content-Type", content_type)
    try:
        with urllib.request.urlopen(req, timeout=120) as resp:
            return resp.status, json.loads(resp.read() or b"null")
    except urllib.error.HTTPError as e:
        return e.code, json.loads(e.read() or b"null")
    except urllib.error.URLError as e:
        die(f"cannot reach the API at {API}: {e.reason}")


def check(code, res, what):
    if code not in (200, 201):
        die(f"{what}: HTTP {code}: {json.dumps(res)}")
    return res


def guide_tarball(guide_dir):
    buf = io.BytesIO()
    with tarfile.open(fileobj=buf, mode="w:gz") as tar:
        tar.add(guide_dir, arcname=os.path.basename(os.path.normpath(guide_dir)))
    boundary = uuid.uuid4().hex
    body = (
        f'--{boundary}\r\nContent-Disposition: form-data; name="file"; filename="guide.tar.gz"\r\n'
        "Content-Type: application/gzip\r\n\r\n"
    ).encode() + buf.getvalue() + f"\r\n--{boundary}--\r\n".encode()
    return body, f"multipart/form-data; boundary={boundary}"


def ingest(guide_dir):
    """Ingest the guide, or add a version if it exists. Returns the guide id."""
    body, content_type = guide_tarball(guide_dir)
    code, res = call("POST", "/api/guides/ingest", raw=body, content_type=content_type)
    if code == 201:
        return res["guide"]["id"]
    if code == 409 and res and res.get("path_id"):
        res = check(*call("PATCH", f"/api/guides/{res['path_id']}/ingest",
                          raw=body, content_type=content_type), "re-ingest")
        # Unchanged content is refreshed in place ({guide_id}); changed content
        # becomes a new version ({guide: {id}}).
        return res.get("guide_id") or res["guide"]["id"]
    die(f"ingest: HTTP {code}: {json.dumps(res)}")


def bound_value(binding):
    for key in ("text_value", "int_value", "number_value", "bool_value", "json_value", "asset_id"):
        if binding.get(key) is not None:
            return binding[key]
    return None


def answer_for(slot, answers, journey_id):
    """The value to bind for an operator slot, or None to leave it unbound."""
    spec = slot.get("input") or {}
    if spec.get("candidate_source_value_slot_id"):
        bindings = check(*call("GET", f"/api/journeys/{journey_id}/bindings"), "bindings")
        options = next((bound_value(b) for b in bindings["bindings"]
                        if b["value_slot_id"] == spec["candidate_source_value_slot_id"]), None)
        if not options:
            die(f"no generated options to pick from for {slot['name']}")
        index = answers.get(slot["name"], 0)
        choice = options[index]
        print(f"   pick {slot['name']} = option {index}: {choice['label']!r}")
        return choice["value"]
    if slot["name"] in answers:
        print(f"   answer {slot['name']} = {answers[slot['name']]!r}")
        return answers[slot["name"]]
    if spec.get("optional"):
        print(f"   skip {slot['name']} (optional)")
        return None
    die(f"ANSWERS_JSON has no answer for {slot['name']}")


def run_step(step, answers, journey_id):
    """Dispatch one step, bind its answers, and wait for its tasks."""
    dispatch = check(*call("POST", "/api/dispatches", {"objs": [{
        "journey_id": journey_id,
        "intent": {},
        "steps": [{
            "stage_step_id": step["stage_step_id"],
            "params": {},
            "tasks": [{"step_task_id": t["step_task_id"]} for t in step["tasks"]],
        }],
    }]}), "create dispatch")["objs"][0]["id"]

    bindings = []
    for slot in step["exposed_slots"]:
        if slot["producer"] != "operator" or slot["bound"]:
            continue
        value = answer_for(slot, answers, journey_id)
        if value is None:
            continue
        kind = slot["value_kind"]
        if kind not in ITEM_FIELD:
            die(f"{slot['name']}: this runner can't bind {kind} slots")
        item = str(value) if kind == "number" else value
        bindings.append({"dispatch_id": dispatch, "value_slot_id": slot["value_slot_id"],
                         ITEM_FIELD[kind]: [{"value": item}]})
    if bindings:
        check(*call("POST", "/api/dispatch-intent-bindings", {"objs": bindings}), "bind answers")

    for _ in range(180):
        attempts = check(*call("GET", f"/api/dispatches/{dispatch}/task_attempt"), "attempts")["objs"]
        finished = [a for a in attempts if a["status"] in TERMINAL]
        if any(a["status"] != "ok" for a in finished) or len(finished) >= len(step["tasks"]):
            break
        time.sleep(1)
    else:
        die(f"step {step['stage_step_id']} did not finish within 3 minutes")

    for attempt in attempts:
        signals = (attempt.get("context_metadata") or {}).get("signals")
        print(f"   task {attempt['status']}: payload {json.dumps(attempt['context_data'])}")
        print(f"   signals {json.dumps(signals)}")
        if attempt["status"] != "ok":
            die(f"task ended {attempt['status']}: {attempt.get('error_detail')}")


def main():
    if len(sys.argv) != 3:
        print(__doc__.strip(), file=sys.stderr)
        sys.exit(2)
    guide_dir, answers_path = sys.argv[1], sys.argv[2]
    with open(answers_path) as f:
        answers = json.load(f)

    guide_id = ingest(guide_dir)
    guide = check(*call("GET", f"/api/guides/{guide_id}"), "read guide")
    guide = guide.get("obj", guide)
    playbook_id = guide["playbooks"][0]["playbook_id"]
    journey_id = check(*call("POST", "/api/journeys", {"objs": [{
        "name": f"run-guide {guide['title']}", "guide_id": guide_id, "playbook_id": playbook_id,
    }]}), "create journey")["objs"][0]["id"]
    print(f"== {guide['title']}: journey {journey_id}")

    seen = set()
    while True:
        steps = check(*call("GET", f"/api/journeys/{journey_id}/steps"), "steps")["objs"]
        pending = [s for s in steps if not s["done"]]
        if not pending:
            break
        step = pending[0]
        if step["stage_step_id"] in seen:
            die(f"step {step['stage_step_id']} ran but is not done; check its computed outputs")
        seen.add(step["stage_step_id"])
        print(f"-- {step['stage_name']}: step {len(seen)}")
        run_step(step, answers, journey_id)

    print("== journey done; its values:")
    names = {slot["value_slot_id"]: slot["name"] for s in steps for slot in s["exposed_slots"]}
    bindings = check(*call("GET", f"/api/journeys/{journey_id}/bindings"), "bindings")["bindings"]
    for binding in bindings:
        name = names.get(binding["value_slot_id"], binding["value_slot_id"])
        print(f"   {name} = {json.dumps(bound_value(binding))}")


TOKEN = os.environ.get("DAPPLE_TOKEN") or die("set DAPPLE_TOKEN to a dpl_ API token")
main()
