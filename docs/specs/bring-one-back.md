# Spec: Get back one file or one photo

Status: approved
Date: 2026-12-24
Decision: [0022](../decisions/0022-scope-v05.md)

## What it does
Somebody deleted a file or a photo by mistake. From the panel, the administrator sees what is in the
second copy and is not on the server any more, chooses it, and downloads it.

## Rules
- R1 It looks in all the copies at once: nobody has to know the day. Each file appears once, from the
  newest copy that has it, and what went missing last is the first. A long list is seen a part at a
  time, and searched by name, folder, person or date.
- R2 It shows what is gone. Earlier versions, of that and of what is still here, only if they are asked
  for. If the disk of the data is not there, it says so instead of showing everything as gone.
- R3 A file has its name, its folder and whose it is. A photo has only its date and size, because Immich
  keeps them without their names. When it is taken out it is shown before it is downloaded.
- R4 A folder that is gone can be taken whole, as a zip.
- R5 Nothing is written in the folders of the apps, which would not know the file. It is downloaded, and
  the person puts it back with the app.
- R6 It opens what is of others in the house too, so it asks for the passkey again if it was not used in
  the last minutes, and it is written in the log. The list is seen for half an hour after the passkey.
- R7 What was taken out waits on the disk of the system, only for root, for one hour. Only one thing at a
  time, and only if 1 GB stays free after it. For more there is `odiseus copies get`.
- R8 A browser never opens it as a page: it is always a download, and only pictures say what they are.
- R9 It does not stop the apps, and it can be done while the copy runs.

## What the user must know
- The trash of each app is quicker, and is the first place to look.
- The photos in the trash of Immich are still on the server, so they do not appear here.
- The date that is searched is the one the server gave it, in its own time zone.
- A file that was moved or renamed appears as gone from where it was.
- While something is taken out, the panel does nothing else. It is given up after two hours, and the
  search after two hours for each copy.
- Whoever has a user of the server itself can see the name of what is being taken out while it lasts.

## Out of scope
- Putting it back by itself, small pictures in the list, and each person of the family by themselves.

## Acceptance criteria
- [x] R1-R4 Tests: what is found, in which copy, the words, and the folder.
- [x] R6, R8 Tests: without a session, without the passkey, a path outside, and the headers.
- [x] R3, R5 Lab, in a browser at the width of a phone: a file, a folder and a photo that were deleted
  come back identical.
- [x] R7 Lab: it disappears by itself, and a full disk is told.
- [x] R9 Lab: with the copy running.
- [x] R1 Lab: 124 deleted files and a photo of 2019, all reachable, a part at a time and by date.

## Open questions
- None.
