# Files: OpenCloud or Nextcloud

Tested on the lab VM (4 processors, 7 GB of memory) on 2026-12-24, by hand and without Odiseus, with
OpenCloud 9.1.2 and with Nextcloud 35.0.4 with PostgreSQL 17. One run of each, without tuning them.

## Side by side
| | OpenCloud | Nextcloud |
| --- | --- | --- |
| Containers | 1 | 2, and more to make it fast |
| Images on the disk | 253 MB | 2.6 GB |
| Memory after starting | 253 MB | 241 MB |
| Memory after the uploads | 285 MB | 333 MB |
| 1500 small files, 8 at once | 38 s | 782 in 45 s |
| One file of 300 MB | 0.9 s | 0.8 s |
| Database | none | yes |
| Files on the disk | with their names, in folders | with their names, in folders |

The memory is **not** a reason to choose: the figures of 75 and 244 MB that the proposal took from another
test did not come out here. The reasons are one part instead of two or more, no database that has to match
the files, and speed with many small files, which is what a computer sends the first time.

## Copying OpenCloud and bringing it back
A user with 1501 files, one file with three versions, one in the trash, and a folder shared with another user.

| Test | Result |
| --- | --- |
| Files copied with restic while it runs, the rest with tar while it is stopped; all deleted; brought back | 1501 of 1501 identical, and the versions, the trash and the share |
| The same, with the files copied later than the rest: one new, one changed, a folder moved, another deleted | As the files were in their copy. The moved folder accepts new files |
| The files without their hidden attributes | **It recognises none of them.** On the disk they can be read |

## What follows from it
- The two halves can be copied at different times, as Odiseus does with the photos.
- Copies have to keep the attributes: restic does as root, and `tar` only with `--xattrs`.
- The disk of the data has to accept `user.*` attributes. Before installing, that is tried.
- For the first seconds it answers 502 to some requests: ready is when it gives a file, not when it
  answers.

## Not tested here
Its phone and computer apps, thousands of users or files larger than 300 MB, and Nextcloud's copies, because
OpenCloud passed.
