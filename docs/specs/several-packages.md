# Several packages on one server

- Status: draft. Step 2 of [decision 0020](../decisions/0020-scope-v03.md), which Marcos approved;
  he has not read this text yet.
- Issue: none

## Goal
A server with Multimedia can also get Photos, and the other way round. Each package comes and goes
without touching the apps, settings or data of the other. A service that both use is there once
([decision 0015](../decisions/0015-shared-services.md)).

## Requirements
- R1 **One server, one list of apps.** Whatever the packages are, there is one Compose project, one
  Caddy, one plan and one lock. Repair, check, backup, restore, turning off and on, names and manual
  mode work on all the apps of the server, and none of them asks which package an app came from.
- R2 `state/package/` keeps one file for each installed package. The `package.toml` that v0.1 and
  v0.2 left there, or that comes in one of their backups, is still read. It becomes the file of the
  package that it names the next time that package is written.
- R3 `odiseus install <package>` adds it to what is there. The apps that were running go on running,
  and nothing about them changes unless both packages connect with each other.
- R4 **What two packages share must agree.** The same service needs the same app and image, and the
  same folder role the same folder. If not, nothing is changed, and the message names both packages
  and says what to update first. Two different services with the same name are refused.
- R5 An update belongs to a package. `odiseus update all <package>` compares it with that package
  only, and checks the server with all the others in it. A shared service that is updated is written down in all the packages that have
  it, and an older package installed later never takes it back.
- R6 `odiseus remove <package>` takes away its containers and names, except the services that
  another package uses. **It deletes no data**: the settings and databases of its apps and the
  user's folders stay where they are, and it says where. Installing the package again finds them.
  It does not go on with an update unfinished, and it does not remove the last package.
- R7 Installing or removing that is cut goes on with the same command, and `odiseus install` with
  the installed packages (what the repair button does) never brings back half of one.
- R8 The panel offers the official packages that are not installed, and says which one each app
  belongs to when there is more than one. Removing is done in the terminal.
- R9 The disk checks of an install count what is there: the folder of the data and its disk were
  chosen with the first package, and the next ones use them.
- R10 The first versions of Odiseus (0.1.0) kept no copy of the package. On such a server another
  package is refused until the first one is installed again, or its apps would be taken away.

## What the user must know
- Two packages need more memory. Step 4 checks whether they fit.
- A backup is of the whole server, and restoring it brings all the packages back.
- A package that is installed again with newer versions uses them on the data that was there, without
  the copy that an update makes. The way back is the last backup.
- A backup has the data of the packages that were removed, but not which versions they had.

## Out of scope
- Deleting the data of a package that was removed, two copies of the same app, choosing single apps
  of a package, and removing from the panel.

## Acceptance criteria
- [x] R2 Tests: a folder with the old file, with two packages, and with a file that is not one.
- [x] R4 Tests: the same service in both; another image; another folder; the same name for another
  app.
- [x] R5 Tests: an update of one package with another one there; an update of a shared service.
- [x] R6 Tests: a shared service stays; the last package; one that had just been updated does not come
  back.
- [ ] R6 Lab: with an update unfinished.
- [x] R3, R6, R7 Lab: Multimedia and a second package that shares qBittorrent; a cut in the middle of
  each; removing it and installing it again with its settings still there.
- [x] R1 Lab: a backup with two packages, restored on an empty server.
- [x] R2 Lab: a server made with v0.1.1 gets a second package.
- [ ] R8 Lab, in the browser: the second package from the panel.

## Open questions
- None.
