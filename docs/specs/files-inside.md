# Files inside Odiseus

- Status: approved by Marcos on 2026-12-25
- Decision: [0024](../decisions/0024-scope-v07.md)

## Goal
Whoever manages the server keeps their documents in the panel, in folders, with its look and without
another password. The app underneath is not named.

## What was tried
On 2026-12-25, in the lab, with OpenCloud 9.1.2 and its public interface, in a folder made for the test.
- Entering as its own page does, and making an access of its own that ends by itself and can be removed:
  0.7 s in all.
- Making a folder, uploading, listing (10 ms), moving, renaming, deleting, seeing the trash and getting
  back from it.
- **An upload with a name that exists replaces what was there,** even when asked not to. Moving does refuse.
  So the panel uploads with a name of its own and then moves it to its place.
- **This access cannot be limited** to the files, as the one of the photos is: it can do all that the
  administrator can. The panel has to be the limit.
- The trash of the app is not emptied by itself.

## Requirements
The screens are thought first for a computer, and work on a phone too.

### Seeing
- R1: (Look approved by Marcos on 2026-12-25.) The section Files opens with the names of the first folders, in
  large. Inside one, each name is larger the more it takes, from A to Z, with a drawing of its own for each of
  the twelve kinds of file. The end of the name (`.pdf`, `.exe`) goes beside it, small and dim, and always whole:
  without it a program could pass for a document. The order can be changed. Above, the path, and each part of it takes there. Back in
  the browser goes to the folder before.
- R1b: One button changes it all to **a list like the one of any file manager**: name, kind, size and date, and
  touching the title of a column orders by it, and again the other way. Folders go first. The browser remembers
  the last way chosen. What can be done is the same in both, also with the keyboard.
- R2: Pictures, videos, sound and PDF open whole in the panel. Anything else is downloaded. On a phone, which
  shows only the first sheet inside a page, a PDF opens in another tab.
- R3: A folder with 5,000 files opens in under 2 s in the lab, and moves well.
- R4: One can search by name in all the folders. The search takes the whole screen, and says where each one is.

### Doing
- R5: **Upload** files or whole folders, choosing them or dropping them on the page, with the same screen as
  the photos: how many are done, stop, and go on after a cut.
- R6: **Nothing is replaced without a word.** If the name exists, both are kept and the new one gets a
  number: "Letter (2).pdf". If they are the same, it is not uploaded again.
- R7: **Download** a file, or a folder or several as one zip. Up to 100 are chosen for one zip, or the whole
  folder: they go in the address with which the app is asked, which has a limit.
- R8: **Make a folder, rename, move.** Moving is done with a list of the folders, and by dragging on a
  computer.
- R9: **Delete** asks once and sends to the trash, with Undo. It stays there 30 days, as the photos, and then
  the server empties it at night. No button of the panel deletes for ever.
- R10: **Get back** is one page: the trash, as things that sink in the sea, deeper the fewer days they have
  left, and below a link to look in the backups. In Classic it is a list. What comes back goes to where it was. If something else has its name now, both are kept.
- R11: If the files are off or do not answer, it says so and offers to turn them on. It never says that a
  folder is empty if it could not look.

### Safety
- R12: The rules of the photos hold here: the browser only talks to the panel, the access is only in the
  memory of the service, the panel passes on only what this spec needs, uploads are never whole in memory
  and stop before the disk is full.
- R13: The access lasts one hour and is made again while it is used. It is removed when the service stops,
  and ends by itself if that fails.
- R14: The browser never sends a path, only the last part of an id. The panel looks for it always inside the
  files of whoever manages the server. New names are checked: no "..", no hidden control characters. Nothing gives a way to the accounts or the settings of the app.
- R15: What is opened in the panel can never run as a page of it. A web page or a drawing that somebody
  uploaded is only downloaded.

### Whose files
- R16: They are those of whoever manages the server. The family uses the app, each with their own account,
  and the panel says so in one line.

## Steps, one PR each
1. The access, the folders, opening and downloading: R1 to R3, R7, R11 to R16.
2. Uploading, making folders, renaming and moving: R5, R6, R8.
3. Deleting, getting back, the trash that empties itself, and the search: R4, R9, R10.

## Out of scope
- Writing documents in the page.
- Sharing with a link, and the folders shared between people.
- Earlier versions of a file, which are still in the search of the backups.
- Copying a folder of the computer by itself: that is the app of the computer.

## Known limits
- Odiseus gives names one at a time, but it does not see what the app itself does at that very moment. If the
  same name is given there and here in the same instant, the app can keep only one.
- A name with an accent can be written in two ways that look the same. They are two names.
- An upload that is cut leaves its bytes in a folder of the app that nobody sees. They are cleaned after a day.
- The trash is all the one of whoever manages the server: also what was deleted with the app goes after 30 days.
- After bringing back an old backup, the trash that comes with it may have more than 30 days already.
- If the clock of the server was behind when something was deleted, it can go away before its 30 days.
- What comes back from a backup has the date of the day when it came back.
- The search finds what the app has already read: something new can take some seconds.
- From a backup, a file goes back to its place. A folder is downloaded as a zip.

## Acceptance criteria
- [ ] On a computer, somebody who does not know the app makes a folder, uploads two documents, opens one, moves
  the other, deletes it and gets it back.
- [ ] Two different files with the same name: both are there at the end, also with two uploads at once.
- [ ] An upload cut in the middle leaves nothing half done in the folders.
- [ ] Names with accents, spaces, quotes, `#`, `%`, `<b>` and an emoji go up, move and come down as they were.
- [ ] A path outside, with a session, is refused. Without a session, everything is.
- [ ] An HTML file and an SVG with code in them do nothing when they are opened.
- [ ] What was deleted 31 days ago is gone, and what was deleted 29 days ago is not.
- [ ] The list orders by each column, both ways, and is still a list after closing the browser.
- [ ] An independent audit of each step.

## Decided by Marcos on 2026-12-25
- R6: keep both when the name exists, and not ask each time.
- R9: empty the trash after 30 days. Kept until somebody empties it, it would fill
  the disk.
- R17: **The bar** (approved by Marcos on 2026-12-26): a lens to search, the order, list or large, and "More", which opens a
  list with what is added here and what is done with this folder.
