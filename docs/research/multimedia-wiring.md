# Multimedia wiring: what each connection needs

Result of the [Multimedia wiring spike](../specs/multimedia-spike.md) (issue #4),
run on 2026-12-19 on the lab VM (Ubuntu Server 26.04.1, 4 vCPU, 7 GB RAM, VirtualBox).
The throwaway script is [`spike/multimedia/wire.sh`](../../spike/multimedia/wire.sh)
with [`compose.yaml`](../../spike/multimedia/compose.yaml).

**Finding:** every connection can be made with no clicks, through each app's
own API, in about 30 seconds from a clean VM. No app needs a UI step. Only the
three Servarr apps accept their API key from an environment variable; every other
secret has to be written to a file or set through an API after the app starts.

## Versions tested

| App | Image |
| --- | --- |
| qBittorrent | `lscr.io/linuxserver/qbittorrent:5.2.4_v2.0.15-ls479` |
| Prowlarr | `lscr.io/linuxserver/prowlarr:2.6.5.5623-ls163` |
| Sonarr | `lscr.io/linuxserver/sonarr:4.0.20.3014-ls326` |
| Radarr | `lscr.io/linuxserver/radarr:6.4.4.10685-ls319` |
| Bazarr | `lscr.io/linuxserver/bazarr:v1.6.2-ls367` |
| Jellyfin | `lscr.io/linuxserver/jellyfin:12.2ubu2604-ls53` |
| Seerr | `ghcr.io/seerr-team/seerr:v3.5.0` |

Memory after setup, idle: about 1.9 GB for the seven apps (Jellyfin 485 MB,
Seerr 410 MB, each Servarr app 200 to 260 MB, qBittorrent 70 MB).

## Steps, in order

Each step says how it is made and how a rerun knows it already happened (R2, R3).

| # | Step | How | Already done when |
| --- | --- | --- | --- |
| 1 | Generate secrets | `openssl rand -hex 16` into `.env`, mode 600 | the variable is in `.env` |
| 2 | Create folders | `config/<app>` and `/data/{torrents,media}/{tv,movies}`, owned by 1000:1000, **before** the first `docker compose up` | always run (idempotent) |
| 3 | Servarr API keys | env `SONARR__AUTH__APIKEY`, `RADARR__AUTH__APIKEY`, `PROWLARR__AUTH__APIKEY` | n/a (read at every start) |
| 4 | qBittorrent password and paths | stop container, append `WebUI\Username` and `WebUI\Password_PBKDF2="@ByteArray(salt:hash)"` (PBKDF2-SHA512, 100000 rounds, 16-byte salt) to `qBittorrent.conf`, set save paths to `/data/torrents`, start | `WebUI\Password_PBKDF2` is in the file |
| 5 | Sonarr and Radarr root folders | `POST /api/v3/rootfolder {"path": ...}` | `GET /api/v3/rootfolder` lists the path |
| 6 | Sonarr and Radarr → qBittorrent | `GET /api/v3/downloadclient/schema`, take `QBittorrent`, set host, port, user, password, category, `POST /api/v3/downloadclient` | a client named `qBittorrent` exists |
| 7 | Prowlarr → Sonarr and Radarr | `GET /api/v1/applications/schema`, take `Sonarr`/`Radarr`, set `prowlarrUrl`, `baseUrl`, `apiKey`, `POST /api/v1/applications` | an application with that name exists |
| 8 | Bazarr → Sonarr and Radarr | read Bazarr's own key from `config/config.yaml` (`auth.apikey`), `POST /api/system/settings` as form fields (`settings-general-use_sonarr`, `settings-sonarr-ip`, `-port`, `-apikey`, same for Radarr) | `GET /api/system/status` reports `sonarr_version` and `radarr_version` |
| 9 | Jellyfin first run | `GET /Startup/User` (must be read first), `POST /Startup/Configuration`, `/Startup/User`, `/Startup/RemoteAccess`, `/Startup/Complete` | `GET /System/Info/Public` has `StartupWizardCompleted: true` |
| 10 | Jellyfin libraries | log in with `POST /Users/AuthenticateByName`, `POST /Library/VirtualFolders?name=&collectionType=` with `PathInfos` | `GET /Library/VirtualFolders` lists the name |
| 11 | Seerr → Jellyfin | first `POST /api/v1/auth/jellyfin` with hostname, port and `serverType: 2` creates the admin and stores the server; then `POST /settings/jellyfin/library/sync` and `PUT /settings/jellyfin/library/{id} {"enabled": true}` | a login with username and password only succeeds |
| 12 | Seerr → Sonarr and Radarr | first quality profile from each app, `POST /api/v1/settings/sonarr` and `/radarr` | `GET /api/v1/settings/<app>` is not empty |
| 13 | Seerr setup done | `POST /api/v1/settings/initialize` | `GET /api/v1/settings/public` has `initialized: true` |

## Pitfalls found

- **Folder ownership.** Docker creates a missing bind folder as root. Seerr runs as
  uid 1000 and crashes in a loop (`EACCES mkdir /app/config/logs`). The installer must
  create every folder first.
- **Building payloads from the schema** (steps 6 and 7) keeps working when an app adds
  or renames fields between versions. Hand-written payloads would break.
- **Seerr's API changed in 3.x.** `GET /settings/jellyfin/library?sync=true` is now
  `POST /settings/jellyfin/library/sync`. Sending the Jellyfin server a second time is
  refused with "hostname already configured", so a rerun must log in without it.
  This is the kind of break the package needs pinned versions and a test for.
- **qBittorrent rewrites its config on stop.** Edit it only with the container stopped.
- **Radarr manual import** with `movieId` fails if the movie folder does not exist yet.
  Not a problem in the normal flow (Radarr grabs and imports by itself), only for tests.
- **Download categories:** Sonarr and Radarr create the `tv` and `movies` categories in
  qBittorrent when their download client is added. Nothing to do.

## Secrets (R5)

| Secret | In logs | In `docker inspect` | In config files |
| --- | --- | --- | --- |
| Sonarr, Radarr API keys | no | yes (env var) | Seerr `settings.json`, Bazarr `config.yaml` |
| Prowlarr API key | no | yes (env var) | no |
| qBittorrent password | no | no | only its hash in `qBittorrent.conf` |
| Jellyfin admin password | no | no | no (Jellyfin stores a hash) |

The Servarr apps do not write an env-injected key to `config.xml`. All config files are
mode 644 owned by the app user, so any local user can read the keys in Seerr and Bazarr
config. The installer should make the config folders 700. `docker inspect` needs root
or the docker group, which is already root-equivalent.

## Acceptance checks

| Check | Result |
| --- | --- |
| Clean VM to "all connected" with no clicks | passed: 30 s after images are pulled |
| Second run changes nothing, no duplicates | passed: every step reports "already there" |
| Every connection works after a reboot | passed: download client tests 200, Prowlarr app tests valid, Bazarr sees both apps, Seerr initialized |
| Test file ends in Jellyfin as a hard link | passed: *Big Buck Bunny* (public domain, archive.org torrent) via qBittorrent, imported by Radarr, same inode (link count 2), listed by Jellyfin |

## What this means for the next steps

- **Package format (#5):** a package is a compose file plus an ordered list of steps,
  each with an action (API call, file edit, env var) and a check. That maps one to one
  to the table above. A generic "env vars only" format would not work.
- **State and steps (#6):** every step already has a cheap check, so "resume after
  interruption" can simply rerun the checks from the start.
- **Ownership (decision 0012):** the things Odiseus owns inside apps are exactly
  steps 5 to 13. Each has a name or path to fingerprint.
- **Open question still for Marcos:** qBittorrent in the core package or as an add-on.
