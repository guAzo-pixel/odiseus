# 0016: Where Odiseus keeps things on the server

Date: 2026-12-19

## Decision
Everything Odiseus manages lives under `/srv/odiseus`:

| Path | What |
| --- | --- |
| `/srv/odiseus/data` | The data root: media and downloads (package folder roles are relative to it) |
| `/srv/odiseus/apps/<service>` | Each service's config folder, mode 700 |
| `/srv/odiseus/state` | Odiseus's own state (SQLite) |
| `/srv/odiseus/secrets` | Generated secrets, readable only by root |

The data root can be moved to another disk (for example a large drive mounted
elsewhere) by configuration. It stays a single root so hard links keep working, and
the installer checks the disk is mounted before writing to it.

## Why
- `/srv` is the standard place for data served by the system; `/data` is not standard.
- One top folder makes Odiseus easy to find, back up and remove.
- Close to the layout Marcos already uses on his own server (`/srv/odiseus/stacks`).
- Scales to more disks without changing packages.

## Cost
Users who keep media elsewhere must point the data root at it during install.
