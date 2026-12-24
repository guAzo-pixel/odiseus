# 0014: Working roles and lab testing (extends 0009)

Date: 2026-12-19

## Decision
- **Claude** writes specs and code in small PRs, and runs the acceptance checks of each
  spec on the lab VM over SSH before asking for review. Each PR says in plain Spanish
  what changed, why, and what was checked.
- **Codex** (since 2026-12-24, by decision of Marcos, an Opus agent that did not write the code, and
  never Codex) reviews every PR that touches installation, data or security, as an
  independent reviewer. Its findings go in the PR.
- **Marcos** approves specs, reviews PRs against their acceptance criteria, and merges.
- Tests are the contract: every requirement in a spec maps to a test or a lab check.

## Why
Codex's audit warned that two AIs can agree on the same mistake and that green CI
does not prove an install is safe. Lab checks on a real VM, an independent reviewer
and plain-language PRs reduce that risk. They do not remove it: for releasing to other
people, the project still needs someone who can review the technical side.

## Cost
Slower PRs. Lab checks need the VM running.
