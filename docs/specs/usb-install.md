# Installing with a USB stick

- Status: draft
- Decision: [0025](../decisions/0025-scope-v08.md)

## Goal
Burn a small file on a stick, start an old computer with it, and be guided until the first photo is seen from
the phone. The installer looks at the computer, explains what it finds in plain words, and recommends. No
order is written at any moment.

## Requirements

### The stick
- R1 One image to burn, under 1 GB, published on GitHub with its SHA-256. It carries a small system of ours,
  made with Debian, and the Odiseus of that version. Nothing on it is secret or different for each person.
- R2 It does not carry Ubuntu: it downloads the official image of Ubuntu Server from Canonical during the
  installation. So it needs the cable and internet, as the apps already do.
- R3 It starts on computers with UEFI, with Secure Boot on, and on older ones without UEFI.

### An installer that guides
- R4 **Each screen has one question or one piece of news**, says why it matters, and what Odiseus recommends. No
  technical words: "the disk is fast", not "SSD". The first question is the language, Spanish or English, and
  everything after follows it.
- R5 Before asking about disks it looks at the computer and says it: how much memory, whether the processor is
  too old for finding faces in the photos (x86-64-v2), the cable, and internet. If something stops the
  installation, it says what is missing and how to get it, and lets one look again.
- R6 It says what the computer can do, with the rule the panel already uses
  ([what-fits](what-fits.md)): with 4 GB, Files and one of Films or Photos; with 8 GB, all three. With less than
  4 GB it does not go on.
- R7 It never says what it does not know. If something cannot be read, it says "I cannot tell". It does not
  give the age of the computer, which is not reliable, nor names of files.

### The disk (what matters most)
- R8 **Looking at the disks never changes them.** They are not mounted; everything is only read.
- R9 For each disk: maker, size, inside or by USB, fast or slow, its health if it tells, whether it has Windows
  or Linux, and about how much is in use. An encrypted one says so, and that its content cannot be known. One
  with nothing visible says "I see nothing in it", not "empty".
- R10 It suggests one, with the reason: inside the computer, healthy, of 32 GB or more, with nothing visible, and
  fast if there are two. A disk with something in it is never suggested when there is another one that works. If all
  have something, it says what, and to stop and copy it first. If two are as good, it explains the difference
  and suggests none. It advises against disks by USB and those that warn of failure, and says why.
- R11 **The suggestion chooses nothing.** No disk is marked beforehand, not even when there is only one. To erase,
  one chooses the disk and then writes `ERASE` (`BORRAR` in Spanish). Any other thing goes back.
- R12 The stick is never in the list. A disk without a serial number, or two with the same one, cannot be
  chosen, with an explanation: they could be confused.
- R13 **The disk is erased only when Ubuntu is already downloaded** and Canonical's signature is right. If internet
  fails before, or the question is left alone, nothing has changed.
- R14 Right before erasing, serial, size and place are read again and have to be the same. The disk is followed by its
  serial, never by its position (`sda`), which changes from one start to the next.
- R15 Only that disk is written. If something fails afterwards, such as internet while the drivers come, it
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
- R20 The screens work in any size of monitor: large letters where 80 by 25 fit, small ones otherwise.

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

### Afterwards
- R28 The screen of the server shows its name and whether all is well, and nothing private.
- R29 With the keyboard one can ask for a link to add a device, for whoever lost theirs. All the devices get a
  notice that it was asked for. Whoever is in front of the computer could already take its disk out.
- R30 An expert can open a terminal from there. The first time they choose its password, which is not
  written down anywhere.

## What the user must know
- The disk is erased whole and cannot be recovered.
- A disk that says it is healthy can fail all the same. Backups are still needed.
- Until the server has a name, setting it up needs the page of the project on the internet. Whoever controlled
  that page could read the key, as whoever controlled the downloads could change Odiseus.

## Out of scope
What decision 0025 leaves out, installing without internet, encrypting the disk, several disks, and moving an
existing server.

## Screens to draw (the designer)
- **On the server**, in letters, 80 by 25, 16 colours: language; what your computer is like and what it can do; what is
  missing; the disks and the suggestion; this disk has things; write `ERASE`; downloading (nothing erased yet);
  installing (already erased); take the stick out; the first QR code; writing the name by hand; setting the
  name; the second QR code; the resting screen and its menu; something failed, before and after erasing.
- **On the phone first**, and on a computer. Page of the project: hello; the guide of DuckDNS; the code is not
  complete. Page of the server: working on it; it is ready, look at the screen; the code is used or old.
- **The guide to burn the stick**, with drawings, for Windows and Mac, and the keys to start from it.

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

## Acceptance criteria
In the lab, in simulated computers:
- [ ] R1-R3 The three ways to start, and the size.
- [ ] R4-R7 4 and 8 GB, less than 4 GB, an old processor, no cable, no internet.
- [ ] R8, R15 The other disk has the same SHA-256 before and after.
- [ ] R9, R10 A real Windows, Linux, an encrypted disk, one by USB, one that warns of failure, two alike, and
  all with something in them: what it says of each one and what it suggests.
- [ ] R11-R14 No answer, another word, a false signature, internet cut in the download, power cut in the question,
  disk taken out after choosing it, no serial, two equal serials. In all of them no disk changes.
- [ ] R15 Internet cut after erasing, and installing again.
- [ ] R16, R17 From another computer, no port answers but those of Odiseus.
- [ ] R21-R27 An old code, a code used twice, a text changed on the way, a restart in each step, another network,
  wrong name and key. Listening to the whole network at home, neither the key, the secret nor the link appear.
  On an iPhone and an Android, the page of the project passes to the one of the server.
- [ ] R25 From an empty computer to the first photo without writing an order.
- [ ] R29, R30 Losing the only device, and getting back in from the screen.
- [ ] An independent audit of the disk and of the first minutes before joining each one.

With Marcos:
- [ ] A real computer that can be erased whole, and a person who does not know Odiseus.

## Steps, one pull request each
1. The stick: how it is built, and looking at the computer and its disks.
2. The guide, the suggestion, erasing and installing.
3. The installed server: Odiseus, the screen and its menu.
4. The two codes, the page of the project and the one of the server.
5. The guide of the name, and passing to the panel.
6. The guide to burn it, and the whole journey.

## Open questions
- R29: whoever is in front of the server can ask for a way in. Recommended: yes, with the notice.
- R21: the guide of the name lives on a page of the project (GitHub Pages, free). Recommended: yes. The other way is
  to write the key, 36 letters and numbers, with the keyboard of the server.
