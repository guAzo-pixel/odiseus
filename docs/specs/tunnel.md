# The tunnel: your server away from home

- Status: approved with the scope of v0.4 (decision 0021)
- Research: [tunnel](../research/tunnel.md)

## Goal
The administrator turns on access from outside in the panel. From then on their phone opens the same
addresses away from home as at home, and nothing is open to the internet.

## Requirements
- R1 It needs a name with HTTPS. Without one, the panel says to set it first.
- R2 Turning it on, in the panel or with `sudo odiseus outside on`, shows what will be done, starts
  the tunnel and gives a link to sign in to Tailscale, also as a QR. Odiseus never asks for the
  password or for a key of the account. The link is not in logs or job records.
- R3 The tunnel is a container with an image pinned by digest, its own network, a read-only disk, no
  forwarding and no published port. Only Caddy shares that network.
- R4 It announces only the address of the server at home, and only port 443 answers. SSH, the
  addresses with IP and port, and the other machines of the home are out of reach.
- R5 Caddy takes what comes from the tunnel at a door of its own, which knows the device. No app can
  reach that door, nor pass for a device.
- R6 Two steps are done on the website of Tailscale: approving the address, and turning off the
  expiry of the server's key. The panel says how, with a link, and shows by itself when each is done.
  The second is recommended, not required.
- R7 `odiseus doctor` and the panel say if the tunnel is signed out, not connected, not approved, or
  expires in less than 30 days.
- R8 If the address of the server at home changes, Odiseus announces the new one and says that it has
  to be approved again. It recommends keeping the address fixed in the router.
- R9 `sudo odiseus outside off`, or the panel, signs the server out, removes the container and its
  identity, and leaves the apps at home as they were. If Tailscale cannot be told, it says that the
  machine must be removed on the website.
- R10 The identity of the server in the tunnel is a secret and is not in the backups: two servers
  with the same one would fight. After a restore, access from outside is turned on again.
- R11 If the tunnel fails, everything at home still works for the devices that do not have Tailscale
  on. One that has it on goes through the tunnel also at home, so the panel says to turn it off there.
- R12 The link to sign in is shown only to who has just confirmed with their passkey: whoever opens it
  gets this server in their network.

## What the user must know
- Tailscale knows which devices there are and when they connect. It cannot read what they send.
- A device with Tailscale on reaches only the apps and the panel, by name, also at home. For the
  addresses with IP and port, or SSH, Tailscale has to be off on it.
- Until step 3 is done, every device in the user's Tailscale network reaches every app. The panel
  still asks for its passkey. This is not released before step 3.

## Out of scope
- Inviting and removing devices (step 2), what each one reaches (step 3), history (step 4).
- WireGuard, and a control server of one's own.

## Acceptance criteria
- [x] R2, R4-R7, R9-R11 Tests with recorded answers of Tailscale.
- [x] R2-R5 Lab, with a control server of our own and a client in another network: the apps and the
  panel open by name; every other port and machine is out of reach; an app cannot use the door.
- [x] R8 Lab: the address of the server changes.
- [x] R9, R11 Lab: off, and the tunnel stopped; the apps at home still open.
- [ ] R10 Lab: restored on a clean server.
- [x] In a browser at the width of a phone: on, waiting for the two steps, ready, and off.
- [ ] With Marcos: the real service, and his phone with mobile data and Wi-Fi off.

## Open questions
- None.
