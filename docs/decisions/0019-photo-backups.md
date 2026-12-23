# 0019: Photos are backed up with restic

Date: 2026-12-23. Approved by Marcos the same day.

## Decision
Photos go to a [restic](https://restic.net) repository on another disk. Settings and passwords stay
in the age files of [0018](0018-backup-encryption.md).

The server makes the password of the repository and keeps it. A copy of it lies beside the
repository, encrypted for the key that the user keeps outside the server. So one key of the user
opens everything, and the server never needs to see it.

## Why
- It copies only what is new: see the [tests](../research/photo-backup.md).
- It is proven, and a public format that opens without Odiseus.
- Who takes only the backup disk cannot see the photos.

## Cost
- 0018 says that the server cannot open the backups. Here it can. Who controls the server already
  has the photos in it, but could also open older copies, with photos deleted since then, or
  damage the copies while the disk is connected.
- One more program to depend on. It comes from Ubuntu, with its security updates.
- Two kinds of backup to explain. The panel should show them as one.
