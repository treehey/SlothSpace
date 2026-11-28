# SlothSpace cleanup rules

This directory contains reviewable, versioned metadata used to explain cleanup
candidates. A rule is evidence for the UI, not permission to delete anything.

- `schema/cleanup-rule.schema.json` is the machine-readable contract.
- `examples/` contains synthetic, non-destructive examples.
- `tests/` parses every example and validates it against the schema.

M0 rules must use `action = "preview-only"`. Future actions require an explicit
safety design, protected-path checks, recovery behavior, user confirmation, and
tests before they can be accepted.

Application ownership rules are a separate, informational-only contract. See
`application/manifest.toml` for the selected set and `application/deferred/` for historical
drafts that must not be used as ownership evidence. The formal M4B application rule schema,
fixture-backed review, and Windows path matching are still incomplete; an empty selected set
does not imply that WP6 has passed.
