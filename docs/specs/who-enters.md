# Who enters from outside, and what each one opens

- Status: approved with the scope of v0.4 (decision 0021)
- Steps 2 and 3 of v0.4. They share one mechanism, so they share the spec.

## Goal
The administrator sees in the panel every device that can come through the tunnel, adds a phone or
a person in a few steps, chooses which apps each person opens, and closes the door to a device with
one button. Whoever was not chosen opens nothing.

## Requirements
- R1 The devices of the account that signed the server in are the administrator's: they open every app
  and the panel. Any other person opens nothing until the administrator chooses, and never the panel.
- R2 For each person the administrator chooses apps. It holds for all their devices.
- R3 Any device can be blocked and unblocked, also the administrator's. It opens nothing while blocked.
- R4 A change holds from the next request, with nothing to restart. What was already being sent, such
  as a film, ends by itself, and a connection that stays open is cut within an hour.
- R5 Caddy asks Odiseus about each request that comes through the tunnel, by a socket that nothing
  else uses. If Odiseus does not answer, nobody enters from outside. At home nothing changes.
- R6 Who comes is decided by the address that the tunnel gives, never by something the device says. An
  address that Odiseus does not know is asked again to the tunnel, and if it is still unknown, refused.
- R7 A device that is refused sees a page that says to ask the administrator, not a broken app.
- R8 The panel says how to add a phone of one's own, with a QR to get the app, and how to invite another
  person. Inviting is done on the website of Tailscale: Odiseus has no key of the account.
- R9 Giving access asks for the passkey again if the last time is not recent. Taking it away does not.
- R10 What was chosen is only for the network it was chosen in. If the server signs in with another
  account, nobody keeps their apps. What was blocked stays blocked.
- R11 If what was chosen cannot be read, nobody enters from outside, because someone in it may
  be blocked. The panel says it and offers to start over.

## What the user must know
- Blocking closes the door of this server. To take the device out of the network too, it is removed on
  the website of Tailscale.
- What each person sees inside an app is decided by the user they have in that app.
- At home, without Tailscale, everyone reaches the apps as always: their own login protects them.

## Out of scope
- History (step 4), access at certain hours, and asking for access from the refused device.

## Acceptance criteria
- [x] R1-R3, R6, R10, R11 Tests with recorded answers of Tailscale.
- [x] R1-R7 Lab: a device of the administrator and one of another person, before choosing, after, and
  blocked; Odiseus stopped; home meanwhile.
- [ ] R8, R9 In a browser at the width of a phone.
- [ ] With Marcos: a second phone with another account.

## Open questions
- None.
