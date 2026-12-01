# Simple Nushell Task (template)

A task reads its inputs from `$in.bindings` and returns `{ payload, signals }`. Copy this block into a guide chapter and adjust the slot names.

```markdown
:::nushell { name: "collect-personal-data" }
# TASK: collect-personal-data
# Reads:   $in.bindings.name, $in.bindings.email, $in.bindings.work_history (optional)
# Returns: payload { name, email, work_history }
let b = $in.bindings

if ($b.name? | is-empty) {
    error make { msg: "collect-personal-data: missing required binding 'name'" }
}

let data = {
    name: ($b.name | str trim)
    email: ($b.email? | default "" | str trim)
    work_history: ($b.work_history? | default "")
}

{
    payload: $data
    signals: { has_email: ($data.email | is-not-empty) }
}
:::
```

To try the logic outside the engine, save the script body as `task.nu` and run it in `nu` against a fixture:

```nushell
'{"bindings": {"name": "Ada", "email": "ada@example.com"}}' | save -f fixture.json
open fixture.json | do { source task.nu }
```

See [Writing Nushell Tasks](../writing-nushell-tasks.md) for the full contract.
