# Photos inside Odiseus

- Status: approved by Marcos on 2026-12-25
- Decision: [0024](../decisions/0024-scope-v07.md)

## Goal
Whoever manages the server sees and looks after their photos in the panel, with its look and without
another password. The app underneath is not named.

## What was tried
On 2026-12-25, in the lab, with Immich 4.0.1 and its public interface. An access limited to six
permissions (read, see, download, upload, delete, count) was enough for everything below, and was refused
the accounts, the settings and other keys. Lists and small pictures took about 10 ms, and an original of
5.5 MB, 36 ms. The same picture uploaded twice is recognized. A deleted one goes to the trash and comes
back. A new one had its small picture in 0.6 s.

## Requirements
The screens are thought first for a computer, and work on a phone too.

### Seeing
- R1: "Photos and files" becomes two sections, **Photos** and **Files**. Until files are done, Files keeps
  what there is today.
- R2: The photos are in a grid, the newest first, under the name of their month. Only what is near the
  screen is asked for, and with 20,000 photos it still moves well on a phone.
- R3: Touching one opens it whole, with its date. One goes to the next and the previous by sliding, with
  the arrows of the keyboard or with buttons. Videos are played there.
- R4: Photos are seen with their own colors, whatever the look of the panel is.

### Doing
- R5: **Upload:** one chooses photos and videos, or drops them on the page, and sees how many are done and which one is on its way.
  It says that the page must stay open. If it is cut, choosing the same ones again uploads only what is
  missing. The original is kept as the phone gives it. At the end it says in which month the new ones are, that is the one when they were taken,
  and goes there with a button, where they have a mark. With more than 60 it only says how they are ordered.
- R6: **Download** gives the original file.
- R7: **Delete** asks once and sends it to the trash, where it stays 30 days. Nothing in the panel deletes
  for ever.
- R8: **Get back** is one place: first what is in the trash, and below it what is only in the backups.
- R9: Several photos can be chosen to download, delete or get back at once.
- R9b: One can see only the videos or only the favorites, and mark photos as favorites or take the mark away,
  one or several. It is the same mark that the app has. (Approved by Marcos on 2026-12-26.)
- R10: If the photos app is off, being updated or does not answer, it says so in plain words and offers to
  turn it on. It never says that there are no photos if it could not look.

### Safety
- R11: The browser only talks to the panel, with the session it already has. It never gets the password nor
  the access key of the app.
- R12: Odiseus makes itself an access with the permissions that the steps already done need, never more than
  those six. It is only in the memory of the service: it is not written on the disk nor in a log. If there
  is none, or the app no longer accepts it, as after bringing back a backup, it makes another one and
  removes the old one.
- R12b: The service gets to use the network only to talk to the apps of this same server, by 127.0.0.1.
- R13: The panel passes on only the requests of this spec, one by one, with their identifiers checked. It
  is not an open door to the app.
- R14: Uploading and deleting need the same proof that the order comes from the panel's page as every other
  action. A photo is served so that it can never run as a page, and is not kept in shared caches.
- R15: Uploads go through without being held whole in memory, and stop before the disk is full.
- R16: The name of a file or a place is written as text, never as page code.

### Whose photos
- R17: They are the photos of whoever manages the server. The family keeps using the app, each with their
  own account, and the panel says so in one line.
- R18: **The bar** (approved by Marcos on 2026-12-26): go to a date, only the videos, only the favorites, the size of the
  photos, choose several, the deleted ones and upload. A photo is made a favorite from its own page or choosing it. The
  size is kept in this browser.

## Steps, one PR each
1. The access, and seeing: R1 to R4, R10 to R14, R16, R17.
2. Uploading and downloading: R5, R6, R15.
3. Deleting and getting back: R7 to R9.

## Out of scope
- Copying the photos of the phone by itself: a web page cannot do it while it is closed.
- Albums, people, places, search, editing, sharing with a link.
- The photos of other accounts.

## Acceptance criteria
- [ ] On a computer, and on an iPhone entering only with the face: see the photos, open one, upload two, download one, delete
  one and get it back, without reading the name of any app.
- [ ] A photo of an iPhone keeps its date, and one in HEIC is seen in every browser.
- [ ] With 20,000 photos made for the test, the page opens in under 2 s in the lab and moves without gaps
  that last.
- [ ] An upload cut in the middle ends well the second time, without repeated photos.
- [ ] Without a session, every address of the photos is refused. With one, an identifier that is not a photo
  is refused too.
- [ ] With the app turned off, the page says it and offers to turn it on.
- [ ] After bringing back a server, the photos are seen without doing anything.
- [ ] An independent audit of steps 1, 2 and 3.

## Open questions
- None for Marcos. To be measured in step 2: whether Safari gives the original in HEIC or a copy in JPEG.
