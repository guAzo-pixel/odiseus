# Installer: `odiseus install multimedia`

- Status: implemented (see the lab results in the milestone PR)
- Issue: #7

## Goal
On a freshly installed Ubuntu Server 26.04, one command run as root,
`odiseus install multimedia`, checks the machine, installs what is missing, starts the
seven Multimedia apps, connects them and puts Caddy in front. Running it again, or after
a cut, finishes the job without duplicates (the engine from #6). At the end it prints how
to open each app and the one admin password that opens all of them.

## Requirements

### Preflight (reads only)
- R1: Refuses to run unless it is root, on Ubuntu 26.04 LTS, on amd64.
- R2: Before writing anything, stops with a message saying what is wrong and what to do
  when: a port Caddy will publish is taken (naming the program); the data root is a
  symbolic link, is not a directory, has less than 10 GB free, or, when given with
  `--data-root`, is not itself a mount point; another Odiseus run holds the lock; Docker is
  installed but its Compose plugin is missing or older than 2.20.
- R3: Shows what it will do and asks for confirmation unless `--yes` is given. Only after
  that does it create `/srv/odiseus/state` and take the run lock.

### Everything as operations
- R4: Host steps are operations of a built-in `host` adapter in the same plan and state
  as the apps (#6), each with a check: install Docker (`docker.io`, `docker-compose-v2`
  from Ubuntu, only if missing), create the `odiseus` system user, create the layout of
  decision 0016, write `compose.yaml`, write the Caddy config. Files Odiseus writes are
  fingerprinted; if one changed outside Odiseus, the run stops (decision 0012) until #8
  adds the question. `compose.override.yaml` is created only if it does not exist.
- R5: The data root's device id is stored at first install; a later run on a different
  device (the disk is not mounted) stops before writing.
- R6: Folders are created owned by `odiseus` (app config folders mode 700). Odiseus never
  changes the owner of anything that existed before. Apps run as `odiseus`'s uid and gid
  (linuxserver images through PUID/PGID, Seerr through `user:`), checked in the lab.

### Apps and secrets
- R7: `compose.yaml`: images by digest; one bridge network with internet access for
  metadata and downloads; no published ports except Caddy's; data and media through one
  shared `/data` mount so hard links work; secrets through env files mode 600 in
  `/srv/odiseus/secrets` or the app's own mechanism, never on a command line.
- R8: Each app is started on its own (`<app>.start` operation) after the operations that
  must happen first. qBittorrent's password is written before its first start, so its
  temporary password never reaches a log.
- R9: The real runner implements every adapter operation with what the spike found
  (docs/research/multimedia-wiring.md): HTTP calls from Odiseus to each container's address
  on the bridge network, with time limits; checks that compare owned fields and return the
  four states of #6. Every Docker command also has a time limit and is killed when it runs
  over, so the engine never waits forever.
- R10: **One admin login.** Odiseus generates one admin password (stored as a secret, R15
  of #6) and sets it as the login of Jellyfin, qBittorrent and the three Servarr apps, with
  authentication required for every address (not "disabled for local addresses", since
  through Caddy every visitor looks local). Seerr logs in with the Jellyfin account; Bazarr
  gets its own login with the same password. No app is reachable through Caddy before its
  login is set.

### Caddy
- R11: Caddy is the only container with published ports, on IPv4 only, one port per app
  (Jellyfin 8096, Seerr 5055, Sonarr 8989, Radarr 7878, Prowlarr 9696, Bazarr 6767,
  qBittorrent 8080), over HTTP. Its config is a file Odiseus owns, loaded through Caddy's
  admin API, which listens on localhost inside the Caddy container only. Names and HTTPS
  wait for Marcos's decision. Note shown at the end: these ports are open to the whole
  local network, and Docker's published ports are not filtered by UFW.

### Finish
- R12: Prints each app's address and the admin user and password, on the terminal only
  (not when output is redirected; then it says to run `odiseus password`).
  `odiseus password` shows it again, root only. It recommends keeping it safe rather than
  changing it per app, since Odiseus needs it to keep the apps connected.

## Out of scope
- DNS, HTTPS with names, VPN, web panel, other packages, uninstall, updates (#9),
  backups (#10), asking about changed settings (#8).

## Acceptance criteria
| Requirement | How it is checked |
| --- | --- |
| R1, R2 | Unit tests on the preflight decisions; lab: port 8096 taken, data root on an unmounted disk, a symlink as data root: each stops before writing anything (no `/srv/odiseus`) |
| R3, R4 | Lab: a clean VM (snapshot "PuntoDeRecuperación01") ends with every operation `done`; a second run changes nothing and says so |
| R4, R5 | Lab: editing `compose.yaml` by hand stops the next run naming the file; unplugging the data disk stops it |
| R6 | Lab: owners and modes of every created folder; `ps` shows apps running as `odiseus` |
| R7, R8 | Unit tests on the generated compose; lab: no qBittorrent temporary password in `docker logs` |
| R9 | Unit tests of each adapter's requests and checks against recorded API answers; lab: a test switch stops the run right after each operation in turn, and each rerun ends with no duplicates in any app |
| R10, R11 | Lab, from the Windows PC: every app answers on its port and refuses access without the login; `ss` shows only Caddy's ports published |
| R12 | Lab: the password is printed once; with output redirected it is not; `odiseus password` shows it |
| All | The test movie flows qBittorrent → Radarr → Jellyfin as a hard link; after a reboot everything still works; no secret in the state database |

## Delivery
- PR A: preflight, the `host` adapter (Docker, user, folders, compose file), app starts.
  Lab: apps running as `odiseus` from a clean VM.
- PR B1: qBittorrent and the three Servarr apps (logins, root folders, download clients,
  Prowlarr apps).
- PR B2: Bazarr, Jellyfin, Seerr.
- PR C: Caddy, `install` and `password` commands, the full acceptance run.
Claude merges A, B1 and B2 when their lab checks pass; C completes the milestone and waits
for Marcos.

## Open questions
- None blocking. HTTPS and names stay with Marcos's pending decision; v0.1 uses ports.
