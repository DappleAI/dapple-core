# Budget a trip

This guide splits one job across two stages, the way a multi-pane form would. Stage 1 asks about the stay and prices it. Stage 2 asks about spending and divides the whole budget per traveler, reading what stage 1 collected and computed. It needs no model.

It also shows typed inputs (`int` and `number` slots), an optional answer, and a structured (`json`) result next to a plain-text one.

:::value-slot { name: "destination", kind: "text" }
:::

:::value-slot { name: "nights", kind: "int" }
:::

:::value-slot { name: "nightly_rate", kind: "number" }
:::

:::value-slot { name: "stay_total", kind: "number" }
:::

:::value-slot { name: "travelers", kind: "int" }
:::

:::value-slot { name: "daily_spend", kind: "number" }
:::

:::value-slot { name: "extras", kind: "number" }
:::

:::value-slot { name: "budget", kind: "json" }
:::

:::value-slot { name: "summary", kind: "text" }
:::

:::brief-input { name: "destination-input", control: "text", slot: "destination" }
:::

:::brief-input { name: "nights-input", control: "number", slot: "nights" }
:::

:::brief-input { name: "rate-input", control: "number", slot: "nightly_rate" }
:::

:::brief-output { name: "stay-output", slot: "stay_total", source: "computed", source_path: "/stay_total", title: "Cost of the stay" }
:::

:::brief-input { name: "travelers-input", control: "number", slot: "travelers" }
:::

:::brief-input { name: "daily-input", control: "number", slot: "daily_spend" }
:::

:::brief-input { name: "extras-input", control: "number", slot: "extras", optional: true }
:::

:::brief-output { name: "budget-output", slot: "budget", source: "computed", source_path: "/budget", display: "fields", title: "Budget" }
:::

:::brief-output { name: "summary-output", slot: "summary", source: "computed", source_path: "/summary", title: "In short" }
:::

:::brief { name: "trip-brief", units: ["destination-input", "nights-input", "rate-input", "stay-output", "travelers-input", "daily-input", "extras-input", "budget-output", "summary-output"] }
:::

:::brief-group { name: "trip-group", briefs: ["trip-brief"] }
:::

:::brief-pack { name: "trip-pack", groups: ["trip-group"] }
:::

## Stage 1: price the stay

:::stage { name: "plan-trip" }

:::step { name: "price-step", task: "price-stay", expose: ["destination", "nights", "nightly_rate", "stay_total"] }
:::

:::

Number slots can arrive as text or as numbers, so the task converts them with `into float` before doing arithmetic. A task fails deliberately with `error make`; the message ends up in the task attempt's `error_detail`.

:::nushell { name: "price-stay", tags: [coder] }
let nights = ($in.bindings.nights | into int)
let rate = ($in.bindings.nightly_rate | into float)
if $nights < 1 { error make { msg: "nights must be at least 1" } }
if $rate < 0 { error make { msg: "the nightly rate cannot be negative" } }

{
    payload: { stay_total: ($nights * $rate | math round --precision 2) }
    signals: { nights: $nights }
}
:::

## Stage 2: split the costs

:::stage { name: "split-costs" }

:::step { name: "split-step", task: "split-budget", expose: ["travelers", "daily_spend", "extras", "budget", "summary"] }
:::

:::

This task reads `destination`, `nights` and `stay_total` from stage 1: every binding in the journey is visible to every later task. `extras` is optional, so it may be missing from `$in.bindings`; `?` and `default` handle that.

:::nushell { name: "split-budget", tags: [coder] }
let b = $in.bindings
let travelers = ($b.travelers | into int)
if $travelers < 1 { error make { msg: "there must be at least one traveler" } }

let nights = ($b.nights | into int)
let stay_each = (($b.stay_total | into float) / $travelers)
let daily_each = (($b.daily_spend | into float) * ($nights + 1))
let extras_each = ($b.extras? | default 0 | into float)
let per_person = ($stay_each + $daily_each + $extras_each | math round --precision 2)
let total = ($per_person * $travelers | math round --precision 2)

{
    payload: {
        budget: {
            stay_per_person: ($stay_each | math round --precision 2)
            spending_per_person: ($daily_each | math round --precision 2)
            extras_per_person: $extras_each
            per_person: $per_person
            total: $total
        }
        summary: $"($nights) nights in ($b.destination) for ($travelers): about ($per_person | into string --decimals 2) each, ($total | into string --decimals 2) in all."
    }
    signals: { travelers: $travelers, extras_given: ($b.extras? != null) }
}
:::
