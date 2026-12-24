# Notices on the phone when a backup or a disk fails

- Status: approved with the scope of v0.4 (decision 0021)

## Goal
The administrator's phone shows a notice when the server needs a hand with what protects its data,
without opening the panel and without another app or account.

## How
Web Push, the notices of the browsers. The panel can be added to the home screen of the phone and
sends notices as an app does. They travel through the service of whoever makes the browser (Apple,
Google, Mozilla or Microsoft), encrypted for that phone, so that service cannot read them.

## Requirements
- R1 In the panel, one button turns notices on for this device, and sends one to try it. On an iPhone the
  page first says how to add it to the home screen, because Apple requires it.
- R2 A notice is sent when: a backup failed or there is no recent one, the copy of the photos is not
  up to date, a backup left the apps stopped, the disk of the data is not there, or there is little
  space on it. The same signs that `odiseus doctor` gives, looked at about every ten minutes.
- R3 One notice for each problem. If it is not solved, again each week. If it is solved and comes back,
  again, but at most once a day.
  What cannot be known at that moment, as during a backup, counts neither as there nor as solved.
- R4 It says in one sentence what happens, in the language of the page where it was turned on, without
  names of disks, apps or people. Touching it opens the panel.
- R5 If the server has no internet, it tries again the next time. One that could not be sent is not
  taken for sent.
- R6 The administrator sees which devices get notices, and removes any of them. One that does not
  exist any more is removed by itself, but not in its first ten minutes: the service of the browser can
  take some seconds to know it.
- R7 Notices are sent only to the known services of the browsers, never to any other address, whoever asks.
- R8 The keys are of the server, readable only by root, not in the logs and not in the backups.
- R9 What sends is not the service of the panel, which still has no way out to the internet.

## What the user must know
- A server that is off, or without internet, cannot send a notice.
- To open the panel from the notice away from home, the tunnel has to be on in the phone.

## Out of scope
- Notices of each visit, of updates and of new films, and email or Telegram.
- A disk that is about to fail but still works: reading its health needs another program.

## Acceptance criteria
- [x] R2-R4, R6, R7 Tests. The encryption, opened by another implementation.
- [x] R1, R4 A real notice in a real browser.
- [x] R2, R3, R5 Lab: a backup going on, the disk taken away, without internet, back, and solved.
- [x] R1 In a browser at the width of a phone.
- [ ] With Marcos: on his iPhone.

## Open questions
- None.
