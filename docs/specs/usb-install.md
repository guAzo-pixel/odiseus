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
The key of DuckDNS is worth a lot: with it, somebody at home could ask for a valid certificate of the name,
stand between the phone and the server, and take the session after the face or the finger. So it never
crosses the network in the clear.

- R12 The screen of the server shows a QR code. It opens a fixed page of the project, with a padlock, on
  GitHub Pages. The code carries, after the `#`, the address of the server at home and a secret of 256 random
  bits. What goes after the `#` is not sent to GitHub, and the page has no counters and loads nothing from others.
- R13 That page is the guide of DuckDNS, one step on each screen. It encrypts the name and the key on the phone
  with that secret (AES-GCM of the browser), and passes to the server at home with only the encrypted text.
- R14 The server accepts only what was encrypted with the secret on its screen, once. Each code lasts 30
  minutes, and Enter on the keyboard makes another one and cancels the last. Neither the secret nor the key is ever in a log.
- R15 The page of the server at home, without a padlock, only says how it goes: no secret passes through it,
  and it takes no other order. It refuses anybody from another network. A wrong name or a wrong key says which
  of the two it is, and the screen shows a new code.
- R16 When the name works, **the screen of the server** shows a second QR code, the link of the first device at
  `https://NAME`, as in [panel-entry](panel-entry.md). That link is not on the page without a padlock.
  From then on that page no longer exists.
- R17 If it is cut or restarted at any moment before that, it goes on where it was, with a new code.
- R18 If the page of the project does not open, the name and the key can be written with the keyboard of the server.

### Afterwards
- R19 The screen of the server shows its name and whether all is well, and nothing private.
- R20 With the keyboard one can ask for a link to add a device, for whoever lost theirs. All the devices get a
  notice that it was asked for. Whoever is in front of the computer could already take its disk out.
- R21 An expert can open a terminal from there. The first time they choose its password, which is not
  written down anywhere.
- R22 The first question of the stick is the language: Spanish or English. The screen and the page follow it.

## What the user must know
- The disk is erased whole and cannot be recovered.
- Until the server has a name, setting it up needs the page of the project on the internet. Whoever controlled
  that page could read the key, as whoever controlled the downloads could change Odiseus.

## Out of scope
What decision 0025 leaves out, encrypting the disk, several disks, and moving an existing server.

## Screens to draw (the designer)
- **On the server**, in letters, 80 by 25, 16 colours: language; what is missing (R9); the list of disks; write
  `ERASE`; installing; take the stick out; the first QR code; writing the name by hand; setting the name; the second QR code; the resting screen and its menu;
  something failed.
- **On the phone first**, and on a computer. Page of the project: hello; the guide of DuckDNS; the code is not
  complete. Page of the server: working on it; it is ready, look at the screen; the code is used or old.
- **The guide to burn the stick**, with drawings, for Windows and Mac, and the keys to start from it.

## Acceptance criteria
In the lab, in simulated computers:
- [ ] R1, R2 It starts with Secure Boot, and the Ubuntu inside has the official SHA-256.
- [ ] R4-R8 Two disks with data: the chosen one is installed, and the other has the same SHA-256 before and after.
  Also: no answer, another word, power cut in the question, disk taken out after choosing it, no serial, and two
  equal serials. In all of them no disk changes.
- [ ] R9 Little memory, small disk, no cable, no internet.
- [ ] R10 From another computer, no port answers but those of Odiseus.
- [ ] R12-R18 An old code, a code used twice, a text changed on the way, a restart in each step, another network,
  wrong name and key. Listening to the whole network at home, neither the key, the secret nor the link appear.
  On an iPhone and an Android, the page of the project passes to the one of the server.
- [ ] R16 From an empty computer to the first photo without writing an order.
- [ ] R20, R21 Losing the only device, and getting back in from the screen.
- [ ] An independent audit of the disk and of the first minutes before joining each one.

With Marcos:
- [ ] A real computer that can be erased whole, and a person who does not know Odiseus.

## Steps, one pull request each
1. The stick: how it is built, and the question about the disk.
2. The installed server: Odiseus, the screen and its menu.
3. The two codes, the page of the project and the one of the server.
4. The guide of the name, and passing to the panel.
5. The guide to burn it, and the whole journey.

## Open questions
- Where the file lives. It takes about 3 GB, and GitHub admits up to 2 GB for each file. Recommended:
  SourceForge, free for open projects, with the link and the SHA-256 on GitHub. Marcos would open the account.
- R20: whoever is in front of the server can ask for a way in. Recommended: yes, with the notice.
- R12: the guide of the name lives on a page of the project (GitHub Pages, free). Recommended: yes. The other way is
  to write the key, 36 letters and numbers, with the keyboard of the server.
