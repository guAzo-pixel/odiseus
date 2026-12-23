# Backing up photos: what was tried

Date: 2026-12-23. For step 1 of the v0.3 proposal, which Marcos has not approved yet.

## The problem
Today's backup is one encrypted file with everything in it, made again every night, and the last 7
stay. With 100 GB of photos that is 700 GB and hours of copying, with the apps stopped.

## Options
| Option | For | Against |
| --- | --- | --- |
| [restic](https://restic.net) | Stable and maintained; a public format; copies only what is new; Ubuntu 26.04 has it (0.18.1) | Making a backup needs a key that also opens it, so the server keeps one |
| [rustic_core](https://github.com/rustic-rs/rustic_core) | The same format, as a Rust library | Its README has called it an early stage with an API that changes; for photos, better the proven one |
| One age file for each photo, our own | The server keeps only the half that encrypts, as in 0018 | Our own format, index and cleaning, for the data that hurts most to lose |

## restic in the lab
Virtual machine with 4 processors, 1000 files of 3 MB made of random data, to another virtual disk,
without compression.

| What | Result |
| --- | --- |
| First backup, 2.8 GB | 7.5 s, 139 MB of memory |
| Again with nothing new | 1.1 s, no more space |
| 30 new files | 1.3 s |
| `kill -9` in the middle, then again | Works. A stale lock stays, and `check` refuses until `restic unlock` |
| Restore 4 GB with a second key, the user's | 25 s, all files the same |
| Wrong key | Refused |
| 4 bytes changed in a stored file | A quick `check` does **not** see it. `check --read-data` does. A restore fails with an error, and only the damaged file is wrong |
| Disk full in the middle | Fails and says so. The backup before still opens, and `prune` gives the space back |

These times are of a fast virtual disk. A USB disk will be much slower the first time.

## What follows
- A check that reads the data is needed, a part each week, or damage is found only when restoring.
- `unlock` before each run, under Odiseus's own lock.
- A repository can have two keys: one that the server keeps, and one that only the user has.

## Immich in the lab
Version 4.0.1 with its official Compose file, 260 made-up photos of 4 MB, beside Multimedia.

| What | Result |
| --- | --- |
| Memory of its containers while photos arrive, with smart search | Up to about 3.5 GB; 2.1 GB of that is the machine learning one |
| The same, without smart search | Up to about 1.5 GB |
| Models that smart search downloads | 2.2 GB of disk |
| Database saved with `pg_dump` in the middle of an upload, files copied after it | 224 photos in the database, 260 files |
| All wiped, then restored | The 224 photos are listed and no file is missing |

- **Database first, files after** works without stopping Immich. The photos that arrive in between
  stay as files that Immich does not show: the restore has to say so, or import them.
- The thumbnails were not copied. Immich has to make them again after a restore.
- The restore also put back the `.immich` files that Immich looks for in its folders. Whether it
  starts without them was not tried.
- Multimedia needed up to 1.6 GB in its own 4 GB test. Both together on 4 GB would be very tight even
  without smart search. **8 GB is a fair minimum for both**; 4 GB is for one or the other. This was not
  measured on a 4 GB machine.

## Not tried
- Photos deleted while the copy runs, videos, real photos with faces, and the phone app.
- Hundreds of thousands of small files, a real USB disk, and a disk formatted on Windows.
