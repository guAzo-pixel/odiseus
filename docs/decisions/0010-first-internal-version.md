# 0010: Scope of the first internal version (v0.1)

Date: 2026-12-19

## Decision
v0.1 is a lab version with one job: install the Multimedia package on one server
and keep it working through restarts, interruptions, updates and restores.

In scope:
- Ubuntu Server 26.04 LTS, amd64, a single host.
- One fixed package (Multimedia), official and versioned. No package import.
- CLI only, run as root on the server. No web panel, no network API, no mobile app.
- Caddy as the single entry point to the apps on the local network.

Out of scope for v0.1: web panel, mobile app, PostgreSQL, third-party catalogs,
local DNS, HTTPS with local names, VPN, presets other than Multimedia,
adopting services that already exist on the host.

## Done means
On a clean Ubuntu VM, Odiseus can:
1. Install the package and leave every app connected and reachable.
2. Survive a reboot.
3. Resume or repair an install that was interrupted halfway.
4. Update one app to a newer pinned version without losing data.
5. Back up and restore the package on a second VM.
6. Stop with a clear explanation when a port is taken or the media disk is missing,
   without writing anything.

## Why
Both independent audits (Claude and Codex, 2026-12-19) found the earlier plan too
wide for the team. The hard part, and the real difference, is keeping connected
apps working over time. Proving that first makes everything else worth building.

## Cost
Nothing a non-technical user can use yet. The web panel waits until the CLI
flow is stable.
