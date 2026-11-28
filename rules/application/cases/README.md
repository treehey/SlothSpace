# Selected rule fixtures

Each selected rule requires a `<rule_id>.json` fixture array referenced exactly by the rule's
`fixture_ids`. The rule-engine tests require positive, deceptive negative, boundary and Unicode
cases, and check each expected lexical result. Fixtures must use synthetic, non-private paths.

Passing this automated check does not establish independent review, true application ownership,
Windows filesystem containment or safe cleanup. There are currently no selected rules.
The synthetic contract example remains in `../fixtures/` and is not part of the ruleset.
