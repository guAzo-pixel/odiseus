# Scheduled and encrypted backups

- Status: draft. It follows decision 0017, which Marcos approved; he has not read this text yet.
- Issue: #30

## Goal
Odiseus makes a backup by itself every night or every week. Only the user can open it. When there
is no recent one, Odiseus says so.

It builds on [backup-and-restore](backup-and-restore.md): what is inside, how the apps are stopped
and how a file is checked do not change.

## Requirements
- R1 **Always encrypted.** Every backup, by itself or by hand, is an [age](https://age-encryption.org)
  file, `odiseus-backup-<date>.tar.age`. Without a key there are no backups. Files of v0.1 can
  still be restored.
- R2 **The key stays outside.** The server makes a key, shows it once, and keeps only the half that
  encrypts. The half that opens is never written on the server, in a log or in a job. The new key
  is used only when the person types its last 6 characters. In the panel, seeing a key needs a
  recent passkey.
- R3 **Checked with nobody's key.** Each file is also encrypted for a second key that lives in
  memory while the file is written. With it the file is read back, opened and
  compared with what was copied, as before.
- R4 **When.** Every night around four, or every week. If the server is off, when it is on again.
  After a failure it waits two hours, because the apps stop each time. If the light goes out in
  the middle, the service starts the apps again when the server is on, and when the disk of the
  films is mounted. No backup is made without that disk, because the apps would start without it.
- R5 **Where.** Another disk that is mounted, or the server's own with a warning. A folder with no
  disk is refused. If later the disk is not there, the backup fails and says so. It never writes in the empty folder below.
- R6 **The last 7 stay.** The oldest go. A backup after which some app does not work is kept apart, at most 3 of
  them, and takes no good one away. A backup is not made when a password that the apps need is missing. Only files that Odiseus wrote there
  and that still have the same size are deleted. After choosing another folder, the ones in the old one are
  the user's.
- R7 **It says so.** The panel and `odiseus doctor` show when the last one failed or is too old:
  3 days if it is every night, 10 if it is every week. Without a schedule, both say it, but it is
  not a problem of the server.
- R8 A backup by itself is a job of the service: one at a time, and the panel shows it.
- R9 `odiseus restore` asks for the key, without showing it, or reads it with `--key-file`. A wrong
  key or a changed file places nothing. A file that should be encrypted and is not is refused, and
  one of v0.1 is accepted after a warning.
- R10 In the panel: prepare, choose where and when, make one now, change the key.

## What the user must know
- If the key is lost, nobody can open the backups.
- After changing the key, the older files still need the key before.
- After a restore, the new server has no key and no schedule: they are chosen again.

## Out of scope
- Sending backups to another place, downloading them from the panel, restoring from the panel, and
  backing up films.

## Acceptance criteria
- [x] R1-R3, R9 Tests: round trip; another key; a changed, cut or foreign file; the key is in no file.
- [x] R4-R7 Tests: when it is due; after a failure; what is deleted; a disk that is not there.
- [x] R2, R10 Lab, in the browser: from no backups to one made, on another disk.
- [x] R4, R8 Lab: the service makes one by itself.
- [x] R5, R7 Lab: the disk is taken away; doctor and the panel say it; it comes back.
- [x] R9 Lab: the server is wiped and comes back from a file and its key.

## Open questions
- Whether to offer downloading a backup from the panel, for who has a single disk (Marcos).
