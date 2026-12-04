# Write a tagline

This guide shows the **generate → pick → refine** pattern on a single pane. You describe a product and its audience; a model drafts four taglines; you pick one; the model polishes it.

It runs without an API key. Conduit then answers from its stub model, which echoes the prompt; the tasks notice its `[STUB:` marker, fall back to placeholder options and keep your pick unchanged, and report `model: "stub"` in their signals. Set `ANTHROPIC_API_KEY` for real taglines.

:::value-slot { name: "product", kind: "text" }
:::

:::value-slot { name: "audience", kind: "text" }
:::

:::value-slot { name: "tagline_options", kind: "json" }
:::

:::value-slot { name: "chosen_tagline", kind: "text" }
:::

:::value-slot { name: "final_tagline", kind: "text" }
:::

:::brief-input { name: "product-input", control: "textarea", slot: "product" }
:::

:::brief-input { name: "audience-input", control: "text", slot: "audience" }
:::

:::brief-output { name: "options-output", slot: "tagline_options", source: "computed", source_path: "/choices", display: "hidden" }
:::

:::brief-input { name: "pick-input", control: "radio", slot: "chosen_tagline", candidate_source: "tagline_options" }
:::

:::brief-output { name: "final-output", slot: "final_tagline", source: "computed", source_path: "/tagline", title: "Your tagline" }
:::

:::brief { name: "tagline-brief", units: ["product-input", "audience-input", "options-output", "pick-input", "final-output"] }
:::

:::brief-group { name: "tagline-group", briefs: ["tagline-brief"] }
:::

:::brief-pack { name: "tagline-pack", groups: ["tagline-group"] }
:::

## The stage and its steps

The stage is one pane. Its first step collects the product and audience and generates options; its second step takes your pick and refines it. Each step exposes exactly the slots it needs or produces.

:::stage { name: "write-tagline" }

:::step { name: "generate-step", task: "draft-options", expose: ["product", "audience", "tagline_options"] }
:::

:::step { name: "refine-step", task: "polish-pick", expose: ["chosen_tagline", "final_tagline"] }
:::

:::

## Generate: draft the options

The task sends the product and audience to the `tagline-options` prompt (`prompts/tagline-options/en.md`), whose `$product` and `$audience` placeholders are filled from the record piped into `prompt send`. It turns the model's JSON into picker tiles: `{ label, description, value }`.

:::nushell { name: "draft-options", tags: [coder] }
let product = ($in.bindings.product | str trim)
let audience = ($in.bindings.audience | str trim)
# prompt send returns a record: the reply's `text` (code fences already
# stripped), the `model` that answered, and token counts.
let reply = ({ product: $product, audience: $audience } | prompt send "tagline-options")

# Conduit's stub model (no API key) echoes the prompt instead of answering.
let stubbed = ($reply.text | str starts-with "[STUB:")
let options = if $stubbed {
    [
        { tagline: $"Built for ($audience | str downcase).", angle: "placeholder (stub model)" }
        { tagline: "Less effort, more done.", angle: "placeholder (stub model)" }
        { tagline: "The one you will keep using.", angle: "placeholder (stub model)" }
        { tagline: "Try it once. You will see.", angle: "placeholder (stub model)" }
    ]
} else {
    let parsed = (try { $reply.text | from json } catch {
        error make { msg: $"the model did not return JSON: ($reply.text | str substring 0..200)" }
    })
    if ($parsed | describe | str starts-with "list") != true or ($parsed | is-empty) {
        error make { msg: "the model did not return a list of options" }
    }
    $parsed
}

let choices = ($options | each {|o|
    { label: ($o.tagline | str trim), description: ($o.angle? | default ""), value: ($o.tagline | str trim) }
})

{
    payload: { choices: $choices }
    signals: {
        model: (if $stubbed { "stub" } else { $reply.model })
        options: ($choices | length)
        input_tokens: $reply.input_tokens
        output_tokens: $reply.output_tokens
    }
}
:::

## Refine: polish the pick

The operator's pick arrives in `$in.bindings.chosen_tagline`. The product and audience bound in the first step are still there too: bindings are visible to every later task in the journey.

:::nushell { name: "polish-pick", tags: [coder] }
let chosen = ($in.bindings.chosen_tagline | str trim)
let reply = ({
    tagline: $chosen
    product: $in.bindings.product
    audience: $in.bindings.audience
} | prompt send "tagline-polish")

let stubbed = ($reply.text | str starts-with "[STUB:")
let polished = if $stubbed {
    $chosen
} else {
    $reply.text | lines | where {|l| ($l | str trim) != "" } | first | str trim | str trim --char '"'
}
if ($polished | is-empty) {
    error make { msg: "the model returned an empty tagline" }
}

{
    payload: { tagline: $polished, original: $chosen }
    signals: {
        model: (if $stubbed { "stub" } else { $reply.model })
        changed: ($polished != $chosen)
        input_tokens: $reply.input_tokens
        output_tokens: $reply.output_tokens
    }
}
:::
