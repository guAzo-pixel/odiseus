# Installing with a USB stick

- Status: approved by Marcos on 2026-12-27
- Decision: [0025](../decisions/0025-scope-v08.md)

## Goal
Prepare a USB stick with a program of ours, start another computer with it, old or modern, and be guided until the
first photo is seen from the phone. The installer looks at the computer, explains what it finds in plain words,
and recommends. No order is written at any moment.

Marcos accepted the design on 2026-12-27: [the sketch](https://claude.ai/artifact/YMv7shAnDX1TSEox5Uaggu) is the
reference for the screens and their words, in Spanish and English. Where it and a rule of this spec differ, the
rule wins.

## Requirements

### The stick
- R1 One image, under 1 GB, published on GitHub with its SHA-256. It carries a small system of ours,
  made with Debian, and the Odiseus of that version. Nothing on it is secret or different for each person.
- R2 It does not carry Ubuntu: it downloads the official image of Ubuntu Server from Canonical during the
  installation. So it needs the cable and internet, as the apps already do.
- R3 It starts on computers with UEFI, with Secure Boot on, and on older ones without UEFI. It is for old computers
  and for modern ones that will only be a server. If one hides its disks (Intel's RAID mode) or its network
  card is not known, it says so and how to solve it, and changes nothing.

### The program for Windows
It prepares the stick on the computer one already uses. It asks for two things: the language and the stick.
- P1 For Windows 10 and 11 of 64 bits. One small file that is not installed. It asks for the administrator's
  permission, because Windows needs it to write a whole stick.
- P2 **It never shows the disks inside the computer, and cannot write on them.** It asks to plug the stick in, and
  offers only what Windows gives as removable and by USB. An external hard disk is not offered either,
  nor the disk of the Windows that is running, wherever it is.
- P3 It says the maker, the size and how many files the stick has, and that they will be erased, and asks. If the files cannot
  be counted, it says so, never zero. One that is too
  small is not offered, and it says why.
- P4 It downloads the image of its own version from GitHub and checks it against the SHA-256 the program itself
  carries. **The stick is not touched until that is right.**
- P5 Right before writing, it checks that the stick is still the same one: serial, size and place. If not, it stops.
  It closes and locks everything the stick has, and checks and writes without letting it go; if it cannot, it stops. The
  SHA-256 is calculated again on what is being written, and what is read back at the end has to give the same.
- P6 The language is kept on the stick.
- P7 At the end it asks where Odiseus will live. In another computer: which key to press, by maker. In this same
  one: it says that this Windows will be erased with everything in it, asks for a copy first, and only then
  restarts through Windows's own menu. It never forces a program
  to close. If Windows is encrypted, it asks to save the recovery key first. It asks to unplug the disk with the copy. It
  erases no disk itself: the stick asks for that, with all its rules.
- P8 It sends nothing about the person or the computer, and leaves nothing running when it is closed.
- P9 For now it is published without a signature, so Windows shows its warning. The page of the download explains what
  the warning means and how to go on, gives the SHA-256, and says to download it only from there. It never asks
  to turn off any protection of Windows. We ask for the free signature for open projects (SignPath).
- P10 On a Mac there is no program of ours: a guide with a free one (balenaEtcher) and the same image. There the
  language is chosen when the other computer starts.

### An installer that guides
- R4 **Each screen has one question or one piece of news**, says why it matters, and what Odiseus recommends. No
  technical words: "the disk is fast", not "SSD". It starts in the language of the stick, Spanish or English, and
  asks only whether to go on in it.
- R5 Before asking about disks it looks at the computer and says it: how much memory, whether the processor is
  too old for finding faces in the photos (x86-64-v2), the cable, and internet. If something stops the
  installation, it says what is missing and how to get it, and lets one look again.
- R6 It says what the computer can do, with the rule the panel already uses
  ([what-fits](what-fits.md)): with 4 GB, Files and one of Films or Photos; with 8 GB, all three. With less than
  4 GB it does not go on. What to keep is chosen on the phone, at the end (R31).
- R7 It never says what it does not know. If something cannot be read, it says "I cannot tell". It does not
  give the age of the computer, which is not reliable, nor names of files.

### The disk (what matters most)
- R8 **Looking at the disks never changes them.** They are not mounted; everything is only read. From the start every
  disk is set read-only in the system, and nothing is assembled, activated, resumed, repaired or used as swap. Only
  the chosen one is opened for writing, when it is going to be erased.
- R9 For each disk: maker, size, inside or by USB, fast or slow, its health if it tells, whether it has Windows
  or Linux, and about how much is in use. An encrypted one says so, and that its content cannot be known. One
  with nothing visible says "I see nothing in it", not "empty". If Windows was left asleep or not closed well, the
  space in use is "at least". One that belongs to a group of disks (RAID, LVM, ZFS, Storage Spaces) says so, and
  cannot be chosen: erasing it could lose what is on the others.
- R10 It suggests one, with the reason: inside the computer, healthy, of 32 GB or more, blank, and fast if there are
  two. **Blank has to be proved**: no mark of any kind (partitions, a filesystem without them, encryption, a group), no
  error when reading, and only zeros at its start, its end and in samples across it. If not, it says "I cannot
  tell". A disk with something in it, or that cannot be read, is never suggested, even if it is the only one: it
  says what it has, and to stop and copy it first. If two are as good, it explains the difference and suggests none. It
  advises against disks by USB and those that warn of failure, and says why.
- R11 **What it recommends comes already chosen, and that erases nothing.** Only a disk that R10 can recommend, and never one
  where it sees something, one it cannot read, or one that warns of failure. If there is none, none comes chosen. To erase,
  two things are always needed: pressing the button of that disk, and writing `ERASE` (`BORRAR` in Spanish)
  on another screen, that says which disk it is and what it has. That box starts empty, keys pressed before a screen appears do not count, Enter alone does nothing
  there, any other word neither, and one can go back.
- R12 The stick is never in the list. A disk without a serial number, or two with the same one, are shown but
  cannot be chosen, with an explanation: they could be confused. A filler number (all zeros) counts as none. If it
  cannot tell which one is the stick, no disk can be chosen.
- R13 **The disk is erased only when Ubuntu is already downloaded** and Canonical's signature is right. If internet
  fails before, or the question is left alone, nothing has changed. The download is kept in memory, never on a disk, and what
  is written is that same copy.
- R14 Right before erasing, serial, size and place are read again and have to be the same. The disk is followed by its
  serial, never by its position (`sda`), which changes from one start to the next. Place is the connector. Its start
  and its end are also compared with what was read before. If any disk is connected or taken out after choosing, the
  choice is cancelled.
- R15 Only that disk is written, and the files to start of the others are not touched either. If something fails afterwards, such as internet while the drivers come, it
  says that the disk is already erased, and starting again from the stick repeats the installation.

### The installed server
- R16 Ubuntu Server 26.04 with the drivers for real computers, its security updates on, and the Odiseus of the
  stick. The SSH that the official image brings is taken out, and there is no password of Linux from the
  factory: nobody can enter through the network.
- R17 The network, the name of the machine and the clock are set by Odiseus, not by the first-start service of the
  cloud images (cloud-init), which is turned off so that nothing on the network can give it orders.
- R18 When it ends, it says to take the stick out and restarts. If the stick stays in, it does not install again
  by itself: it says that this disk already has Odiseus, and asks everything from the beginning.
- R19 Starting the stick again on a server with Odiseus warns that its photos and files would be lost.
- R20 The screens are drawn, like the panel, and work with a mouse or only with the keyboard, on any monitor and without
  a graphics card. If the computer cannot keep up, they stay still.
- R20b If they cannot be drawn, the same questions come in letters, 80 by 25 and 16 colours, with the same rules. That needs
  our own console font of 256 signs, made from Terminus: the ones Debian brings lack `▀`, `▄` and `▪`, and without
  them the QR code cannot be read.
- R20c Only the stick is drawn. The screen of the installed server stays in letters: it is always on, a browser there would
  take memory that a computer of 4 GB needs for its apps, and Ubuntu 26.04 does not have the one the stick uses.

### The first minutes
The key of DuckDNS is worth a lot: with it, somebody at home could ask for a valid certificate of the name,
stand between the phone and the server, and take the session after the face or the finger. So it never
crosses the network in the clear.

- R21 The screen of the server shows a QR code. It opens a fixed page of the project, with a padlock, on
  GitHub Pages. The code carries, after the `#`, the address of the server at home and a secret of 256 random
  bits. What goes after the `#` is not sent to GitHub, and the page has no counters and loads nothing from others.
- R22 That page is the guide of DuckDNS, one step on each screen. It encrypts the name and the key on the phone
  with that secret (AES-GCM of the browser), and passes to the server at home with only the encrypted text.
- R23 The server accepts only what was encrypted with the secret on its screen, once. Each code lasts 30
  minutes, and Enter on the keyboard makes another one and cancels the last. Neither the secret nor the key is ever in a log.
- R24 The page of the server at home, without a padlock, only says how it goes: no secret passes through it,
  and it takes no other order. It refuses anybody from another network. A wrong name or a wrong key says which
  of the two it is, and the screen shows a new code.
- R25 When the name works, **the screen of the server** shows a second QR code, the link of the first device at
  `https://NAME`, as in [panel-entry](panel-entry.md). That link is not on the page without a padlock.
  From then on that page no longer exists.
- R26 If it is cut or restarted at any moment before that, it goes on where it was, with a new code.
- R27 If the page of the project does not open, the name and the key can be written with the keyboard of the server.

- R31 On the phone, after the face or the finger, one chooses what to keep: photos, films, files. It offers only what
  fits (R6), and it can be changed another day. Then it asks for the first photo.

### Afterwards
- R28 The screen of the server shows its name and whether all is well, and nothing private.
- R29 With the keyboard one can ask for a link to add a device, for whoever lost theirs. It lasts 15
  minutes and works once, as in [panel-entry](panel-entry.md). All the devices get a notice that it was asked for.
  Whoever is in front of the computer could already take its disk out.
- R30 An expert can open a terminal from there. The first time they choose its password, which is not
  written down anywhere.

## What the user must know
- The disk is erased whole and cannot be recovered. So is what the stick had.
- Windows warns about our program because it is not signed. One downloaded from another page could be a false one.
- A disk that says it is healthy can fail all the same. Backups are still needed.
- Until the server has a name, setting it up needs the page of the project on the internet. Whoever controlled
  that page could read the key, as whoever controlled the downloads could change Odiseus.

## Out of scope
What decision 0025 leaves out, installing without internet, encrypting the disk, several disks, and moving an
existing server.

## Screens
All of them are in [the sketch](https://claude.ai/artifact/YMv7shAnDX1TSEox5Uaggu), also what can fail and the ones in
letters. The pull request that builds each part brings its source to the repository.

## Tried before writing this
On 2026-12-26, in a simulated computer with 3.6 GB of memory and two disks, with a trial stick without Odiseus:
- The image takes 344 MB.
- It starts with UEFI and Secure Boot, and without UEFI. In both it installed Ubuntu 26.04 in about five
  minutes, and the installed disk started without the stick.
- The other disk had the same SHA-256 before and after both installations.
- It saw a folder of Windows and the space in use without mounting. The disks changed position (`sda`, `sdb`)
  between the two starts, which is why R14 exists.
- Our own letters and colours load. That was seen in Ubuntu's installer, not yet in this system.
- Not tried: a real Windows, an encrypted disk, a disk that is failing, disks by USB, a real computer.

On 2026-12-27, the accepted design in that same system, drawn without a graphics card:
- With what is needed to draw, the image takes some 510 MB.
- With two cores of a modern processor, 28 drawings a second at 1280x800 and 1920x1080, the opening included. With one, 16 to
  22. With 60 % of one, about 10; below 9 it stays still.
- The letters on a real console: with Debian's font the QR code cannot be read. With ours it is drawn whole.
- Not tried: mouse and keyboard, a phone reading that code, a really old computer.

## Acceptance criteria
In the lab, in simulated computers:
- [ ] R1-R3 The three ways to start, and the size.
- [ ] P1-P8 On Windows 10 and 11, with an internal disk and an external one connected: neither is offered, and both have
  the same SHA-256 afterwards. A changed image, internet cut, the stick taken out in each step, another one in its
  place, one too small, one that fails when read again.
- [ ] R4-R7 4 and 8 GB, less than 4 GB, an old processor, no cable, no internet.
- [ ] R8, R15 The other disk has the same SHA-256 before and after.
- [ ] R9, R10 A real Windows, Linux, an encrypted disk, one by USB, one that warns of failure, two alike, and
  all with something in them: what it says of each one and what it suggests.
- [ ] R9, R10 A disk with unreadable content, a damaged table, and one of a RAID, LVM and ZFS: none is suggested.
- [ ] R12, R14 The stick not found, another disk of the same size put in the place of the chosen one, one plugged in halfway.
- [ ] R11 Pressing Enter many times from the first screen, drawn and in letters, erases nothing.
- [ ] R11-R14 No answer, another word, a false signature, internet cut in the download, power cut in the question,
  disk taken out after choosing it, no serial, two equal serials. In all of them no disk changes.
- [ ] R15 Internet cut after erasing, and installing again.
- [ ] R16, R17 From another computer, no port answers but those of Odiseus.
- [ ] R21-R27 An old code, a code used twice, a text changed on the way, a restart in each step, another network,
  wrong name and key. Listening to the whole network at home, neither the key, the secret nor the link appear.
  On an iPhone and an Android, the page of the project passes to the one of the server.
- [ ] R20 Only with the keyboard and only with the mouse, and in letters. An iPhone and an Android read the codes.
- [ ] R25, R31 From an empty computer to the first photo without writing an order.
- [ ] R29, R30 Losing the only device, and getting back in from the screen.
- [ ] An independent audit of the disk, of the program for Windows and of the first minutes before joining each one.

With Marcos:
- [ ] An old computer and a modern one that can be erased whole, and a person who does not know Odiseus.

## Steps, one pull request each
1. The stick: how it is built, and looking at the computer and its disks.
2. The suggestion, erasing and installing, with the screens in letters.
3. The installed server: Odiseus, the screen and its menu.
4. The two codes, the page of the project and the one of the server.
5. The guide of the name, passing to the panel, and choosing what to keep.
6. The drawn screens, on top of what already works in letters.
7. The program for Windows.
8. The page of the download, the guide for Mac, and the whole journey.

## Answered by Marcos on 2026-12-27
- R29 and R21: both are in v0.8.
- R11: the recommended disk comes already chosen, as in the design. Before, no disk was marked beforehand.
