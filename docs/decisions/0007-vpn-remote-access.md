# 0007: Remote access through a VPN

Date: 2026-12-19

## Decision
Access from outside the home goes through a VPN (WireGuard or Tailscale). No router ports are opened.

## Why
- Nothing is exposed to the internet; only trusted devices get in.
- Fits the trusted devices idea.

## Cost
- Every remote device needs the VPN client.
