# Spec: the assistant for the access away from home

- Status: approved by Marcos on 2026-12-25, with a laptop being worth the same as a phone. He
  approved the drawings of the screens on 2026-12-26.
- Decision: [0024](../decisions/0024-scope-v07.md)

## Goal
Somebody who knows nothing of tunnels opens their server away from home. There is one thing on each
screen, and it goes on by itself when it sees it done. It ends when a phone or a laptop of theirs has
got into Odiseus by the same way that it will use away from home.

## Requirements
- R1 The steps: 1 what is needed; 2 the account; 3 the permission of the server; 4 that it does not
  expire; 5 a device; 6 the proof. Each one says only what to do in it.
- R2 It goes on by itself: 2 when the server is signed in, 3 when its address is approved, 4 when its key
  has no end, 5 when a device of the administrator is there, 6 when that device has got into the panel
  through the tunnel. To see the page before getting in is not enough.
  Closing the door forgets it: the next tunnel is proved again.
- R3 Steps 4, 5 and 6 can be skipped. Home says what is left, and goes on from there. The server
  remembers what was skipped, so that another device goes on at the same step. Closing the door forgets it.
- R4 In step 5 one chooses phone or laptop. The phone gets a code to point at; the laptop, the
  address where Tailscale is, to type there, as away from home it cannot open Odiseus before having
  it. Whoever is already on a computer gets a button too. On Linux it also says the command that is needed.
- R5 In step 6 the phone turns its Wi-Fi off, and the laptop goes to the internet through the phone. If the
  device has no passkey yet, the step gives the link that adds it, so that nobody finds out in the
  street.
- R6 Devices says which ones of the administrator never got in from outside.
- R7 A step that does not go on in two minutes says the most likely reasons. "Close the door" is in every
  step once it is being opened. Step 2 can ask for another link, as the one there is may be too old.
- R8 To invite: the person pastes the link of the invitation, made on the website of Tailscale, and Odiseus
  writes the whole message to send. The link stays in the page: the server never gets it.
- R9 Everything that the panel does at home, it does through the tunnel. What would leave the person out
  says it before.
- R10 Odiseus has no key of the account. Steps 3 and 4 are done on the website, with a drawing of where to
  press.

## What the user must know
- With step 4 done, a stolen server stays in the network until it is removed on the website. Without it,
  one signs in again every 180 days.
- The proof does not know if the Wi-Fi is off: it knows that the device came through the tunnel.
- Only on devices of one's own.
- With the door already open, an update of Odiseus needs the repair that Home offers. Until then step 6
  does not see anybody, and it says that.

## Out of scope
- Another service than Tailscale, and doing steps 3 and 4 without the website.

## Acceptance criteria
- [ ] R2, R6 Tests with recorded answers, and in the lab.
- [ ] R1-R8 In a browser, on a computer and at the width of a phone, in both styles.
- [ ] R9 Lab, through the tunnel: add, turn off, update, a backup, photos and files.
- [ ] With Marcos: the whole of it, once, with his account, a phone and a laptop away from home.

## Open questions
- None.
