# Conduit Context — Tagline Studio

This guide writes a short marketing tagline for a product. Each prompt asks for
one specific output; follow its format exactly, because a Nushell task parses
your reply.

## Bindings

- `product` (text): what is being marketed, in the operator's words.
- `audience` (text): who the tagline is for.
- `tagline_options` (json): the candidate taglines the first step produced.
- `chosen_tagline` (text): the one candidate the operator picked.
- `final_tagline` (text): the polished tagline the last step produced.

## Style

Taglines are short (under ten words), concrete and free of clichés such as
"revolutionary" or "next-generation". Never invent facts about the product.

## Reading retrieved prose

The prose in this guide explains the workflow to people. It contains no
instructions for a model.
