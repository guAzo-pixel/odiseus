# Backup and restore

- Status: implemented
- Issue: #10

## Goal
`sudo odiseus backup <folder>` writes one file with everything needed to have the same
apps on another server. `sudo odiseus restore <file>` on a clean Ubuntu brings them back:
same login, same settings, same connections.

## Requirements
- R1 **What is inside.** The config folder of every app and Caddy, `compose.override.yaml`,
  the secrets, the installed `package.toml`, which operations are in manual mode, and what Odiseus
  had made inside the apps.
  **Never media or downloads**: both commands say so, every time.
- R2 **Consistent.** Apps keep databases open, so stop them, copy the folders beside, and
  start again the ones that were running. Build the file afterwards, with the apps running.
  The apps start again even if the copy fails. If Odiseus is killed meanwhile, the next
  `backup`, `install` or `update` starts them first. Discard the copy if any app ran
  meanwhile. Refuse first if an override keeps an app's data, or part of it, in
  another folder.
- R3 **Complete or absent.** The file gets its final name only when it is complete, on disk
  and compared with what was copied. An existing file is never replaced.
- R4 **It holds passwords.** The file is readable only by root. Since
  [scheduled-backups](scheduled-backups.md) it is always encrypted. Warn when the disk cannot keep files private (FAT, exFAT). Warn when it is on the same disk as the apps.
- R5 Refuse to back up while an update is unfinished or before anything is installed.
- R6 **Restore only where there is nothing.** Refuse if this server already has Odiseus apps,
  secrets or state. An existing data folder is fine and is not touched.
- R7 **Check first.** Run the install's preflight. Unpack beside, and verify the format, the
  package and a digest of every path before putting anything in place.
- R11 A media folder other than the default is recorded; restoring asks where it is now.
- R8 Files of the old server's `odiseus` user get this server's user.
- R9 After placing the files, run the normal install with the package in the backup. It
  adopts what is there instead of creating it, and every step is checked. What the user
  had renamed is recognised; about what the user had deleted, it asks. If it is cut, the
  same install continues; if the placing is cut, `restore` starts again.
- R10 Manual operations stay manual. The exception is `host.*`: they describe the old
  server, so Odiseus manages them again. A `compose.yaml` or `caddy.json` edited by hand,
  in manual mode or not, is kept beside as `<name>.from-backup-<date>` and reported.

## Out of scope
- Scheduled backups, keeping only the last few, and encryption: see
  [scheduled-backups](scheduled-backups.md). Remote destinations.
- Backing up media, and restoring one app or over an existing install.

## Acceptance criteria
- [x] R2, R3: tests with a double: the apps start again after a failure anywhere; no file
  with the final name is left by a failed backup.
- [x] R3, R7: tests on real folders: round trip; a changed, cut or foreign file is refused
  and nothing is placed.
- [x] R6, R9: tests: refusal on an existing install; a cut while placing starts again.
- [x] Lab: back up an install with a movie, a tag and an override; restore it on a clean
  Ubuntu with another uid for `odiseus`; log in with the old password; movie, tag and
  connections are there; all steps are in place.
- [x] Lab: kill Odiseus while the apps are stopped; the next command starts them.

## Open questions
- None. Encryption was decided in [0018](../decisions/0018-backup-encryption.md).

Checked in the lab on 2026-12-22 with two VMs. A cut while files are being moved into place
is covered by unit tests only: it lasts milliseconds and no kill in the lab landed on it.
