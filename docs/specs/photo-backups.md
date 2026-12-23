# Backups of large folders

- Status: approved by Marcos on 2026-12-23
- Issue: none yet

## Goal
The user's photos have a second copy on another disk, made every night with only what is new. A
photo deleted by mistake, or all of them, can be brought back.

## Requirements
- R1 The role of a folder in a package says if it cannot be downloaded again: photos cannot, films
  can. A package cannot leave it out.
- R2 Those folders go to a restic repository beside the encrypted files of
  [scheduled-backups](scheduled-backups.md): same disk, and right after them. It runs on its own,
  so that hours of copying hold back neither the panel nor the other commands.
- R3 The user keeps one key for everything. It opens both kinds. The server keeps another one for the
  photos only, stored like its other secrets and never shown in logs or arguments.
- R4 The app's database is saved in the same run and before the files, so that every photo that it
  names is there. The apps stop only for what needs it, not while the photos are copied. After a
  restore, files that the database does not name are reported, not lost in silence.
- R5 A cut leaves the copies before intact, and the next run carries on.
- R6 If the disk is full, missing or not the same one, it fails and says so. It never writes in the
  empty folder below, and never deletes copies to make room.
- R7 Each week a part of the copy is read again and checked, so that all of it is read in three
  months. Damage is shown as a problem in the panel and in `odiseus doctor`.
- R8 The first copy can take hours: the panel shows how much is done, and it can be cut.
- R9 With a single disk, the panel says each time that the photos have no second copy.
- R10 `odiseus restore` brings back everything on a new server. One folder or one photo of a given day
  can also be brought back, beside the present ones and never over them. If the copy is damaged,
  what can be read comes back all the same, apart, with a list of what cannot. The photos come back
  before the apps, from the copy that goes with that backup; without them it stops, unless
  `--without-photos` is given. For one: `odiseus photos`, and `odiseus photos get`.

## Out of scope
- Copies outside home, and films.

## Acceptance criteria
- [ ] R2, R5 Lab: 100 GB in many files; a night with little new; a cut in the middle. Done with
  64,000 files and 8 GB, which is what fits in the lab.
- [ ] R4 Lab: photos arrive during the copy; after restoring, none that the app shows is missing.
- [ ] R6 Lab: disk full, taken away, and changed for another one. Full and taken away are done.
- [ ] R7 Lab: a few bytes changed in the copy are found.
- [x] R10 Lab: the server is wiped and the photos come back with the user's key.
- [ ] R10 A real phone and a real USB disk, with Marcos.

## Answered by Marcos
- The server may keep a key that opens the copies of the photos (0019).
- A deleted photo can be brought back from every day of the last week, one a week for a month, and one
  a month for a year.
- A single disk is allowed, with a warning that stays.
- 4 GB machines have either Multimedia or photos. See the [measures](../research/photo-backup.md).
