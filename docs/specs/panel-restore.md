# Bring back a backup from the panel

- Status: approved (decision 0020)
- Issue: none

## Goal
The server broke and there is a new one. With Odiseus and its panel on it, the administrator
connects the disk of the backups, chooses one, writes the key, and the apps, settings, passwords
and photos come back, without a terminal.

## Requirements
- R1 A panel without apps offers it, below the packages. With apps it does not: nothing that is here
  is ever replaced. Neither is anything that a person left among the files of Caddy.
- R2 It finds the backups by itself in the folder `odiseus-backups` of every mounted disk, the newest
  first, with the date, the size, and if there are photos beside it. If there are none, it says what
  to look at.
- R3 It asks where the films and downloads are on this server, and for the key. A text that is not a
  key is refused before anything begins, and a wrong one before anything changes.
- R4 It says first what comes back and what does not, and that the password of the apps is again the
  one of the old server.
- R5 The key goes to the job in a file in memory that only root can read, and that is deleted when it
  is read. It is not in the order, the arguments, the logs or the disk.
- R6 It is the same work as `odiseus restore`, as a job. The photos come first and can take hours,
  with the panel open. At the end the panel does not answer for a moment, as Caddy starts again.
- R7 The name of the server, its certificates and its devices are those of this server and not of
  the old one, so that whoever is in stays in. The token of its name stays too.
- R8 `odiseus restore` also works in a terminal on a server that has only the panel.
- R9 Cut at any moment, doing the same again finishes it. If the panel does not answer, it is done
  from a terminal, and the text before the yes says how. If the files cannot be put in place, the
  panel opens again as it was.
- R10 A login that was left to the user after Odiseus set it does not keep the server closed.

## Out of scope
- Mounting disks, sending a file from the browser, replacing a server that has apps, and bringing
  back a single photo, which `sudo odiseus photos get` does.

## Acceptance criteria
- [x] R2, R3, R5 Tests: what is found, what is refused, and where the key is.
- [x] R7, R8 Tests: only the panel gives way, and its certificates stay.
- [x] R1-R7 Lab, in a browser at the width of a phone: a server with Multimedia and Photos, wiped,
  with a name again, and back from the panel.
- [x] R7, R10 Lab: a backup of a server without a name and with `immich.ready` left to the user.
- [x] R9 Lab: cut while the photos come back, and while the files are put in place.

## Open questions
- None.
