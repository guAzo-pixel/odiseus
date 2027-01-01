# Secure entry to the panel

- Status: draft. It follows decision 0017, which Marcos approved; he has not read this text yet.
- Issue: #27

## Goal
`https://NAME.duckdns.org` opens the panel. Only the administrator gets in, with the fingerprint,
face or PIN of their phone or computer, and there is a way back in when that device is lost.
This step has no buttons that change the server: they come after the door.

## Requirements
- R1 **There is no password.** One gets in with a passkey. The device must check that it is its
  owner (fingerprint, face or PIN), not only that it is there.
- R2 **The first device** is added with a link that `sudo odiseus panel link` prints. It works once
  and for 15 minutes. Being able to use `sudo` is what proves who is the administrator, so the
  same command is the last way back in. A device that is in can make such a link for another one.
  Both show it as a QR code too. The command shows it only on a terminal, never in a file.
  Since [start-on-a-computer](start-on-a-computer.md), the command gives a number of six digits, and the
  link only with `--phone`.
- R3 A device added with the `sudo` link gets ten recovery codes, shown once. Each works once. Getting
  new ones cancels the old ones. The server keeps only their hashes, like those of links and
  sessions. If the page is closed or the server is cut before they are read, new ones are made in
  the panel, or with the `sudo` link.
- R4 A session lasts 12 hours at most, and ends if the service restarts or the name
  changes. It can be closed, one or all of them.
- R5 Adding or removing a device, getting new codes and closing all the sessions ask for the
  passkey again if one entered more than 5 minutes ago. The last device cannot be removed.
- R6 **Without a session, the panel says nothing** about the server: neither its version, nor
  which apps it has. It does show that it is an Odiseus, whether a device was added, and the
  public identifiers of the devices, which a browser needs to find its passkey. Strangers have their
  own line, so that many of them do not keep the administrator out.
- R7 The apps live under the same name (`sonarr.NAME`), so for a browser they are neighbours. The
  panel accepts orders only from its own page, its cookie cannot be set or read by an app, and no
  page can show the panel inside itself.
- R8 The panel is the `odiseus` service on a second socket, for Caddy. The service still has no
  network of its own. The orders of the first socket are not reachable through the second.
- R9 The panel needs the name (step 3). Without it, `odiseus panel link` says how to get one. The
  name can be set before installing any app.
- R10 The panel speaks Spanish or English, as the browser asks, and works on a phone. It loads
  nothing from other sites.
- R11 Every entry, failed entry and change of devices or codes is written in the system log,
  without secrets.

## What the user must know
- The passkey belongs to the name. With another name, or on another server after a restore, the
  devices are added again with `sudo odiseus panel link`.
- Whoever has a session controls Odiseus, and whoever controls Caddy could use a session that is
  open. The panel is for the network at home, never for the internet.

## Out of scope
- More people, permissions, allowed devices and history of access.
- Entering the apps with the passkey: they keep their login.

## Acceptance criteria
- [x] R1-R5 Tests with a software passkey: right, wrong site, repeated answer, used or old
  link, used code, old session. Without owner check: in the browser.
- [x] R6, R7 Tests: every address without a session; orders from another page, also from an app's
  name; headers.
- [x] R1-R5, R10 In a real browser against the lab, with a virtual passkey, in phone size.
- [x] R8 Lab: no new network port, and the panel comes back after a restart of the service, of
  Caddy and of the server.
- [x] R1 Marcos, with his phone.

## Open questions
- For Marcos: is 12 hours right for a session?
