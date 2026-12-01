# Core Execution Model

> **Audience:** Prompt Engineers · Product · Agents · Developers

This document describes how Dapple Core runs a workflow, from the smallest unit of work up to the user's session.

```
Guide (what an author writes and ingests)
  └── Playbook (one runnable workflow)
        └── Stage (a pane the user moves between)
              └── Step (an interaction on that pane)
                    └── Task (one Nushell script)

Journey = one user's run of one playbook, pinned to one guide version
```

---

<!-- ANCHOR: task -->
## Task

A Task is the smallest unit of work: one Nushell script that does one clear job (for example: `collect-personal-data`, `format-resume`). Authors write it as a `:::nushell` block in a guide.

**The contract.** A task reads its input from `$in` and returns a record with two fields:

```nushell
let name = ($in.bindings.name | str trim)
{
    payload: { greeting: $"Hello, ($name)!" }    # the task's output
    signals: { greeted: true }                   # control-plane metadata
}
```

- **`$in.bindings`** holds every value the journey has bound so far, keyed by value-slot name: the user's answers and the outputs of earlier steps, including steps in earlier stages. This is how a task should read its inputs.
- **`payload`** is the task's output. It is stored as the task attempt's `context_data`, passed to the next task in the step, and used to fill the step's computed outputs.
- **`signals`** reports on the run (counts, flags). `signals.unsafe = true` vetoes the step; see [Step](#step).

Tasks run inside a sandbox: a script that calls an external command is rejected when it is parsed, no plugins are loaded, and each run starts with a fresh environment, so changes to `$env` don't carry over. To call a model, render a document or open a dataset, a task uses Dapple's built-in commands, such as `prompt send`, `document render` and `dataset open`.

**Good Tasks:**
- Have a single responsibility.
- Read their inputs from `$in.bindings`, not from files or the environment.
- Return everything downstream needs in `payload`.
- Are safe to run again, because a retry re-runs the whole step.

**Example responsibilities:** extract structured data from free text, ask a model to draft a section, render Markdown to PDF.
<!-- ANCHOR_END: task -->

---

<!-- ANCHOR: step -->
<a id="setup-step"></a>
## Step

A Step is a **dynamic sub-interaction within a [Stage](#stage)**: one round-trip of work, and any input the user gives for it, before the user moves to the next stage. If a Stage is a form or pane, its Steps are the interactions on that pane. The typical shape is **generate → pick → refine**: a task generates candidates, the user picks one, and a later step refines the pick.

**Multi-step stages are the norm**; that is what Steps are for. Per-step status (`GET /api/journeys/{id}/steps`) tells a client *which* interaction is waiting for input.

**Author checklist:**
- [ ] List the step's Tasks in the order they should run.
- [ ] Expose the value slots this step needs or produces on the step itself (`:::step { expose: [...] }`). See [Value-Slot Overlays](../../journey-planner-guide/value-slot-overlays.md).
- [ ] For each computed output, say where in the payload it comes from (`source_path`).

**Example:** `build-resume-step` runs `collect-personal-data` → `format-resume` → `render-pdf`.

**Execution semantics (fail-together).** A Step's Tasks run one at a time, in authored order, and each task's `payload` is passed to the next through `$in`. The step **stops at the first failure**: later tasks don't run. A task can also **veto** the step by returning `signals.unsafe = true`; its attempt ends in the terminal `unsafe` phase, and the step must not be re-run.

A step is a coherence and retry boundary, not a database transaction. Nothing rolls back: every task attempt and payload is kept as history. The step's **computed outputs are bound once, together, when every task has succeeded**. A failed or vetoed step binds nothing. To retry, create a new dispatch for the step; the newest binding of each value wins.
<!-- ANCHOR_END: step -->

---

<!-- ANCHOR: stage -->
## Stage

A Stage is a **static form or pane** the user lands on; moving to the next stage is real navigation to the next pane. A Stage holds one or more [Steps](#step), the interactions on that pane before the user moves on. A single-step stage is the simple case, not the model.

A stage's completion (`GET /api/journeys/{id}/stages`, `done` per stage) is the **roll-up of its steps**: the stage is done when every step is. Expose a value slot at the step level when one step owns it, and at the stage level only when the whole stage shares it.
<!-- ANCHOR_END: stage -->

---

<!-- ANCHOR: playbook -->
## Playbook

A Playbook is one runnable workflow: an ordered set of Stages and their Steps that produces a result for the user. Authors don't create playbooks directly. Ingest derives them from the `:::stage` and `:::step` blocks in a guide.

Every playbook belongs to a **guide**. A guide holds a single playbook, or a group of playbooks related by topic or function. Each ingest of a changed guide creates a new, immutable guide version, and the playbooks it produces are pinned to that version.

**Design guidance:** keep playbooks focused. Prefer several small, related playbooks in one guide over one large playbook.
<!-- ANCHOR_END: playbook -->

---

<!-- ANCHOR: journey -->
## Journey

A Journey is one user's run of one playbook: the session in which the user answers what the playbook needs and receives its results. Running a playbook *is* creating a journey; there is no separate run object.

A journey is created with an exact guide version and an exact playbook from that version (`guide_id` and `playbook_id`). It stays on that version even after the guide is re-ingested, so a running journey never changes underneath the user. When it's created, the journey is also given the brief packs of its guide version, which describe the questions to ask.

A journey can continue from an earlier one (`predecessor_journey_id`). It then inherits the earlier journey's bound values, and with `fork_stage_id` it can redo the work from a given stage onward.

```mermaid
flowchart LR
  A[User picks a playbook] --> B[Create journey]
  B --> C[Debrief: answer the brief packs]
  C --> D[Dispatch steps]
  D --> E[Review and iterate]
```

**Key insight:** users don't interact with playbooks directly. They experience journeys. The journey is the user-facing concept; the playbook is the definition it runs.
<!-- ANCHOR_END: journey -->

---

## What each level provides

- **Guide:** authoring, versioning, and the text and context for its playbooks.
- **Playbook:** the runnable definition, pinned to a guide version.
- **Stage:** a pane the user moves between; completion is the roll-up of its steps.
- **Step:** ordered, fail-together task execution and the user input it needs.
- **Task:** one responsibility, `$in` in and `{ payload, signals }` out.
- **Journey:** one user's run of one playbook, holding every value bound along the way.
