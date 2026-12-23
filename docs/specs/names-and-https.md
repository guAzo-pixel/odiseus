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
  that address changes. It refuses a public address, because the name must lead nowhere from
  outside, and the address of a VPN, which nobody at home reaches.
- R3 Two certificates from Let's Encrypt, one for `NAME.duckdns.org` and one for
  `*.NAME.duckdns.org`, validated through DNS. DuckDNS holds one TXT value at a time, so they are
  asked for one after the other, and the value is removed at the end.
- R4 Odiseus gets the certificate itself and gives Caddy the files. Caddy stays the official
  image: its DuckDNS module would need an image built by somebody else, or by us for every
  version.
- R5 A systemd timer looks every ten minutes, only at this server. It goes outside when the address
  changed, or when a third of a certificate's life is left. A failure keeps the old certificate
  working, waits six hours before asking for another, and `odiseus doctor` says why it failed and
  when a certificate is near its end. A person who runs `name set` does not have to wait.
- R6 Only Caddy publishes ports: 443 is added, and 80 only to redirect to HTTPS. If something else
  uses them, Odiseus says what and changes nothing.
- R7 **The addresses with IP and port still work**, because the names need the internet and
  DuckDNS to be up. Odiseus says that those are not encrypted.
- R8 After the setup, Odiseus checks that the server resolves the name and that every app answers
  through it with a valid certificate. If the name does not resolve to a private address, it
  explains that the router blocks such names and what to change.
- R10 `odiseus name off` undoes it, and has to come before another name. Any of these commands, if
  it is cut, carries on when it is repeated. After restoring a backup on another server, the name stays with
  the old one until `odiseus name set` is run on the new one; the token is already there.
- R11 **One's own domain, at Cloudflare.** The user chooses a name under it, such as
  `home.example.com`, and gives a token that can only change the DNS of that domain. Odiseus adds
  that name and `*.home.example.com`, with a comment that says they are its own, and only changes
  or deletes those. Another server of the user can take the name with `name set`; after that,
  `name off` on the old one leaves it alone. If the name already leads somewhere, it refuses before changing anything, so a
  website at the domain is never touched. It only looks at those two names: a record for
  `*.example.com` stops counting under `home.example.com`, and one that the user has for
  `jellyfin.home.example.com` still wins. The rest is as with DuckDNS.
- R9 Without a name, everything works as in v0.1.

## What the user must know
- The name and its private address are public, and the certificate is in public records. The list
  of apps is not in them.
- DuckDNS is free and run by others. If it closes, the names stop and R7 remains.

## Out of scope
- Other companies for one's own domain: only Cloudflare for now.
- Access from outside home, AdGuard Home, and certificates of our own authority.

## Acceptance criteria
- [x] R2, R3, R5 Tests against a fake DuckDNS and a local ACME server (Pebble): first
  certificate, renewal, wrong token, and DuckDNS or the authority down.
- [x] R1, R3, R8 Lab: a real name with the real authority. The staging one was not used: the local
  one of the tests had taken its place.
- [x] R11 Tests and lab against a fake Cloudflare: a name in use, a wrong token, set, and off.
- [ ] R11 A real domain at Cloudflare.
- [ ] R8 From Marcos's PC and phone: every app opens by name with a padlock.
- [x] R6, R7, R9 Lab: port 443 taken; the old addresses; a server without a name.

## Checked before writing this
On 2026-12-22 Marcos's PC resolved public names that point to private addresses, both with its
usual DNS and asking the router. The PC had a VPN on, so R8 still has to be seen from the phone.

## Open questions
- None. Marcos approved it on 2026-12-22 and creates the DuckDNS name.
