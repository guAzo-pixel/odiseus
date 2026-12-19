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

- Current target: v0.1 as defined in `docs/decisions/0010-first-internal-version.md`.
  Work follows `docs/roadmap.md`. Do not build anything listed there as out of scope.
- Before asking for review, run the spec's acceptance checks on the lab VM
  (Ubuntu Server 26.04, reached with `ssh -p 2222 guazo@127.0.0.1` using a key; never type or store passwords).
- Codex reviews PRs that touch installation, data or security:
  `codex exec -m gpt-6-astra -s read-only -C <repo> -o <out.md> -` with the review prompt on stdin.

## Commands
- Format: `cargo fmt`
- Lint: `cargo clippy --all-targets -- -D warnings`
- Test: `cargo test`
CI runs all three; a PR is not ready until they pass.

## Rules
- Never commit secrets, API keys or passwords.
- Files a user edits by hand (for example compose overrides) must never be
  overwritten by Odiseus. Settings Odiseus owns are never changed after an outside
  edit without asking (see decision 0012).
- Secure by default (see decision 0013): pinned images, secrets never in logs,
  only Caddy publishes ports. Recommend and insist on user-level choices like passwords.
