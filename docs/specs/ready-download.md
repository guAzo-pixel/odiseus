# Ready download

- Status: implemented
- Issue: #24

## Goal
Anyone can put Odiseus on a server with one command, without compiling. Repeating the
command updates Odiseus.

## Requirements
- R1 `curl -fsSL https://github.com/guAzo-pixel/odiseus/releases/latest/download/install.sh | sudo sh`
  leaves the program in `/usr/local/bin/odiseus`. It installs no apps and no other packages.
- R2 **The right file or nothing.** The script knows the digest of the program of its own
  release. With another file, a failed download or a script cut halfway, nothing changes.
- R3 Replacing an old version is one rename: there is always a complete program.
- R4 **The official package is inside the program.** `odiseus install multimedia` and
  `odiseus update <app> multimedia` need no other file. A path (`./multimedia`) still means a
  folder.
- R5 GitHub builds the release from a tag of `main`, after the tests, and signs where it was
  built. The tag and the version in `Cargo.toml` must match.

## Out of scope
- Odiseus updating itself, `apt` packages, arm64, and uninstalling.

## Acceptance criteria
- [x] R1 to R3: `scripts/test-install.sh`, also in CI: without root, a changed file, a cut at
  every line, first install and repeated install.
- [x] R4: test, and in the lab: a server installed with only the program.
- [ ] R1, R5 Lab: the published command on a clean Ubuntu Server 26.04.

## Open questions
- None.
