# What fits in this machine

- Status: approved (decision 0020)
- Issue: none

## Goal
Nobody finds out after installing that the server is too small. Before the yes, Odiseus says if the
apps fit in the memory of this machine, and what to do if they do not.

## Requirements
- R1 Each app has the memory it needs working, measured in the lab. A package needs the sum of its
  apps, and an app that two packages share counts once. The system has its own part.
- R2 With that, a machine of 4 GB has Multimedia or Photos. Both need 8 GB. A machine has a bit less
  than what it was sold with, and that is taken into account. Swap does
  not count.
- R3 If the apps that are here and the new ones do not fit, installing stops before it changes
  anything, and says how much there is, how much is needed, and what can be done.
- R4 The panel says so beside the package, instead of the button to install it.
- R5 What is installed already is never stopped by this: starting, repairing, updating or bringing
  back a backup work as before. Bringing back the photos matters more than being slow.

- R6 A machine of 6 GB has films and photos together, up to what Multimedia and Photos add up to
  without it, only by leaving out the part of the photos that finds faces and things in them
  ([decision 0029](../decisions/0029-photos-without-faces.md)). Apps that fit complete stay complete.
  The installer, the panel and the program of the stick say it before the yes. The app of the photos
  has that search turned off while it lasts, and turned on again when the apps fit complete.
  One who had turned it off keeps it off. A server that already had both complete in 6 GB, by a
  backup brought back, does without it from its next `install`.

## Out of scope
- Limits of memory for each app, the speed of the processor, and how much disk the films need.
  The free space of the disk is looked at already.

## Acceptance criteria
- [x] R1, R2 Tests: the official packages, one by one and together, in machines of 2, 4, 6 and 8 GB.
- [x] R3 Lab: with the memory of a machine of 4 GB, the second package stops and nothing changes.
- [x] R4 The panel at the width of a phone.
- [x] R6 Tests: machines of 4, 6 and 8 GB.
- [x] R6 Lab (in containers, with the memory said by hand): Photos alone is complete; adding
  Multimedia takes the finder away; removing Multimedia brings it back.
- [ ] R6 On a real machine of 6 GB, with many photos arriving while a film plays.
- [x] R5 Lab: with both installed and 4 GB, repair, update and restore work.

## Open questions
- None.
