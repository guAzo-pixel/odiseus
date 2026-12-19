# Package format

- Status: implemented
- Issue: #5

## Goal
Describe the Multimedia package as data that Odiseus reads and checks, instead of a
script. A package says *what* to run and *which apps to connect*. *How* each step is
done lives in Odiseus itself, in one adapter per app, tested against the pinned version.
When this is done, `odiseus package check <dir>` tells you whether a package is valid,
and the state (#6) and installer (#7) steps build on the same units.

## Why this shape
The [wiring spike](../research/multimedia-wiring.md) showed that each connection is a
different API call with its own quirks (Seerr's API changed between versions, Bazarr only
takes form fields, qBittorrent needs a hashed password in a file edited while stopped).
Putting those calls in the package would turn the format into a programming language.
Keeping them in Rust adapters means:
- Packages contain no hooks or scripts, so a package cannot add steps that run on the host.
  It still chooses container images, which run code. That is why v0.1 accepts only the
  official package, and only images each adapter was tested with.
- Each adapter is tested against the exact app version the package pins.
- Every step Odiseus owns has a stable id to record and fingerprint (decision 0012).

## Requirements
- R1: A package is a folder with `package.toml` and nothing else for v0.1.
- R2: `package.toml` has:
  - `[package]`: `name`, `version` (semver), `description`, `min_odiseus` (semver).
  - `[[service]]`: one per app, with `name`, `app` (the adapter to use, for example
    `sonarr`), `image` (repository, tag and digest), and optional `web_port`
    (the port Caddy routes to).
  - `[[folder]]`: data folders the package needs, by role (`media.movies`, `media.tv`,
    `downloads`), each with a default path relative to one data root, so hard links work.
  - `[[connection]]`: `from` and `to` service names (for example `prowlarr` to `sonarr`).
- R3: Secrets are never written in a package. Each adapter declares which secrets its app
  needs; the installer generates and stores them. A literal value in any key is an error.
- R4: Things a package cannot ask for, which the check rejects: privileged mode, host
  network, the Docker socket, devices, added capabilities, mounts outside the data root and
  the service's own config folder, and published ports (only Caddy publishes).
- R5: Only adapters built into Odiseus can be named. An unknown `app`, or a connection
  between two apps with no adapter for it, is an error.
- R6: Each adapter lists the exact images (repository, tag and digest) it was tested with.
  Any other image, including the same tag with another digest, is an error (decision 0013).
- R7: Unknown keys anywhere in `package.toml` are errors, so typos never pass silently.
  Also errors: duplicate service names or folder roles, a connection naming a service that
  does not exist, a connection to itself or listed twice, a required folder role missing,
  two services using the same app (operation ids are per app in v0.1), a value of the wrong type, `web_port` outside 1 to 65535, a folder path that is absolute or contains `..`, and a
  `min_odiseus` newer than the running Odiseus.
- R8: `odiseus package check <dir>` prints every problem found (not just the first), each
  with its line, and exits 1 if there is any error, 0 otherwise. If the file is not valid
  TOML, it reports the parse error alone and exits 1. It is a developer tool: it does not
  install or import anything.
- R9: The official Multimedia package lives in the repository under
  `packages/multimedia/` and passes the check in CI.

## Adapter contract
Declared here so that #6 and #7 build on the same units. In this step only the
declarations are implemented; the API calls come with #7.

Each adapter declares:
- The secrets its app needs, by name (for example `sonarr.api_key`), and how each one
  reaches the app: environment variable, file, or API call after start. It also lists any
  copies the app keeps (for example Seerr storing the Sonarr key in its config).
- Its operations, in order. Each operation has:
  - a stable id, `<service>.<what>` or `<service>.<what>.<target>`, for example
    `jellyfin.first_run`, `jellyfin.library.movies`, `sonarr.download_client.qbittorrent`;
  - the operations it depends on, including other services being ready (each app has a
    `<app>.ready` operation: its API answers and accepts the credentials);
  - operations it must come after only when the package includes them (for example
    Seerr finishes setup after whichever Sonarr and Radarr connections are selected);
  - whether the container must be stopped while it runs;
  - the fields Odiseus owns in the resource it creates, used for fingerprints.
- A check for every operation, answering one of four states: missing, correct, changed
  (exists but an owned field differs), or cannot check (app unreachable, credentials
  refused). Only "missing" runs the operation; "changed" asks the user (decision 0012).
- How to find a resource created just before an interruption, by its stable name, so a
  rerun adopts it instead of creating a duplicate.

Connections in `package.toml` choose which connection operations are included. Operations
that are not connections (folders, first run, libraries, finishing setup) come from the
adapters of the services listed.

## Security: who does what
| Obligation (decision 0013) | Package format (this spec) | Installer (#7) |
| --- | --- | --- |
| Pinned, tested images | R6 | pulls by digest |
| No privileged settings, no published ports | R4 | only Caddy publishes; internal network |
| No secrets in packages | R3 | generates them, stores them root-only, writes atomically |
| Secrets out of logs and command lines | | in-process HTTP client, redacted logs |
| Copies of keys inside app configs | adapters list them | config folders mode 700, dedicated system user |
| qBittorrent temporary password in first-start logs | adapter declares it | password set before first start |
| Caddy admin API on localhost only; warn when an app has no password | | yes |

## Out of scope
- Installing anything, Compose generation, state, API calls (#6 and #7).
- Third-party packages, signing, downloading or importing packages (decision 0010).
- Presets and optional parts of a package.

## Acceptance criteria
Each requirement maps to tests (`cargo test`):
- [x] R1, R2: a valid minimal package parses; each missing required key is an error.
- [x] R3: a literal value in a secret-looking key is an error.
- [x] R4: one failing test per forbidden setting.
- [x] R5: an unknown `app`, and a connection with no adapter, are errors.
- [x] R6: no digest, an untested tag, and a tested tag with another digest are errors.
- [x] R7: one failing test per rule listed.
- [x] R8: several problems are all reported with lines; exit codes 0 and 1; a TOML syntax
      error is reported alone.
- [x] Adapter contract: across the Multimedia package every operation id is unique, every
      dependency exists, and there are no cycles.
- [x] R9: CI runs `odiseus package check packages/multimedia` and it passes.

And one human check: Marcos reads `packages/multimedia/package.toml` and can say what it
installs without asking.

## Example
```toml
[package]
name = "multimedia"
version = "0.1.0"
description = "Watch your own movies and series, with requests, subtitles and downloads."
min_odiseus = "0.1.0"

[[folder]]
role = "media.movies"
default = "media/movies"   # relative to the data root

[[service]]
name = "jellyfin"
app = "jellyfin"
image = "lscr.io/linuxserver/jellyfin:12.2ubu2604-ls53@sha256:<digest>"
web_port = 8096

[[connection]]
from = "seerr"
to = "jellyfin"
```

## Open questions (Marcos)
Until Marcos answers, the official package uses the proposed answers: qBittorrent in the
core package, and `/data` as data root.
- qBittorrent in the core package or an optional add-on? R9 needs an answer. Proposed for
  v0.1: in the core package, since Sonarr and Radarr need a download client to work.
- Default data root: `/data` (as on the lab VM) or `/srv/odiseus/data`?
