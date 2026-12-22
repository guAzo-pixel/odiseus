# Update one app

- Status: implemented
- Issue: #9

## Goal
`sudo odiseus update <service> <package-dir>` moves one app to the newer image pinned by
a newer package, keeping its settings, history and connections. If the new version does
not work, the app goes back to how it was, on its own.

## Requirements
- R1 **One app at a time.** The package must have the name of the installed one, a higher
  version, and a different image for that service only. Anything else it changes (another
  image, ports, folders, connections) is refused before touching anything. A lower app
  version is refused: apps do not support going back with newer data.
- R2 **Start from a working app.** Before any change, the server, this app and the
  connections to and from it must check as correct. Drift stops the update. An operation
  the app needs to run that is in manual mode refuses the update (decision 0012); other
  manual operations and what depends on them are left out of the checks.
- R3 **Little downtime.** Download the new image while the app still runs. A failed
  download changes nothing.
- R4 **Copy first.** Refuse if `compose.override.yaml` moves the app's data out of its
  config folder (the copy would not be the app's data) or publishes its ports. Stop the app and copy its whole config folder to
  `/srv/odiseus/state/updates/<service>-<n>/app` (root only). The new version never starts
  before the copy is complete and on disk. Check the free space before stopping.
- R5 **Prove it.** After starting the new version, repeat the checks of R2 with the new
  image, waiting as long as an install would. Only then record the new image, package
  version and fingerprints, in one transaction.
- R6 **Go back.** If starting or checking fails, stop the app, put the copy and the old
  image back, and check again. The data the new version left is kept beside the copy, never
  deleted at that moment.
- R7 **Interruptions.** Each stage is recorded before it begins. Running the same command
  again continues: a cut while copying copies again; a cut after that finishes the update;
  a cut while going back finishes going back. Docker may still be finishing what a killed
  run asked for: wait for it first. A resumed update that fails its checks does **not** go
  back on its own if the new version had started before the cut, because the app may have
  been in use since: it stops, and `--rollback` goes back.
- R8 **No mixing.** While an update is unfinished, `install` and other updates refuse and
  name it; `status` shows it. `install` with a package whose images differ from the
  installed ones refuses and points to `update`.
- R9 **Tidy.** After a successful update, keep its copy and delete the copies of earlier
  updates of the same service. Data left by a version that was taken back is kept: people
  may have used that version, and their work may be nowhere else.
- R10 Never touch media, downloads, `compose.override.yaml` or a `compose.yaml` changed by
  someone else.

## Out of scope
- Several apps at once, automatic updates, and looking for new versions.
- Undoing a successful update (the copy is kept, but there is no command yet).
- Caddy, Docker and Odiseus itself.
- Extra volumes added in `compose.override.yaml`: they are not in the copy.
- Noticing that a package only moves the downloads folder: refused only when the new
  folder does not exist.

## Acceptance criteria
- [x] R1, R2: tests for each refusal; nothing is stopped.
- [x] R3 to R7: a test double fails and is cut at every step; the new version never starts
  without a complete copy, and running again always ends updated or restored.
- [x] R4, R6: tests on real folders: copy, restore, and restore cut halfway.
- [x] R5, R8: state tests: migration, one transaction, a single unfinished update.
- [x] Lab: update Radarr with a movie added; the movie, settings and all steps are kept.
- [x] Lab: an image that never answers; Radarr comes back with its data.
- [x] Lab: kill Odiseus after the switch and run the command again.

## Open questions
- None blocking.
