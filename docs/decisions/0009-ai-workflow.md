# 0009: Spec-first workflow with AI

Date: 2026-12-19

## Decision
- Kanban board on GitHub Projects with one active milestone.
- Every feature starts as a spec in docs/specs/, approved by Marcos.
- Claude writes the code in small PRs with tests. ChatGPT only researches and reviews.
- Marcos directs, reviews, tests in the lab and merges. Work happens whenever there is time.

## Why
- Written specs keep both AIs and Marcos aligned and survive between sessions.
- Small PRs keep Marcos in control of a codebase he does not write himself.

## Cost
- More writing before coding.
