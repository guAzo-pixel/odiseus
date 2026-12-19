# 0006: Local DNS with AdGuard Home

Date: 2026-12-19

## Decision
Odiseus runs AdGuard Home in a container and gives every service an automatic local name.

## Why
- Any device on the home network can reach services by name instead of IP and port.

## Cost
- Devices must use AdGuard as their DNS. Many ISP routers do not allow changing it, so Odiseus needs fallbacks (DNS through the VPN, mDNS, AdGuard as DHCP server, or manual setup per device). Still to be decided.
