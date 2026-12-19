# State and steps

- Status: implemented
- Issue: #6

## Goal
Odiseus remembers what it installed and which steps it has done, so an install that
is cut halfway (power cut, reboot, Ctrl+C) can be run again and carry on where it
stopped, without duplicates and without touching what the user changed. This step
builds the engine that runs a package's operations in order. The code that talks to
each app comes with the installer (#7); here it is replaced by a test double.

## Principles
- **The apps are the truth, the state is a memory.** A crash can happen after an
  operation took effect but before Odiseus wrote it down. So every run checks each
  operation again instead of trusting the state blindly (decision 0012).
- **Never create twice.** When Odiseus is not sure whether something it started was
  created, it looks harder before trying again, and never treats "I cannot find what I
  made" as permission to make another.
- **One run at a time.** Two runs at once could create two of everything.
- **Secrets are never regenerated silently.** A new secret while an app still has the
  old one would lock Odiseus out of that app.

## Requirements

### Operations and checks
- R1: **One change per operation.** Each adapter operation makes a single change that can
  be checked on its own. An operation that needs several calls is split (for example
  Seerr's Jellyfin connection becomes "store the server" and "enable the libraries"), so
  a cut between calls leaves one operation done and the next one missing.
- R2: **Identity.** Every resource Odiseus creates carries a marker where the app allows
  it (a fixed name or tag that identifies Odiseus), and once created, its id in the app
  is recorded. A check looks for the resource by recorded id first, then by marker.
  If the state says an operation was done and its resource is gone (deleted or renamed by
  the user), the check answers *changed*, not *missing*: Odiseus never recreates
  something the user removed without asking.
- R3: **Check results.** A check answers *missing*, *correct*, *changed* (with the owned
  field that differs and both values, secrets redacted) or *cannot check* (with the
  reason). *Correct* means every owned field equals the value Odiseus wants now.
  The fingerprint is the normalized owned fields recorded when an operation was done.
  When the current value differs from what Odiseus wants but equals the fingerprint,
  the difference comes from a new Odiseus version, not from the user; that is reported
  as a planned update (applied in #9), and otherwise as *changed*.

### Plan and run
- R4: **Plan.** From a checked package and its adapters, Odiseus builds the list of
  operations in a fixed order: every operation after its dependencies and the `after`
  operations the package includes, ties broken by the order adapters declare them.
  The same package always gives the same plan.
- R5: **Run.** For each operation in the plan:
  1. run its check;
  2. *missing*: record `applying` (with the time) before acting, apply it, then check
     again; record `done` with the resource id and fingerprint only if the check says
     *correct*;
  3. *correct*: record `done` (this adopts work done before an interruption);
  4. *changed*: stop the run and report the operation and field. Never overwrite it.
     Asking the user is a later step; here the run stops;
  5. *cannot check*: retry with a pause until the operation's time limit, then record
     `failed` and stop.
  An operation whose dependencies are not `done` in this run is not attempted.
- R6: **Uncertain results.** If applying fails or times out, the result is uncertain:
  the resource may exist. Odiseus checks again, with pauses, until a settle time passes.
  Only if every check in that window says *missing* may it apply again. The same applies
  on a rerun to an operation found in `applying`.
- R7: **Time limits.** Every check and every apply has a time limit, so a call that never
  answers cannot hang the run. Limits are per operation, with defaults (check 30 s,
  apply 120 s, settle 60 s, cannot-check retries 5 minutes).
- R8: **Resume.** Running the same plan again after a stop at any point repeats the checks
  from the start, applies only what is missing, and ends with exactly one resource per
  operation, the same as a run that was never interrupted.
- R9: **Stopped containers.** An operation marked `needs_stopped` tells the runner to stop
  the app's container before and start it after. The runner (#7) does this; the engine
  passes the flag and treats a failed restart as a failed operation.

### State
- R10: State lives in SQLite at `/srv/odiseus/state/odiseus.db` (decision 0016), in WAL
  mode with full sync. The path can be changed for tests. The schema has a version and
  migrations run in order, under the lock; a newer unknown version stops Odiseus.
- R11: The state records:
  - services on the server (unique name, app, image), independent of packages;
  - packages installed (unique name, version) and which services each uses, with one
    row per pair (decision 0015);
  - operations (unique id): state (`pending`, `applying`, `done`, `failed`), resource id,
    fingerprint, last error (secrets redacted), when it changed;
  - runs: start, end, command, result.
- R12: **Shared services.** A package that names an existing service with the same app
  records a use instead of installing it again. Same name with another app is an error.
  Same app with another image is reported (updates are #9). Recording a service and its
  use is one transaction. Odiseus can list which packages use a service; a service is
  removable only when no package uses it.
- R13: Each state change is one transaction; a crash leaves the last completed change.

### Lock and secrets
- R14: **Lock.** Every command that changes anything takes an exclusive OS lock (`flock`)
  on `/srv/odiseus/state/lock` before doing anything, migrations included. The file is
  never deleted, lives in a directory only root can write, and the descriptor is not
  inherited by child processes. A second run exits at once naming the first run's start
  time. The OS releases the lock if the process dies.
- R15: **Secrets.** One file per secret in `/srv/odiseus/secrets/`, owned by root, file mode
  600 and directory 700. A secret is written to a temporary file created with mode 600,
  flushed to disk, renamed into place and the directory flushed, before it is given to
  any app. Symbolic links are refused. Values come from the OS random generator, are
  generated once, and reading a missing secret is an error, never a regeneration.
  Secret values never appear in logs, errors, the state database or command lines.

## Out of scope
- Real checks and actions on apps, Docker, Compose, Caddy and files (#7). The installer
  adds its host operations (preflight, Compose, Caddy) to the same plan.
- Asking the user about a *changed* operation, manual mode, uninstall, updates (#9).
- A `plan` command; the plan is internal for now.

## Acceptance criteria
With `cargo test`, on temporary folders and a test double that plays the apps and
can fail at any point:
- [x] R1: no adapter operation in the Multimedia package changes more than one thing
      (reviewed in the adapter list; Seerr's Jellyfin connection is split).
- [x] R2: a done operation whose resource the double deletes or renames comes back
      *changed* and is not recreated.
- [x] R3: *changed* reports the field and redacts secrets; a value equal to the old
      fingerprint is reported as a planned update.
- [x] R4: the Multimedia plan is identical across runs, respects every dependency and
      `after`, and `seerr.initialize` comes after both Seerr connections.
- [x] R5, R8: for every operation k, a run cut before, during and after applying k, then
      rerun, ends with all operations `done` and exactly one resource each in the double.
- [x] R6: an apply that creates the resource but reports a timeout does not create a second
      one; a resource that appears only after a delay within the settle time is adopted.
- [x] R7: a check or apply that never returns fails at its limit.
- [x] R10, R13: a new database gets the schema; reopening is a no-op; a newer version is
      refused; a failure inside a change leaves the previous state.
- [x] R12: a second package using qBittorrent adds a use, not a service; same name with
      another app is an error; both packages are listed as users.
- [x] R14: a second process trying to run while the lock is held exits with the message;
      after the first process is killed, a new run gets the lock.
- [x] R15: modes, owner and refusal of symlinks are tested; a crash before the rename
      leaves the old value; a generated secret appears nowhere in the database or output.

## Open questions
- None for Marcos. Technical: `rusqlite` with bundled SQLite, so the binary does not
  depend on the server's SQLite version.
