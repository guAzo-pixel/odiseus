# How the tunnel reaches the apps

Tried on 2026-12-23 on the lab VM with Tailscale 1.106.6, against a control server of our own
(Headscale 0.29.9) and the public relays. One container was the server and another, in a network
that could not see it, the phone.

## What was found
- **The same address works at home and away.** The name of the server points to its address at home,
  such as 192.168.1.46. If the tunnel announces only that address (`/32`), the phone sends it through
  the tunnel wherever it is, and the certificate, the passkeys and the address in the Immich app stay
  the same.
- **The tunnel does not need the network of the server.** It runs in a container with a network of
  its own, a read-only disk and forwarding off. Its two permissions, `NET_ADMIN` and `NET_RAW`, only
  hold inside that network.
- **Only port 443 is reachable.** What arrives for it is handed to Caddy. SSH, the ports of the apps and
  the other machines of the home did not answer.
- **Caddy knows which device it is.** `tailscale serve --tcp=443 --proxy-protocol=2` tells it the
  address of the device in the tunnel (100.x). Steps 3 and 4 need this.
- It goes on after restarting the container and after making it again.

## What to take care of
- Ubuntu 26.04 lacks the old `iptables`: it needs `TS_DEBUG_FIREWALL_MODE=nftables`.
- The start script of the official image insists on turning forwarding on, so `tailscaled` is started
  directly. It then complains that forwarding is off, which here is what we want.
- Whoever can speak that protocol to Caddy can say it is any device. Only the tunnel may reach that
  door, never the apps.
- A second Caddy inside the network of the tunnel also worked, but it was cut off whenever the tunnel
  restarted.

## What Tailscale says
- iPhone, Android, Windows and macOS accept announced addresses by themselves; Linux has to be told
  ([subnet routers](https://tailscale.com/docs/features/subnet-routers)). The owner approves the
  address once on their website.
- A machine that is *shared* does not carry announced addresses. The family has to be *invited* to
  the network instead ([sharing](https://tailscale.com/docs/features/sharing),
  [inviting or sharing](https://tailscale.com/docs/reference/inviting-vs-sharing)).
- A device has to sign in again every 180 days unless that is turned off for it
  ([key expiry](https://tailscale.com/docs/features/access-control/key-expiry)).

## Not tried
The real Tailscale service, a real phone with mobile data, and an iPhone.
