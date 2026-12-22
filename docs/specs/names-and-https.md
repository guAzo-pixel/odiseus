# Names and HTTPS at home

- Status: approved
- Issue: #26

## Goal
On any device at home, `https://jellyfin.NAME.duckdns.org` opens Jellyfin with a valid padlock,
with no ports open to the internet and nothing to install on the devices. The panel will be at
`https://NAME.duckdns.org`; passkeys (step 4) need this.

## Requirements
- R1 The user creates a free name at duckdns.org and gives Odiseus the name and its token, once.
  The token is asked for without showing it, is stored like the other secrets, and never appears
  in arguments, output, job records or logs. It is in the backups, like the other secrets.
- R2 Odiseus points the name to the server's address on the home network, and corrects it when
  that address changes. It refuses a public address: the name must lead nowhere from outside.
- R3 One certificate from Let's Encrypt covers `NAME.duckdns.org` and `*.NAME.duckdns.org`,
  validated through DNS. DuckDNS holds one TXT value at a time, so the two names are validated one
  after the other, and the value is removed at the end.
- R4 Odiseus gets the certificate itself and gives Caddy the files. Caddy stays the official
  image: its DuckDNS module would need an image built by somebody else, or by us for every
  version.
- R5 A systemd timer looks twice a day, with a random delay, and renews when a third of the
  certificate's life is left. A failure keeps the old one working, and `odiseus doctor` says how
  many days are left and why the renewal failed.
- R6 Only Caddy publishes ports: 443 is added, and 80 only to redirect to HTTPS. If something else
  uses them, Odiseus says what and changes nothing.
- R7 **The addresses with IP and port still work**, because the names need the internet and
  DuckDNS to be up. Odiseus says that those are not encrypted.
- R8 After the setup, Odiseus checks that the server resolves the name and that every app answers
  through it with a valid certificate. If the name does not resolve to a private address, it
  explains that the router blocks such names and what to change.
- R9 Without a name, everything works as in v0.1.

## What the user must know
- The name and its private address are public, and the certificate is in public records. The list
  of apps is not in them.
- DuckDNS is free and run by others. If it closes, the names stop and R7 remains.

## Out of scope
- One's own domain: a second PR of this step, starting with Cloudflare.
- Access from outside home, AdGuard Home, and certificates of our own authority.

## Acceptance criteria
- [ ] R2, R3, R5 Tests against a fake DuckDNS and a local ACME server (Pebble): first
  certificate, renewal, wrong token, and DuckDNS or the authority down.
- [ ] R1, R3, R8 Lab: a real name, first with the staging authority and then the real one.
- [ ] R8 From Marcos's PC and phone: every app opens by name with a padlock.
- [ ] R6, R7, R9 Lab: port 443 taken; the old addresses; a server without a name.

## Checked before writing this
On 2026-12-22 Marcos's PC resolved public names that point to private addresses, both with its
usual DNS and asking the router. The PC had a VPN on, so R8 still has to be seen from the phone.

## Open questions
- None. Marcos approved it on 2026-12-22 and creates the DuckDNS name.
