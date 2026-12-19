# 0003: Services as Docker Compose files

Date: 2026-12-19

## Decision
Odiseus installs services by generating Docker Compose files and running them.

## Why
- Expert users can read and edit their services by hand.
- Compose is the standard format, so knowledge transfers in both directions.

## Cost
- Depends on the Docker Compose plugin being installed.
- Odiseus must never overwrite user edits, which needs a clear split between generated and user files.
