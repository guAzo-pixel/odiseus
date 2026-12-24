# Spec: Backup of the files

Status: approved
Date: 2026-12-24
Decision: [0022](../decisions/0022-scope-v05.md)

## What it does
The files have the same second copy as the photos, on the same disk and with the same rules: see
[photo-backups](photo-backups.md). This says only what is new.

## Rules
- R1 Whoever makes backups already gets the files in them without doing anything after installing Files.
- R2 A copy keeps the hidden attributes of each file. When the server is lost, what comes back has its
  owners, its earlier versions, its trash and what was shared.
- R3 One folder that is not right (moved away, or its disk not mounted) does not stop the copy of the
  other. It is told as a problem until it is right, and that night does not count as a whole copy.
- R4 When a backup is brought back and one of the folders never had a copy, the others come back, and it
  says which one does not.
- R5 The space is checked before anything is brought back, also with more than one folder.
- R6 `odiseus copies` replaces `odiseus photos`, and `--without-copies` replaces `--without-photos`. The old
  words still work.

## What the user must know
- The first copy after installing Files reads all the photos again. It does not take their space again.
- The copies made before are of the photos alone. The last ones stay for ever, because the copies of
  another set of folders do not replace them.

## Out of scope
- Bringing back one file from the panel, which is the next step.

## Acceptance criteria
- [x] R3-R5 Tests with restic: a folder that is missing or moved, and one that never had a copy.
- [x] R2 Lab: 300 files, 3 versions, one file in the trash and a shared folder. The server is wiped, and
  all of it comes back identical and can be written.
- [x] R1 Lab: a server that copied only its photos gets Files, and the next copy has both.
