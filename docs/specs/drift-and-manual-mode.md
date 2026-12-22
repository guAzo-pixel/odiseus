# Drift detection and manual mode

- Status: implemented
- Issue: #8

## Goal
When an owned setting changes outside Odiseus, the user can keep it or explicitly
restore Odiseus's version (decision 0012). Manual mode applies to one operation.

## Requirements
- R1: On `Changed`, `install` shows the operation, field, current and wanted values,
  with secrets redacted before display or storage. File contents are represented by
  fingerprints so user-added secrets are never printed.
- R2: Only with terminal input and output, and without `--yes`, ask for `[k]eep`,
  `[o]verwrite` or `[s]top`. Keep marks the operation `manual`; stop, EOF and
  non-interactive runs stop without overwriting. `--yes` never grants drift consent.
- R3: Manual operations are neither checked nor applied. Continue independent work;
  skip direct and transitive dependents, including included `after` operations.
  Report manual operations and skipped dependents at the end, even after a stop.
  A run with skips must not claim all steps are installed.
- R4: Overwrite re-applies once, then checks the result before recording `done`.
  Support `host.compose_file`, `host.caddy_config` (including reload when running),
  and Sonarr/Radarr download clients (PUT the existing item by recorded id, falling
  back to its unique Odiseus marker). Never POST a replacement for a missing client.
  Other operations say "not supported yet, keep or stop". Failure or interruption
  does not grant consent on the next run. Create or recreate `compose.override.yaml`
  only when it is missing. Never modify an existing override.
- R5: A migration preserves existing records and adds `changed` and `manual` states.
  Register the entire plan as pending before running it. `status` lists recorded
  operations and their last known states, highlighting changed, manual and failed;
  it does not contact apps or claim to report live health.
- R6: `manual <operation-id> on|off` runs under the state lock, refuses unknown ids,
  and preserves resource ids and fingerprints. Repeating on/off is harmless. Off
  restores the previous state; the next install checks again and asks on drift.

- R7: A container, Docker or an app that is merely stopped is not an edit. `install` starts
  it again without asking, and makes a deleted container again. One with another image or
  settings is still drift, running or stopped. Docker is started, never reinstalled.

## Out of scope
- Service-wide switches, live health checks, updates (#9), and additional overwrite
  implementations. Planned updates still stop.

## Acceptance criteria
- [ ] R1-R3: Engine double: keep, stop, redaction, repeated manual runs, independent
  work and transitive skips; terminal/`--yes` policy and CLI parsing tests.
- [ ] R4: Engine double: overwrite checks afterwards, preserves identity, and handles
  failure, timeout and interruption without automatic retries; unsupported refusal.
  HTTP fixture: download client overwrite uses PUT with the existing id.
- [ ] R5-R6: Migrate a populated v1 DB without data loss; toggle manual on/off,
  reopen, and verify identity, previous state and status labels.
- [ ] Lab: edit compose and Caddy files and a Sonarr download client; exercise all
  three choices, rerun with `--yes` and redirected input/output, inspect `status`,
  and verify no duplicates, changed override file, or secrets in output/state.

## Open questions
- None blocking; Rust checks and lab acceptance remain to be run on Linux.
