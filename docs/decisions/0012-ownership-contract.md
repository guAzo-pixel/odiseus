# 0012: Who owns each setting

Date: 2026-12-19

## Decision
The promise is: **Odiseus never overwrites your changes without asking.**
It is not "edit anything and keep every automatic feature".

- **Odiseus owns** the generated base files (`compose.yaml`, the Caddy routes) and the
  settings it created inside each app (for example the qBittorrent client it added to Sonarr).
  It records a fingerprint of each one.
- **The user owns** `compose.override.yaml` and anything they create themselves.
  Odiseus never writes those.
- **Drift:** before any change, Odiseus compares what it owns with its fingerprints.
  If something changed outside Odiseus, it stops, shows the difference and asks:
  keep the user's version, apply Odiseus's, or switch the service to manual.
- **Manual mode:** a service the user takes over is left alone. Odiseus still reports
  its health but no longer updates or repairs it.
- **Uninstall** removes containers and Odiseus's files, never media or app data,
  unless the user asks for it explicitly.

## Why
Both audits named this as the first thing to settle: without it, updates either
break user changes or stop working.

## Cost
Fingerprints and drift checks for every owned setting, including settings inside
apps reached through their APIs.
