# Roadmap to v0.1

v0.1 is defined in [decision 0010](decisions/0010-first-internal-version.md).
Each step is a spec in `docs/specs/` and then small PRs. Order matters: each step
uses what the previous one found.

| # | Step | Spec | State |
| --- | --- | --- | --- |
| 1 | Multimedia wiring spike: what each connection needs, tested by hand on the VM | [multimedia-spike](specs/multimedia-spike.md) | Done: [results](research/multimedia-wiring.md) |
| 2 | Package format for one official package, based on the spike | [package-format](specs/package-format.md) | Done |
| 3 | State and steps: SQLite state, recorded steps, resume after interruption | [state-and-steps](specs/state-and-steps.md) | Done |
| 4 | `odiseus install multimedia`: preflight checks, compose, wiring, Caddy | [installer](specs/installer.md) | Done |
| 5 | Drift detection and manual mode ([decision 0012](decisions/0012-ownership-contract.md)) | [drift-and-manual-mode](specs/drift-and-manual-mode.md) | Done |
| 6 | Update one app to a newer pinned version | [update-one-app](specs/update-one-app.md) | Done |
| 7 | Backup and restore on a second VM | [backup-and-restore](specs/backup-and-restore.md) | Done |
| 8 | `odiseus doctor`: why a service does not load | [doctor](specs/doctor.md) | Done |

## Decisions still open (Marcos)
- Local names and HTTPS after v0.1: real domain with DNS validation, plain HTTP at home,
  or Caddy's own certificates with a guided install.
- Remote access after v0.1: Tailscale or WireGuard.
- Whether network admin login can be optional once a web panel exists.
- Who reviews the technical side before releasing to other people.
