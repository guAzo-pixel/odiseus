# 0005: SQLite by default, PostgreSQL optional

Date: 2026-12-19
Status: replaced by [0011](0011-sqlite-only.md)

## Decision
Odiseus stores its state in SQLite by default, with PostgreSQL as an option for large installations.

## Why
- SQLite is embedded: nothing extra to install, light on small hardware.
- PostgreSQL covers large installations. Same approach as Gitea and Vaultwarden.

## Cost
- Database code must work with both engines.
