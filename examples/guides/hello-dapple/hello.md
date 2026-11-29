# Hello

This guide asks for your name, runs one Nushell task, and returns a greeting.

:::value-slot { name: "name", kind: "text" }
:::

:::value-slot { name: "greeting", kind: "text" }
:::

:::brief-input { name: "name-input", control: "text", slot: "name" }
:::

:::brief-output { name: "greeting-output", slot: "greeting", source: "computed", source_path: "/greeting", title: "Your greeting" }
:::

:::brief { name: "hello-brief", units: ["name-input", "greeting-output"] }
:::

:::brief-group { name: "hello-group", briefs: ["hello-brief"] }
:::

:::brief-pack { name: "hello-pack", groups: ["hello-group"] }
:::

:::stage { name: "say-hello" }

:::step { name: "greet-step", task: "greet", expose: ["name", "greeting"] }
:::

:::

:::nushell { name: "greet", tags: [coder] }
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
:::
