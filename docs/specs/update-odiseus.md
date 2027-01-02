# Update Odiseus from the panel

- Status: draft. Marcos asked for it on 2027-01-02, for v0.9. This text and [the sketch](https://claude.ai/artifact/HTupeJX9Endk3PprbPoiLz) wait for his
  approval, and nothing of it is built yet
- Decision: [0030](../decisions/0030-signed-releases.md)

## Goal
The panel says that there is a new Odiseus, tells what it brings and updates with one button. If the new one does not
work, the one before comes back by itself and nothing is lost. Nobody has to write a command.

## Requirements

### Knowing
- R1 Once a day the server asks GitHub for the small signed file of the latest release (R5). It sends nothing about
  the server, the person or the installed version. What does the asking is the timer that already goes outside
  (`odiseus-care`), never the service of the panel. Without internet it says nothing and tries again later.
- R2 Only a version **higher** than the installed one is offered. Home shows it among its ideas, not as a fault, and
  Settings > Version always says the installed version and when it last looked, with a button to look now.
- R3 Before updating, a page says what it brings in at most five sentences, in the language of the panel. They come in
  the signed file and are shown as text, never as HTML.
- R4 «Not now» hides the idea on Home for seven days, or until another version. Settings keeps it.

### The right file or nothing
- R5 Each release has `odiseus-release.json` and `odiseus-release.json.sig` (Ed25519, over the exact bytes). The file
  says: `product` (always `odiseus`), `version`, `sha256` and `size` of `odiseus-linux-amd64.tar.gz`, `from` (the
  oldest version that can go straight to it) and `news` (`es` and `en`).
- R6 The signature is checked **before** the JSON is read, with the two public keys inside the installed program: the one in use
  and a spare. Then the product, the version and `from`. The address of the program is built from the version, never
  read from the file. Downloads stop at a limit: 64 KiB for the file, and its signed `size` for the program.
- R7 The program is used only if its size and its SHA-256 are the signed ones. Only the entry `odiseus`, a regular
  file, is taken out of it. With any doubt nothing changes, and there is no «continue anyway».

### Changing it
- R8 It refuses before touching anything, and says why, if: an app update is half done, a backup left apps stopped,
  another job is running, or there is no space for the download, the copy and twice the database.
- R9 **Apps are not touched.** Films, photos and the rest go on while Odiseus changes. Only the panel stops, for some
  seconds.
- R10 The order, always the same. The run lock and the lock of `install.sh` are held from 3 to the end:
  1. Download and check (R5 to R7).
  2. Put the new program aside, on the same disk as the installed one, and ask it its version.
  3. Copy to `/var/lib/odiseus/self/before`: the program, the units, the database (with SQLite's own copy, not the file)
     and the JSON files of `/var/lib/odiseus`. Root only, and on disk before going on.
  4. **Try on a copy.** The new program runs `self-check <folder>` on another copy of that data: it opens all of it and
     brings its database up to date there. If it cannot, this ends here and nothing has changed.
  5. Write `trial.json`, on disk. From here until 8, any cut goes back.
  6. Replace the program with one rename, and run its `service install`.
  7. Prove it, for up to 60 seconds: the service answers with the new version, and the panel gives its page.
  8. Delete `trial.json`. **This is the moment when the new one is accepted.**
- R11 **On trial, the new service only looks.** While `trial.json` exists it starts no job, backup or care, and the panel
  lets nobody in: it says that it is updating. So going back never loses something that somebody did meanwhile.
- R12 **The real database does not change before it is accepted.** It is brought up to date the first time that the
  accepted program opens it, which it has already done on the copy.

### Going back
- R13 If 6 or 7 fails, the old program, still in memory, puts back the program, the units and the JSON files, starts
  its service and deletes `trial.json` last. The database was not changed, so it is not replaced.
- R14 **A cut.** Before 5, nothing had changed: what was left is deleted. From 5 on, the saved copy of the **old**
  program goes back, never the new one: with `odiseus-self-back.service`, which runs before the others when the server
  starts, and also if the job is killed. Repeating it after another cut ends the same.
- R15 The panel says that it went back, which version is there, and that nothing was lost. The reason is in words, with
  the detail apart. The button can try again. A version that failed is not offered on Home again, only in Settings.
- R16 Once accepted there is no button to go back: an older program cannot read a newer database. Something wrong is
  mended with a newer version. `before` is kept until the next update, to repair by hand.

### By itself, only if it is asked
- R17 In Settings > Version: **«Tell me»**, as it comes, or **«Do it at night»**. It can be changed at any time.
- R18 At night means from 3 to 5, with the clock right, three days after this server first saw that version, and with no job
  running. The same path as the button. A version that failed is never tried again by itself.
- R19 It updates only Odiseus. The apps still wait for their button. The next day Home says what was done, once.

### The page
- R20 It reuses the jobs of the panel: one at a time, with its steps, and it goes on if the page is closed. While the
  service restarts, the page keeps what it was showing and says that it is normal. It does not say that it failed
  before three minutes without an answer.
  The ship takes in its sail while the new version is tried and changed, and has it up again at the end.
- R21 When it ends the page loads again, with the new files. The sessions live in memory, so one enters again with the
  passkey, and the page says so before beginning.

## What later versions must keep
The program that updates is always the old one, so these cannot change their meaning: the names and the first five fields of
R5, `--version`, `service install`, `self-check <folder>` (ends with 0 only if everything opened), `version` in
`/v1/health`, and `trial.json` stopping the service from working. A test holds each one.

## What the user must know
- v0.8 does not have this: going from it to v0.9 is done once more in the terminal.
- New versions of the apps come inside each Odiseus. After updating it, Home may offer them.

## Out of scope
- Updating Ubuntu or Docker, trial versions, choosing a version, and going back after accepting.
- Notices on the phone of new versions.
- Updating apps by themselves.

## Steps
One PR each, in this order. Each one can be joined without the next, and nothing is seen in the panel before step 7.

1. **The signed file.** `scripts/build-release.sh` writes `odiseus-release.json` with the news of
   `docs/releases/<tag>.news.json`. In `release.yml`, the job `publish` signs it in the environment `release` and checks
   the signature with the public key of the repository before publishing. *Closed when* a missing, too long (five
   sentences of 140 characters) or one-language news file stops the release, and a file signed in the test is accepted
   by `openssl` and by step 2. R5.
2. **Reading it.** New `src/own.rs`: pure functions that take bytes, keys and the installed version, and give the
   release or the reason. `ring` and `sha2` are already there. *Tests:* each key, a changed byte, another product, equal
   and lower version, `-rc`, a `from` too high, too large, a wrong size or digest, and a tar with a link, a `..` path or two
   programs. R2, R5 to R7.
3. **Looking.** `odiseus self look`, called by `name care` once a day, writes `/var/lib/odiseus/self/seen.json` with the first
   time that each version was seen. The address and the keys are parameters in the code. A build for the lab may set others when compiling,
   and the release stops if they are set. *Tests* with a local server: cut, slow, redirected, without internet. R1, R4.
4. **Trying on a copy.** The copy of point 3 and `odiseus self-check <folder>`. *Tests:* a database of each older schema, a newer
   one, a damaged one and a damaged JSON; the original files do not change by a byte. R10 (3, 4), R12.
5. **Changing and going back.** The eight points behind a trait for what touches the system, as `src/update.rs` does,
   and `odiseus self update`. *Tests:* a double that fails, and another that is killed, at each point: it always ends
   with one whole version, and the copies only when they are complete. R8 to R10, R13.
6. **Cuts and the trial.** `odiseus-self-back.service`, `OnFailure=` in the job, the service that only looks while there is
   `trial.json`, and `install.sh`, which refuses while it exists. *Tests:* at start and after a killed job, twice in a row, and no job
   begins while on trial. R11, R14.
7. **The panel.** The order `selfupdate`, without parameters: the version is the one in `seen.json`, checked again. Its
   state, and the screens of the sketch in Spanish and English. *Tests* of the order and the state; in a browser, at
   the width of a computer and of a phone. R2 to R4, R15, R20, R21.
8. **At night.** The choice and its conditions, as a pure function of the clock, what was seen and the jobs. *Tests* of each
   condition. R17 to R19.

Steps 1, 5 and 6 need the independent audit before joining; the rest, a normal review.

## Acceptance criteria
In the lab, with a build that trusts a test key and looks at a local address:
- [ ] The button goes from one version to the next with an app playing a film, which does not stop.
- [ ] One version whose service does not start, one whose panel does not answer and one that cannot open the
  database: the old one is back by itself, and the same devices can enter.
- [ ] The power is cut at points 3, 5, 6 and 7: the server starts with one whole version and the panel works.
- [ ] A file with a changed byte, one signed with another key and an older version: nothing changes.
- [ ] With an app update half done, and without space: it refuses and says what to do.
- [ ] At night: it updates by itself after three days, and not before.
- [ ] `install.sh` still installs and updates.
- [ ] An independent audit.

## Open questions
- None beyond approving this text and the sketch.
