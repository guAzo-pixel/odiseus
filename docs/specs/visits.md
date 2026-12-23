# History: who came in from outside, and when

- Status: approved with the scope of v0.4 (decision 0021)

## Goal
The administrator sees in the panel which devices came through the tunnel, which app they opened and
when, and which ones tried and could not.

## Requirements
- R1 For each device and app: from when until when, whose device it is, and if it was refused. Requests
  with less than 30 minutes between them are one visit.
- R2 Nothing else is written down: no pages, no searches, no names of films or photos.
- R3 It keeps 90 days, and at most 1000 visits that entered and 1000 refused. The oldest of
  each kind go first, so that nobody hides a visit by insisting. The panel shows the last 100 that entered and
  the last 100 refused.
- R4 Only Caddy can speak to the door that writes it. Another user of the server cannot invent visits.
- R5 It cannot be deleted from the panel: whoever stole a session could hide that way.
- R6 If it cannot be written or read, nobody is left out because of it, and the log says it.
- R7 The page where the apps of a person are chosen says that their visits are written down.

## What the user must know
- What is opened at home without Tailscale is not here: at home nobody asks who it is.
- A power cut, or an update of Odiseus, can lose the last minute.
- While who may enter cannot be read, everybody is refused and it is not written down.

## Out of scope
- What each person does inside an app, notices of each visit, and exporting it.

## Acceptance criteria
- [x] R1, R3, R4, R6 Tests.
- [x] R1, R4 Lab: two devices, one refused; another user of the server cannot use the door.
- [x] R1, R7 In a browser at the width of a phone.

## Open questions
- None.
