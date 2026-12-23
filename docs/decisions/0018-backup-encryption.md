# 0018: Backups are age files, and the server cannot open them

Date: 2026-12-23

## Decision
Backups are encrypted with [age](https://age-encryption.org), through its Rust library. The server
keeps the public half of a key, and the user the private one. New keys are of the kind that
the library recommends, which also resists quantum computers.

This applies what [0017](0017-scope-v02.md) says: always encrypted, with a key that the user keeps
outside the server. Claude chose the format, as 0014 and Marcos' later instructions allow.

## Why
- Who takes the server, or the disk of the backups, cannot read the passwords in them.
- It works at night with nobody there: encrypting needs no secret.
- It is a public format with other programs that open it, so a backup does not depend on Odiseus.

## Cost
- If the key is lost, the backups are lost.
- The library calls itself beta until its version 1.0.
- The `age` of Ubuntu 26.04 is too old for this kind of key: it needs version 1.3 or later.
- The server cannot check an old backup again, only a new one while it writes it.
