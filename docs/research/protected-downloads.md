# Protected downloads: what was tried

Spec: [protected-downloads](../specs/protected-downloads.md).

## How the downloads are held
- `qbittorrent` has no network of its own when it is not open: it shares that of the `vpn` service
  (Gluetun), and the other apps reach it by the same name, as an alias of `vpn`.
- With a VPN, the downloads do not start before `tun0` is there, which Gluetun makes after its
  firewall. Gluetun does not take its firewall down when it ends.
- While nothing is chosen, `vpn` has no VPN: it takes away the way out and drops what is left, and the
  downloads wait for that.
- Gluetun reads the keys from a file mounted in it, so they are not in `compose.yaml` nor in the
  environment. With its usual logs it writes pieces of the key, so it only says warnings.

## Looking at what leaves
`scripts/lab/leaks.sh` runs the generated settings in a throwaway machine with Docker, with a
WireGuard server of its own, and looks with tcpdump at the network of the apps and at the names asked.
Tried on 2026-12-31 with Gluetun 3.41.4 and the pinned qBittorrent, with WireGuard in userspace.

| What happens | Packets out of the VPN |
| --- | --- |
| Open, to see that looking works | 13 |
| Nothing chosen | 0 |
| From the start, with the VPN | 0 |
| The VPN's server goes away | 0 |
| The VPN's container stops, is killed, or its process dies | 0 |
| Docker restarts | 0 |
| The containers are made anew | 0 |
| From inside: IPv6, the other way out, Docker's names | 0 |

**When the VPN's container starts again, the downloads stay without any network** until they are
started again too: nothing leaks, but nothing downloads. Docker does not do it by itself, so Odiseus
has to.

## Not tried
- A company's VPN: there is no account. The files of Proton VPN, AirVPN and Mullvad, the port that
  Proton opens and the names they give to their servers are untried.
- The kernel's WireGuard, which Ubuntu Server has, and the server restarting for real.
