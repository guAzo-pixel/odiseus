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

## Out of scope
- Limits of memory for each app, the speed of the processor, and how much disk the films need.
  The free space of the disk is looked at already.

## Acceptance criteria
- [x] R1, R2 Tests: the official packages, one by one and together, in machines of 2, 4, 6 and 8 GB.
- [x] R3 Lab: with the memory of a machine of 4 GB, the second package stops and nothing changes.
- [x] R4 The panel at the width of a phone.
- [x] R5 Lab: with both installed and 4 GB, repair, update and restore work.

## Open questions
- None.
