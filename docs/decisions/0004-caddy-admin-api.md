# 0004: Caddy configured through its admin API

Date: 2026-12-19

## Decision
Caddy is the reverse proxy, configured by Odiseus through Caddy's admin API instead of a generated Caddyfile.

## Why
- Routes change at runtime without rewriting files or restarting.
- Scales better as the number of services grows.

## Cost
- More complex than writing a Caddyfile.
- The admin API must never be reachable from outside the server.
