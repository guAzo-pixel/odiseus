# Backups of large folders

- Status: draft. It waits for Marcos to approve v0.3 and decision 0019.
- Issue: none yet

## Goal
The user's photos have a second copy on another disk, made every night with only what is new. A
photo deleted by mistake, or all of them, can be brought back.

## Requirements
- R1 A package says which of its folders cannot be downloaded again. Films are not among them.
- R2 Those folders go to a restic repository beside the encrypted files of
  [scheduled-backups](scheduled-backups.md): same disk, same time, one result for the user.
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
  can also be brought back, beside the present ones and never over them.

## Out of scope
- Copies outside home, and films.

## Acceptance criteria
- [ ] R2, R5 Lab: 100 GB in many files; a night with little new; a cut in the middle.
- [ ] R4 Lab: photos arrive during the copy; after restoring, none that the app shows is missing.
- [ ] R6 Lab: disk full, taken away, and changed for another one.
- [ ] R7 Lab: a few bytes changed in the copy are found.
- [ ] R10 Lab: the server is wiped and the photos come back with the user's key.
- [ ] R10 A real phone and a real USB disk, with Marcos.

## Open questions
- Whether the server may keep a key that opens the copies of the photos (0019).
- How long a deleted photo can be brought back. Proposal: every day of the last week, one a week for
  a month, and one a month for a year.
- Whether a single disk is allowed, with a warning that stays.
- Whether 4 GB machines may have both Multimedia and photos. Proposal: one or the other, and both from
  8 GB. See the [measures](../research/photo-backup.md).
