# Odiseus

Home server management tool for Ubuntu Server, written in Rust. Installs connected
packages of self-hosted services (Docker Compose) behind Caddy, with local DNS.

## How we work
- Marcos (project owner) decides product and design. Claude implements; it does not
  make product decisions or merge its own PRs.
- Spec first: every feature starts as a spec in `docs/specs/`, approved by Marcos,
  before any code. Use `docs/specs/TEMPLATE.md`.
- One small PR per step, reviewable in about 15 minutes, with tests.
- Important decisions get a short record in `docs/decisions/`.
- Code, comments, docs, commit messages and CLI text are in English.
  Conversation with Marcos is in Spanish.

## Commands
- Format: `cargo fmt`
- Lint: `cargo clippy --all-targets -- -D warnings`
- Test: `cargo test`
CI runs all three; a PR is not ready until they pass.

## Rules
- Never commit secrets, API keys or passwords.
- Files a user edits by hand (for example compose overrides) must never be
  overwritten by Odiseus.
- Secure by default, but never forced: recommend and insist, let the user decide.
