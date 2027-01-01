# Starting on a computer

- Status: approved by Marcos on 2027-01-01, for v0.9
- Decision: [0027](../decisions/0027-scope-v09.md)
- It changes R21 to R27, R29 and R31 of [usb-install](usb-install.md), and R2 of [panel-entry](panel-entry.md).

## Goal
A new server sends people to their computer, not to their phone, and everything until the panel opens is done
there, without a camera. The phone comes at the end, for the photos and the notices. Marcos installed Odiseus on a
real laptop on 2027-01-01 and managing it from the phone was confusing.

[The sketch](https://claude.ai/artifact/TxtwZvx1hXwT6uaNmDmGzx) is the reference for the screens and their words.
Where it and a rule of this spec differ, the rule wins.

## Requirements

### The long code: giving the name from a computer
- R1 Without a name, the screen of the server says to open `guazo-pixel.github.io/odiseus` on a computer and write
  a code of 20 signs, in groups of four. Its second option is the drawing for the phone, which works as today.
- R2 The first page of the project has a button for who has already installed. It opens the page of the name, which
  asks for the code when it was not opened from a drawing.
- R3 The code is 100 bits in Crockford's base 32, without `I`, `L`, `O` or `U`: 26 say the address of the server at
  home, and 74 are random. Capitals and spaces do not matter, and `O`, `I` and `L` are read as `0`, `1` and `1`. An
  address that is not of a home is refused on the page.
- R4 The key that encrypts comes from the random bits with PBKDF2-SHA-256 and 600,000 rounds, in the browser and in
  the server. Whoever records the network at home could try codes for as long as they want, and with this it does
  not pay. The secret of the drawing is still of 256 bits. A text made for one of the two is not valid for the other.
- R5 The code lasts 30 minutes, and making another one, or the drawing, cancels it. **It is spent when the name and
  the key are right**, not before: with a wrong one, the browser goes back to the page of the project, which still has
  the code and the name, and only the key is pasted again. The key of DuckDNS is never kept in the browser.
- R6 On a computer, the page of the name has DuckDNS, the name and its key on one screen. On a phone it is as today.

### The number: entering from a computer
- R7 When the name works, the screen of the server shows `https://NAME` and a number of six digits. On that page,
  without a session, there is a place to write it. Its second option is the drawing for the phone.
- R8 The number is accepted only at `https://NAME`. It lasts 15 minutes and works once, and the server keeps only its
  hash. **Five wrong ones, from anybody, cancel it**, and no other is made until a person asks for it on the
  screen or in the panel. So a stranger at home can be a nuisance, but has 5 chances in a million.
- R9 A right number is changed for a link of today, which only that browser gets and which keeps the time that was
  left. From there all is as in panel-entry: the fingerprint, the face or the PIN of the computer, and the recovery
  codes if the number came from the server. If the computer has none of the three, the page says how to put a PIN.
- R10 There is only one way in alive at a time: a new number cancels the link before, and the other way round.
- R11 **The page of the server without a padlock never links to `https://NAME`, nor says its number.** It sends people
  to look at the screen of the server. Somebody who changed that page could otherwise take them to a false one.
- R12 The number is also given by `sudo odiseus panel link`, by «Add a device» on the screen of the server, and by the
  panel of a device that is in, in Settings and in the search, which asks for the passkey again as today. All of them
  say that whoever uses it can see and change everything.
- R13 No code or number is ever in a log. Each one made, used or cancelled is, without its value.

### The computer first, and the phone afterwards
- R14 After entering for the first time on a computer: an offer to put the icon of Odiseus on it, only if the browser
  can do it, and then the drawing for the phone. Both can be left for later, and what to keep is chosen there (R31 of
  usb-install).
- R15 Who enters for the first time on a phone is told once that a computer is better, with its number at hand.
  «Stay here» closes it for ever. **Nothing is taken away from the panel on the phone.**
- R16 While a code or a number is written, the ship comes out of the water, a part with each sign. With less movement
  asked for, it changes without moving.
- R17 All of it in Spanish and English, with the keyboard only, and with a screen reader.

## What the user must know
- The computer has to be on the same network as the server.
- Some routers do not let a name point to an address at home. Then `https://NAME` does not open, on a phone either.
- The number is like a key of the house while it lasts.

## Out of scope
The application for the computer (after v1.0), finding the server without writing anything, and changing how the panel
looks on a phone.

## Acceptance criteria
- [ ] R3, R4 Tests: the same text encrypted in a browser is read by the server; every kind of address at home; a wrong
  sign; a text of the drawing with a code, and the other way round.
- [ ] R5 Tests and lab: wrong key and then a right one with the same code, an old code, one cancelled, one used twice.
- [ ] R8 to R10 Tests: five wrong ones from several visitors at once, a right one after them, an old one, one used twice,
  two browsers with the same number at the same time.
- [ ] R11, R13 Lab: listening to the network and reading the logs, neither the key, the code nor the number appear.
- [ ] R1, R7 The screens in letters, 80 by 25, in both languages.
- [ ] R14 to R17 In a browser, at the width of a computer and of a phone.
- [ ] From a new server to the panel on a computer, without a phone.
- [ ] An independent audit before joining steps 1 and 2.
- [ ] Marcos, on a real server, from his computer.

## Steps, one pull request each
1. The number: the server, the page where it is written, the command, the screen and the panel.
2. The long code: the page of the project, the server and its screen.
3. The icon, the phone at the end, and the advice for who starts on a phone.

## Answered by Marcos on 2027-01-01
- Everything is done on the computer, instead of giving the name from the phone.
- It goes in v0.9. v0.8 comes out starting on the phone.
