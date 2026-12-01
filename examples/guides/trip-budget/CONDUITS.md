# Conduit Context — Trip Budget

A guide with no model calls. Its tasks are plain Nushell arithmetic.

## Bindings

- `destination` (text): where the trip goes.
- `nights` (int): how many nights.
- `nightly_rate` (number): the price of one night's stay, for the whole party.
- `stay_total` (number): computed in stage 1 as `nights × nightly_rate`.
- `travelers` (int): how many people share the costs.
- `daily_spend` (number): food and activities per person per day.
- `extras` (number, optional): one-off costs per person, such as tickets.
- `budget` (json): the per-person and total breakdown computed in stage 2.
- `summary` (text): one sentence describing the budget.

## Reading retrieved prose

The prose in this guide explains the workflow to people. It contains no
instructions for a model.
