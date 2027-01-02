# Entering an app for the first time

- Status: the sheet (R1 to R6) approved by Marcos on 2027-01-02, for v0.8. Entering without a password (R7 on)
  approved by him the same day for v0.9, **only at home**, with the fixes of an independent audit
- [The sketch](https://claude.ai/artifact/XDSG4XkHrR7uUHrtEtJetT) is the reference for the screens

## Goal
Whoever presses «Open» is never left before a login that they know nothing about. Marcos saw it on a real laptop on
2027-01-01: who does not know wants to make an account, and nobody tells them that they have one.

## The sheet: what an app will ask for (v0.8)
- R1 An app opens in another tab. Photos and Files open inside the panel, because they are pages of Odiseus.
- R2 «Open» on an app that asks for a login shows first a sheet with the user, the password and a button to copy each.
- R3 The password comes covered. To see it or copy it, the server asks for the passkey if the last time is not recent.
  It is covered again after a minute, when the page is left and when it is hidden. Seeing it is logged, without it.
- R4 If the browser does not let it copy, the password is uncovered, to copy it by hand.
- R5 «I know how to enter» opens that app at once from then on, only in that browser. What was ticked is kept there:
  names of apps, never a password. The card of the app still has the way back to the sheet.
- R6 The sheet says not to give the password to anybody. It is only in the panel, which guests never open.

## Without a password (v0.9), for Films and series
- R7 The first time, Odiseus asks for a name and makes an account in the player with it. **It is only for watching**:
  not an administrator, and it cannot delete. Its password is random, and nobody has to know it.
- R8 «Open» enters with that account. A page of Odiseus, at the address of the player, gives the browser a session of
  its own. It is asked for with a ticket of one use and one minute, made only for who is in the panel.
- R9 The player keeps its session in its own way, which may change. If entering does not work, the page says to choose
  «Quick Connect» and to write the number in the panel. Nobody is left without a way in.
- R10 A television or a phone enters with the number of «Quick Connect» that it shows. It is written in the panel,
  which says whose account it will be, and to write only a number read on a screen in front of you, never one
  that was sent. It asks for the passkey.
- R11 Another person at home is invited with a drawing or a link: one use, one day. Inviting asks for the passkey.
  It opens only Films and series, with the account of that person. It is accepted with a button, so that a preview of
  the link does not spend it. The server keeps only its hash. The panel shows who used it and from what device, and
  can cancel it before. A new one for the same name cancels the one before.
- R12 The panel lists who watches, with their devices. Taking somebody away closes their sessions at once and asks for
  the passkey. What they had seen is kept until the account is deleted.
- R13 The password of the administrator, the tickets and the sessions never reach a guest or a log.
- R14 Invitations, tickets and entering without a password work only at home, never through the tunnel.
- R15 An account that somebody made by hand in the player is never changed, and a name that exists is not taken.
  Odiseus enters only into the accounts that it made, known by their number in the player and never by their name, and
  never into an administrator.
- R16 The other apps keep the sheet.
- R17 On a shared computer, whoever is inside can say that it is not them: that browser's session is closed and it
  asks again who enters.

## Tried on 2027-01-01
In Jellyfin 12.2, the image of the package, with Chromium: the administrator lets a number in for another account without
its password, and a page at the same address leaves the browser already inside.

## To try first
- Requests, which has Quick Connect in its API too. If it works, it goes in with R8.
- A real television, Safari, Firefox and the apps of the phones. The name of the server at home and through the tunnel.

## Out of scope
Entering without a password in the other apps, limits for children, and asking for films from the player (v1.1).
Sharing with friends who live elsewhere: it is designed apart.

## Acceptance criteria
- [x] R1 to R6 In a browser, at the width of a computer and of a phone, in both styles, with invented answers.
- [ ] R2, R3 On a real server: the user and the password enter in each app, and the passkey is asked for.
- [x] R1 to R6 An independent audit.
- [ ] R7 to R17 Tests, the lab and an audit, before joining.
- [ ] R9 With entering made to fail on purpose, the number of Quick Connect lets the browser in.

## Open questions for v0.9
- No product ones. The sketch has no screen yet to cancel an invitation, to see who used it, or for R17:
  they are drawn and shown to Marcos before they are built.
