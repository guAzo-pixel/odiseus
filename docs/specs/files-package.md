# The Files package

- Status: approved with the scope of v0.5 (decision 0022)

## Goal
`odiseus install files`, or the button of the panel, leaves [OpenCloud](https://opencloud.eu) working: one
opens it in the browser, the phone or the computer with the login of Odiseus, and the files are at home.

## Requirements
- R1 One service, OpenCloud, from its production line, with a pinned image, as the odiseus user, without
  privileges, and only in Odiseus's networks. Its updates come with Odiseus, not from inside it.
- R2 The first account is its administrator, `admin`, with the password that every app has. It is made
  before it can be opened through Caddy. After that the password belongs to whoever changes it in
  OpenCloud: Odiseus does not touch it, and nothing stops working for it.
- R3 Its own secrets are made at the first start and kept with its settings, readable only by it. They
  never appear in the logs, the Compose file or the output.
- R4 It needs a name with HTTPS, because its sign-in does not work without it. Without a name nothing is
  installed, and it says how to get one. If the name changes, it follows. By IP and port it sends to the
  name. Inside the server it finds its own name through Caddy, without the router.
- R5 The files go to `files` in the data folder. The other apps see an empty folder there, as with the photos.
  Everything else of it is with the settings of the apps.
- R6 Before installing, the disk of the data is tried: it has to keep hidden attributes. If not, nothing is
  installed and it says which disk. The same before a restore. A folder `files` that has files of somebody
  else is not taken either.
- R7 It is ready when the part that gives the files answers and the login enters, not when its page does.
- R8 Off, on, repair, update and going back follow the same rules as the other apps.
- R9 Large files go through Caddy, and an upload that takes long is not cut.
- R10 What fits in the machine counts it, and the panel offers it like the others.

## What the user must know
- Each person of the family has an account, made in OpenCloud by the administrator.
- The files can be read on the disk with their names, but are not to be changed there.

## Out of scope
- Editing documents in the browser, public links as something that Odiseus offers, and calendars.

## Acceptance criteria
- [x] R1, R3-R6 Tests: the Compose file, no secret in it, no name, and a disk without attributes.
- [x] R2, R7 Lab: installed from nothing; the password changed after.
- [x] R4 Lab: sign-in in a real browser through the name with HTTPS, and with another name after.
- [x] R5 Lab: beside Multimedia, no other app sees the files.
- [x] R8 Lab: off, on, repair, an update and one that goes back.
- [x] R9 Lab: a file of 2 GB through the name, there and back.
- [ ] R10 The panel at the width of a phone.

## Open questions
- None.
