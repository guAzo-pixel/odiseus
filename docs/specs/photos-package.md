# The Photos package

- Status: draft. Step 3 of [decision 0020](../decisions/0020-scope-v03.md), which Marcos approved;
  he has not read this text yet.
- Issue: none

## Goal
`odiseus install photos`, or the button of the panel, leaves [Immich](https://immich.app) working:
one opens the app on the phone, writes the address and the login of Odiseus, and the photos are
saved at home. The second copy of [photo-backups](photo-backups.md) begins by itself.

## Requirements
- R1 The package has four services: Immich, its database (the PostgreSQL that Immich publishes), its
  cache (Valkey) and its smart search. All of them with pinned images, and only in Odiseus's networks.
  Only Immich has an address, and only Immich reaches its database and its cache.
- R2 The password of the database is made by Odiseus and kept with the other secrets. It never
  appears in the logs, the generated Compose file or the output.
- R3 The first account of Immich is the administrator, with the login that every app has. It is made
  before Immich can be opened through Caddy, so nobody else can take it.
- R4 If somebody made that account by hand, or changed its password, Odiseus does not touch it and
  says so, as with the other apps.
- R5 **The photos are out of reach of the other apps.** The apps of Multimedia have the whole data
  folder, so that moving a film costs nothing. In the place of the photos they see an empty folder.
  Installing Photos beside Multimedia starts those apps again once. It is still so after Photos is
  removed, because the photos stay, and after a backup is restored. An app that was off is made
  again when it is turned on. One that the user runs by hand (manual) stops the installation, which
  says how to go on.
- R6 The photos go to `photos` in the data folder, with their thumbnails. The database is with the
  settings of the apps, in the backup of every night, which is made with it stopped.
- R7 Turning Immich off, on, updating it and restoring it follow the same rules as the other apps.
  Its database, cache and smart search have no button in the panel: they go with it.
- R8 Each person of the family has an account, made in Immich by the administrator. Odiseus says
  where, and does not manage them.
- R9 At the end, the panel and the terminal say how to connect the phone: the app, the address, and
  the login.
- R10 Large files go through Caddy, and an upload that takes long is not cut.
- R11 An update of Immich stops its database too and copies it first, because a new version changes
  it. Going back brings back both.
- R12 What Immich makes again by itself (what it learned to search with, its queues) is in
  `/srv/odiseus/cache`, and in no backup.
- R13 The panel offers the official packages that are not installed (R8 of
  [several-packages](several-packages.md)) and shows how to connect the phone.

## What the user must know
- Until a photo has been brought back from the second copy in a test, nobody should delete anything
  from Google Photos.
- The phone saves the photos when it is at home. From outside comes in the next version.
- If the update of Immich goes back, the photos uploaded meanwhile stay in the folder, but Immich does
  not know them. Odiseus says so.
- With another password in Immich, Odiseus cannot check it, so it does not update it either.
- Without a name with HTTPS it works in the same network with the address and the port.

## Out of scope
- Importing Google Photos, folders of photos that are already on the server, video conversion with a
  graphics card, and access from outside.

## Acceptance criteria
- [x] R1, R2 Tests: the Compose file has only Caddy's ports, and no password.
- [x] R5 Tests: with both packages, no app of Multimedia sees the photos.
- [x] R3, R4 Lab: installed from nothing; the first account made by hand before; the password
  changed after.
- [x] R6, R7 Lab: photos uploaded through Immich's own interface; the server wiped and restored; the
  same photos in Immich, and none missing.
- [ ] R6 Lab: photos that arrive during the copy. After restoring, none that Immich shows is missing,
  and it is known which files it does not show.
- [x] R5 Lab: beside Multimedia, and after removing Photos, no app sees the photos.
- [x] R7, R11 Lab: off, on, repair, and an update from Immich 3.2.0 to 4.0.1.
- [x] R5 Lab: an app that was off when Photos was installed does not see the photos when it is
  turned on; one that runs by hand stops the installation.
- [x] R6 Lab: an override that moves the photos stops their second copy, which says so; the apps are
  saved all the same.
- [ ] R10 Lab: a file of 2 GB through the name with HTTPS.
- [x] R9 With Marcos: a real phone. Five photos, saved from the app, copied and brought back the same.

## Open questions
- None.
