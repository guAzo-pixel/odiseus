# Multimedia wiring spike

- Status: implemented
- Issue: #4

## Goal
Find out, on the lab VM, exactly what it takes to leave the Multimedia apps
installed and connected to each other, step by step and through which API.
The result is a written recipe and a throwaway script, not product code.
It decides how the real installer and the package format are designed.

## Requirements
- R1: Run Jellyfin, Seerr (formerly Jellyseerr), Sonarr, Radarr, Prowlarr, Bazarr and qBittorrent
  with Docker Compose on the lab VM, every image pinned to a version.
- R2: For every connection the package needs, record how it is made: environment
  variable, config file, or HTTP API call (endpoint and body), and how to read
  the API key it needs. Connections:
  - Prowlarr → Sonarr and Radarr (app sync)
  - Sonarr and Radarr → qBittorrent (download client)
  - Bazarr → Sonarr and Radarr
  - Seerr → Jellyfin, Sonarr and Radarr
  - Jellyfin libraries → the media folders
- R3: For every step, record how to check it already happened, so running it twice
  does not create duplicates.
- R4: Use one shared `/data` layout (downloads and media on the same filesystem)
  so hard links work instead of copies.
- R5: Record which settings an app overwrites on restart and which secrets end up
  in logs or `docker inspect`.

## Out of scope
- Rust code, the package format, Caddy, DNS, HTTPS, VPN.
- Indexers and real downloads: only a legal test file.

## Acceptance criteria
Checked on the Ubuntu Server VM:
- [x] A throwaway script brings a clean VM to "all apps connected" with no manual clicks.
- [x] Running the script a second time changes nothing and creates no duplicates.
- [x] After a reboot, every connection still works.
- [x] (Tested through Radarr, see research doc.) A legal test file added to qBittorrent through Sonarr ends up in the Jellyfin library
      as a hard link (same inode), not a copy.
- [x] `docs/research/multimedia-wiring.md` lists every step from R2, R3 and R5.

## Open questions
- Should qBittorrent be part of the core package, or a separate optional "downloads"
  add-on? (Claude's audit flagged the piracy image for sponsors.) The spike installs it
  either way.
