# Installing with a USB stick

- Status: draft
- Decision: [0025](../decisions/0025-scope-v08.md)

## Goal
Burn a file on a stick, start an old computer with it, answer which disk can be erased, and read a code
with the phone. The rest is done from the panel. No order is written at any moment.

## Requirements

### The stick
- R1 One image to burn. Inside, the official file of Ubuntu Server 26.04, byte for byte, and next to it our
  start, our question and the Odiseus of that version. The build checks Canonical's signature of the file.
- R2 It starts on computers with UEFI, with Secure Boot on. Older ones (BIOS) are tried in the lab, and
  the guide says so if they do not work.
- R3 A SHA-256 is published with it. Nothing on the stick is secret or different for each person.

### The disk (what matters most)
- R4 **Until the person answers, nothing is written.** The settings on the stick name a disk that does not
  exist, so if the question fails, is closed or never appears, the installation stops.
- R5 It shows each disk with its maker, its size and what it has ("Windows", "3 partitions", "empty"). The
  stick is never in the list. No disk is chosen beforehand, not even when there is only one.
- R6 To erase, one chooses the disk and then writes `ERASE` (`BORRAR` in Spanish). Any other thing goes back.
- R7 The disk goes to Ubuntu's installer by its serial number, never by its position (`sda`). Right before
  that, serial, size and position are read again and have to be the same. A disk without a serial, or two
  with the same one, are refused, with an explanation.
- R8 Only that disk is written. The others are not mounted, erased or used.
- R9 Before the question it checks what can stop the installation: 4 GB of memory, a disk of 32 GB, the
  cable, and internet. It says what is missing in plain words, and touches nothing.

### The installed server
- R10 Ubuntu with its security updates on, and the Odiseus of the stick. No SSH and no password of Linux
  from the factory: nobody can enter through the network.
- R11 When it ends, it says to take the stick out and restarts. If the stick stays in, it does not install
  again by itself: it asks again, and says that this disk already has Odiseus.

### The first minutes
- R12 The screen of the server shows a QR code and the same address in letters. It opens a page of the server
  at home, that only works with the code of that QR: 128 random bits, never in a log.
- R13 **The first one to open it keeps it.** The page stays tied to that browser, and the screen says that
  somebody is on it. With Enter on the keyboard, the screen makes a new code, and the other one stops working.
- R14 The page lasts 30 minutes without use. Then the screen offers a new code. It does only three things:
  look at whether all is well, set the name, and pass to the panel. No other order goes through it.
- R15 The name: a guide of DuckDNS, one step on each screen, that checks each one by itself. The wrong name
  or token says which of the two it is.
- R16 When the name works, the page goes to `https://NAME`, with the link of the first device, and the person
  adds their face, finger or PIN (as in [panel-entry](panel-entry.md)). From then on the first page no longer exists.
- R17 If it is cut or restarted at any moment before that, it goes on where it was, with a new code.
- R18 The first page is only for the network at home: it refuses anybody who comes from another one.

### Afterwards
- R19 The screen of the server shows its name and whether all is well, and nothing private.
- R20 With the keyboard one can ask for a link to add a device, for whoever lost theirs. All the devices get a
  notice that it was asked for. Whoever is in front of the computer could already take its disk out.
- R21 An expert can open a terminal from there. The first time they choose its password, which is not
  written down anywhere.
- R22 The first question of the stick is the language: Spanish or English. The screen and the page follow it.

## What the user must know
- The disk is erased whole and cannot be recovered.
- The first page has no padlock, because the name does not exist yet. The key of DuckDNS travels once through
  the network at home without encryption. Somebody who is already in that network and listening could read
  it. With it they could move the name, but not enter the panel. It can be changed at DuckDNS.

## Out of scope
What decision 0025 leaves out, encrypting the disk, several disks, and moving an existing server.

## Screens to draw (the designer)
- **On the server**, in letters, 80 by 25, 16 colours: language; what is missing (R9); the list of disks; write
  `ERASE`; installing; take the stick out; the QR code; somebody is on it; the resting screen and its menu;
  something failed.
- **On the phone first**, and on a computer: hello and check; the guide of DuckDNS; waiting for the name; it is
  ready; the code is used or old.
- **The guide to burn the stick**, with drawings, for Windows and Mac, and the keys to start from it.

## Acceptance criteria
In the lab, in simulated computers:
- [ ] R1, R2 It starts with Secure Boot, and the Ubuntu inside has the official SHA-256.
- [ ] R4-R8 Two disks with data: the chosen one is installed, and the other has the same SHA-256 before and after.
  Also: no answer, another word, power cut in the question, disk taken out after choosing it, no serial, and two
  equal serials. In all of them no disk changes.
- [ ] R9 Little memory, small disk, no cable, no internet.
- [ ] R10 From another computer, no port answers but those of Odiseus.
- [ ] R12-R18 A second phone, an old code, a restart in each step, another network, wrong name and token.
- [ ] R16 From an empty computer to the first photo without writing an order.
- [ ] R20, R21 Losing the only device, and getting back in from the screen.
- [ ] An independent audit of the disk and of the first minutes before joining each one.

With Marcos:
- [ ] A real computer that can be erased whole, and a person who does not know Odiseus.

## Steps, one pull request each
1. The stick: how it is built, and the question about the disk.
2. The installed server: Odiseus, the screen and its menu.
3. The first page and its code.
4. The guide of the name, and passing to the panel.
5. The guide to burn it, and the whole journey.

## Open questions
- Where the file lives. It takes about 3 GB, and GitHub admits up to 2 GB for each file. Recommended:
  SourceForge, free for open projects, with the link and the SHA-256 on GitHub. Marcos would open the account.
- R20: whoever is in front of the server can ask for a way in. Recommended: yes, with the notice.
- The key of DuckDNS without encryption, once. Recommended: accept it in this version, and say so.
