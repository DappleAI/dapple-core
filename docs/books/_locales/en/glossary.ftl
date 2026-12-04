# Glossary terms for dapple-prompt documentation
# Language: English (en)

# Core Execution Model
term-task = Task
term-task-def = The smallest unit of work: one Nushell script. It
    reads its inputs from $in.bindings and returns a record with a
    payload (its output) and signals (diagnostics).

term-step = Setup Step
term-step-def = A dynamic sub-interaction within a Stage (one round-trip
    of work plus any operator input) before the user moves on. The
    canonical shape is generate, pick, refine: a task generates
    candidates, the operator picks one, and a later step refines the
    pick. Multi-step stages are the norm.

term-stage = Stage
term-stage-def = A static form or pane the user lands on; advancing to
    the next stage is the real navigation. A Stage holds one or more
    Setup Steps, the sub-interactions that happen on that pane.

term-playbook = Playbook
term-playbook-def = A user-facing orchestration that combines
    Stages into a full flow.

term-playbook-instance = Playbook Instance / Run
term-playbook-instance-def = A single execution of a Playbook.
    The runtime creates one instance per user-triggered execution.

term-journey = Journey
term-journey-def = A product-level story or experience composed of
    one or more Playbooks, UX decisions, branching rules, and
    longer-lived state.

# Briefs & Packs
term-brief = Brief
term-brief-def = A versioned container for UI elements (inputs,
    outputs, markdown) used in debrief interviews.

term-brief-group = BriefGroup
term-brief-group-def = A logical grouping of related Briefs that
    must be completed atomically.

term-brief-pack = Brief Pack
term-brief-pack-def = A package of Playbooks, Briefs, prompts,
    example inputs, and metadata intended for distribution.

term-pack-manifest = Pack Manifest
term-pack-manifest-def = The manifest file (YAML/JSON) at the root
    of a Brief Pack describing playbooks, prompts, examples,
    required binaries, and metadata.

# Artifacts & Files
term-artifact = Artifact
term-artifact-def = Informal name for anything a Task produces: a
    payload, a binding made from it, or an asset. Tasks write no
    output files.

term-payload = Payload
term-payload-def = The output field of the record a Task returns.
    It is passed to the next task in the step and is the source of
    the step's computed outputs.

term-signals = Signals
term-signals-def = The diagnostics field of the record a Task returns:
    counts and flags. Setting unsafe to true vetoes the step.

term-asset = Asset
term-asset-def = A stored file (PDF, HTML page, image, audio),
    referenced by UUID. Tasks create assets with built-in commands
    such as document render.

# Prompts & LLM
term-prompt = Prompt
term-prompt-def = A text template (often with placeholders) sent
    to an LLM to drive extraction, normalization, or content
    generation.

term-prompt-template = Prompt Template
term-prompt-template-def = A reusable prompt file that contains
    placeholders like {{user_text}} or {{input_json}} intended
    for substitution at runtime.

term-conduit = Conduit
term-conduit-def = The runtime bridge that routes prompt templates
    and substituted prompts to a configured LLM provider.

term-overlay = Overlay
term-overlay-def = A per-node configuration using expose and mask, authored on a stage or step and inherited down the stage → step → task cascade, to select value slots, drive completion roll-ups and the operator form, and, when present, filter conduit bindings.

# Authentication
term-pat = Personal Access Token (PAT)
term-pat-def = A user-scoped, hash-stored token for programmatic
    API access. Prefixed with dpl_ for identification.

term-jwt = JWT (JSON Web Token)
term-jwt-def = A self-contained token that encodes claims and can
    be validated without database lookup.

term-service-token = Service Token
term-service-token-def = An Ed25519-signed token for service-to-service
    authentication between internal services.
