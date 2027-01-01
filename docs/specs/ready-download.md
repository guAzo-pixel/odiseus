# Ready download

- Status: implemented
- Issue: #24

## Goal
Anyone can put Odiseus on a server with one command, without compiling. Repeating the
command updates Odiseus.

## Requirements
- R1 `curl -fsSL https://github.com/guAzo-pixel/odiseus/releases/latest/download/install.sh | sudo sh`
  leaves the program in `/usr/local/bin/odiseus`. It installs no apps and no other packages.
  It also starts the service of step 2.
- R2 **The right file or nothing.** The script knows the digest of the program of its own
  release. With another file, a failed download or a script cut halfway, nothing changes.
- R3 Replacing an old version is one rename: there is always a complete program.
- R4 **The official package is inside the program.** `odiseus install multimedia` and
  `odiseus update <app> multimedia` need no other file. A path (`./multimedia`) still means a
  folder.
  An update that was cut is finished, or undone, with the package it began with, even if the
  program was replaced in between.
  For that, a tested image is never removed from the adapters.
- R5 GitHub builds the release from a tag of `main`, after the tests, and signs where it was
  built. The tag and the version in `Cargo.toml` must match. Only the job that publishes can sign, and it runs none of our code or its
  dependencies'. A version such as `1.2.3-rc1` never becomes the latest one.

- R6 **Nothing half done is left behind.** While the installed program says that an app update
  did not finish, or cannot say, the script changes nothing and says how to finish or undo it.
  `ODISEUS_ANYWAY=1` updates anyway.

## Out of scope
- Odiseus updating itself, `apt` packages, arm64, and uninstalling.

- A release that changes two or more apps was refused at first. [Services in the panel](panel-services.md)
  lifted that, with `odiseus update all`.

## Acceptance criteria
- [x] R1 to R3: `scripts/test-install.sh`, also in CI: without root, a changed file, a cut at
  every line, first install and repeated install.
- [x] R4: test, and in the lab: updates killed at the copy and at the switch, then finished and
  undone while giving a newer package.
- [x] R1, R5 Lab: the published command on a clean Ubuntu Server 26.04.

## Open questions
- None.
