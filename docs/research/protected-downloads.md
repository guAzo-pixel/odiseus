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
WireGuard server of its own, and looks with tcpdump at everything that goes out of the network of the
apps, whatever address it says it has, and at the names asked. A download by TCP and one by UDP are
started to a server that answers before the VPN is cut; the script does not check that they last
through the cuts. Tried on 2026-12-31 with Gluetun 3.41.4 and the
pinned qBittorrent, with WireGuard in userspace.

| What happens | Packets out of the VPN |
| --- | --- |
| Open, to see that looking works | 13 |
| Nothing chosen | 0 |
| From the start, with the VPN | 0 |
| The VPN's server goes away three times and comes back | 0 |
| The VPN's container stops, is killed, or its process dies | 0 |
| Docker restarts | 0 |
| The containers are made anew | 0 |
| From inside: the other way out, Docker's names | 0 |

**When the VPN's container starts again, the downloads stay without any network** until they are
started again too: nothing leaks, but nothing downloads. Docker does not do it by itself, so Odiseus
has to.

Gluetun lets what is already open go out by any way, and while it connects again it adds its address
before its route. So the address of the VPN is only let out by `tun0` (`downloads.rules`). The lab was
not run without that rule, so it does not prove that the gap can be seen.

## The commands, in a real installation
Tried on 2026-12-31 in a throwaway machine (Ubuntu 24.04 told to be 26.04, the package's own images,
the lab's VPN): a new installation waits, `downloads protect` with a port, `unprotected` and `stop`,
the port in qBittorrent, no key in `compose.yaml`, the state or the logs, the VPN's container started
again and then `name care`, a `compose.override.yaml` that takes the downloads out, and a backup.

- `docker compose config` fails during a first installation, as some env files are not there yet: the
  check reads it with `--no-env-resolution`.
- Once, just after the VPN's container was made again, Radarr could not reach the downloads and the
  installation stopped there. It did not happen again, so the cause is not known: the commands try
  once more.

## Not tried
- A company's VPN: there is no account. The files of Proton VPN, AirVPN and Mullvad, the port that
  Proton opens and the names they give to their servers are untried.
- The port that Proton opens, the two addresses (the lab has no internet, so neither the stop when they
  go out by the home), a notice on a phone, a
  restore on another server, and `remove`, as the lab had one package.
- IPv6: the lab machine has none. The downloads do not start if their network has a way out by it.
- The kernel's WireGuard, which Ubuntu Server has, and the server restarting for real.
