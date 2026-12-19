# 0008: CLI first, running as a systemd service

Date: 2026-12-19

## Decision
Odiseus starts as a command-line tool, structured so it can later become a service with an API used by the CLI, a web panel and the mobile app. It runs directly on the host as a systemd service, not inside a container.

## Why
- A CLI is the fastest path to something useful.
- Keeping the core separate from the interface avoids a rewrite when the web panel arrives.

## Cost
- Whoever controls Docker is effectively root on the server; that access must never be exposed to the network without authentication.
