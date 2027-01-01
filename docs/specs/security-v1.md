# Security fixes before v1.0

- Status: approved
- Issue: none

## Goal
The apps and the panel answer only to the networks of the home, a backup without encryption is never
restored by accident, and who wants to can check the installer before running it.

## Requirements

### Who reaches the published ports
- R1 Every port that Caddy publishes (one per app, and 80 and 443) accepts only connections from:
  private addresses (10.0.0.0/8, 172.16.0.0/12, 192.168.0.0/16), 169.254.0.0/16, 100.64.0.0/10 (a
  VPN such as Tailscale installed on the server itself), the server itself, and every network that the
  server is directly connected to. Everything else is dropped.
- R2 It holds from before the ports open, after a restart of the server or of Docker, and for an
  existing install as soon as it is updated. If the server's networks change, the list follows at
  the next round of the timer of Odiseus (about every ten minutes).
- R3 `sudo odiseus network allow <range>` adds a network, `sudo odiseus network remove <range>` takes
  it away, and `sudo odiseus network` lists what is allowed.
- R4 If the rule cannot be put, the ports stay as they are today and `odiseus doctor` and the panel
  say so. Odiseus never leaves somebody outside because of a failure of its own.
- R5 Nothing changes for the tunnel, for what the apps say to each other, or for SSH.

Unusual networks:

| Case | What happens |
| --- | --- |
| Several private subnets at home | All get in (R1) |
| IPv6 | Nothing changes: the ports are published on IPv4 only |
| Tailscale, ZeroTier or WireGuard with private or 100.64 addresses | They get in |
| A VPN with public-looking addresses that reaches the server through the router | Blocked until `network allow` |
| Another subnet at home with public addresses, behind a second router | Blocked until `network allow` |
| A rented server with a public address | Its neighbours get in, the rest of the internet does not; the owner allows their own address or turns on the tunnel |

### Backups without encryption
- R6 `odiseus restore` refuses a file that is not encrypted, also with `--yes`, and says that only
  v0.1 made them and that `--unencrypted` restores it.
- R7 With `--unencrypted` it warns that whoever could change the file controls the server afterwards,
  and asks (unless `--yes`). A file named `.age` that is not encrypted is still always refused, and
  the panel still accepts only encrypted ones.

### Checking the installer
- R8 The README keeps the one line to install and adds an optional check: download `install.sh`, run
  `gh attestation verify install.sh --repo guAzo-pixel/odiseus` (GitHub CLI, signed in; it can be
  done on another computer, comparing the file), and then run it.

## Out of scope
- A different password for each app (decided: installer R10).
- Changes to how a backup is unpacked.
- Proving who made an encrypted backup: age does not do it.
- A firewall for anything that Odiseus does not publish.
- A page in the panel to allow networks.

## Acceptance criteria
- [ ] R1 Lab: from the home network every app and the panel open; from an address outside the allowed
  ones (a second network of the lab with public-looking addresses, through a router) every published
  port is closed.
- [ ] R2 Lab: after restarting the server and Docker, and after updating from v0.7.
- [ ] R3 Tests, and lab: allowing that network opens it, removing it closes it.
- [ ] R4 Test: a failing firewall command leaves the ports and is reported.
- [ ] R5 Lab: the tunnel opens the apps by name as before.
- [ ] R6, R7 Tests with an encrypted file, an unencrypted one and a renamed one.
- [ ] R8 The command succeeds on the published `install.sh` and fails on a changed one.

## Open questions
- None.
