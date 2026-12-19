# 0013: Security baseline for v0.1

Date: 2026-12-19

## Decision
- Odiseus has no network interface in v0.1: it is only a CLI used on the server.
  Caddy's admin API listens on localhost only.
- Only Caddy publishes ports. App containers live on an internal Docker network
  (published Docker ports skip UFW rules, so publishing fewer is the real protection).
- Secrets (API keys, passwords) are generated per install, stored in files readable
  only by root, never in logs, and passed to apps by the mechanism each app supports.
  Environment variables only where an app offers nothing better.
- Every image is pinned to a tested version (tag and digest).
- Odiseus warns, clearly and every time, when an app has no password set.

## Why
Controlling Docker means controlling the server. With no network interface yet,
the "recommend, don't impose" rule does not have to cover remote administration.

## Open
Before the web panel exists, Marcos decides whether admin login over the network
can be optional. Both audits recommend making it mandatory.
