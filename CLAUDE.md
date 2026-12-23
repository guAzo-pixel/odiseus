# Odiseus

Home server management tool for Ubuntu Server, written in Rust. Installs connected
packages of self-hosted services (Docker Compose) behind Caddy, with local DNS.

## How we work
- Marcos (project owner) decides product and design. Claude implements and does not
  make product decisions. Claude may merge small PRs once CI, the Codex review and the
  lab checks pass; PRs that complete a milestone or change scope wait for Marcos.
- Spec first: every feature starts as a spec in `docs/specs/`, approved by Marcos,
  before any code. Use `docs/specs/TEMPLATE.md`.
- One small PR per step, reviewable in about 15 minutes, with tests.
- Important decisions get a short record in `docs/decisions/`.
- Code, comments, docs, commit messages and CLI text are in English.
  Conversation with Marcos is in Spanish.

- Current target: v0.3 as defined in `docs/decisions/0020-scope-v03.md`. v0.2 waits for two tests
  with Marcos before it is published.
  Work follows `docs/roadmap.md`. Do not build anything listed there as out of scope.
- Before asking for review, run the spec's acceptance checks on the lab VM
  (Ubuntu Server 26.04, reached with `ssh -p 2222 guazo@127.0.0.1` using a key; never type or store passwords).
- Codex reviews PRs that touch installation, data or security:
  `codex exec -m gpt-6-astra -s read-only -C <repo> -o <out.md> -` with the review prompt on stdin.

## Commands
- Format: `cargo fmt`
- Lint: `cargo clippy --all-targets -- -D warnings`
- Test: `cargo test`
- Package check: `cargo run -- package check packages/multimedia`
CI runs all four; a PR is not ready until they pass.
There is no Rust toolchain on the Windows PC: build and test on the lab VM (`~/build/odiseus`).

## Rules
- Never commit secrets, API keys or passwords.
- Files a user edits by hand (for example compose overrides) must never be
  overwritten by Odiseus. Settings Odiseus owns are never changed after an outside
  edit without asking (see decision 0012).
- Secure by default (see decision 0013): pinned images, secrets never in logs,
  only Caddy publishes ports. Recommend and insist on user-level choices like passwords.
