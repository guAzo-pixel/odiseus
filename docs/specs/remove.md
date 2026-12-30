# Removing from the panel

- Status: approved by Marcos on 2026-12-30, screens to be drawn before coding
- Decision: [0027](../decisions/0027-scope-v09.md)

## Goal
From the panel one removes a function that is not used. The rest goes on working and no data is lost. Deleting the
data is another thing, asked for apart.

Today `odiseus remove <package>` does the first part, in the terminal ([several-packages](several-packages.md), R6).

## Requirements

### Removing
- R1 What is removed is what was added: Films and series, Photos, Files, or one function of the catalog. A part of
  Films and series, such as Subtitles, is not removed: it is turned off, as today.
- R2 Before the yes, one screen says in plain words: what goes, what stays because something else uses it, where the
  data stays and how much it takes.
- R3 It is a job of the service, with the same code as the command. A cut goes on where it was.
- R4 The data stays: settings, databases and folders. Adding the function again finds it all as it was.
- R5 The last function can be removed too, also in the terminal. The server stays with its name, its entry, its
  tunnel and its backups, and the panel offers what can be added, as on the first day.
- R6 It asks for the passkey again if the last time is not recent.
- R7 It is not possible with an update unfinished or a backup under way. It says which one, and what to do.
- R8 Who could open that function from outside loses it. If it is added again, nobody has it until it is chosen again.

### Deleting what stayed
- R9 The panel has a list, "Data of what you removed", with each function, its size and since when.
- R10 Deleting is only there, never in the screen of removing. It says what is lost for ever, asks for the passkey and
  for the word BORRAR (or DELETE), as the installer does.
- R11 Before deleting it offers a backup, if there is a disk for it with enough room. If there is not, it says so. A
  backup that fails deletes nothing.
- R12 Only folders that Odiseus made for that function are deleted. If inside there is a mounted disk or a link that goes
  out, nothing is deleted and it says which. A folder that another function uses is not touched.
- R13 The films, the photos, the files and the music are named one by one with their size. None comes ticked.
- R14 Deleting that is cut never leaves the function as if its data were whole: it goes on or says so.
- R15 The copies in the backups are not deleted. The screen says that they are still there, and until when.

## Out of scope
- Removing Odiseus itself, choosing single apps of Films and series, and what Odiseus did not install.

## Acceptance criteria
- [ ] R2, R5, R8 Tests: a shared service, the last function, and the access from outside after adding it again.
- [ ] R12, R14 Tests: a link that goes out, a mounted disk inside, a shared folder, and a cut.
- [ ] R1 to R7 Lab, in the browser: remove Photos with Films and series there, and add it again with its photos.
- [ ] R9 to R13, R15 Lab: delete the data of a function; the others are identical before and after; the last backup brings it back.
- [ ] An independent audit, because it deletes data.

## Open questions
- None.
