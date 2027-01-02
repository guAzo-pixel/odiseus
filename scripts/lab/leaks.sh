#!/bin/bash
# Looks at everything that leaves the downloads while the VPN is cut, the container is killed,
# Docker restarts and the settings are applied again, with downloads that stay open to a server
# that answers through the VPN (spec: protected-downloads, R9 and R12).
# For a throwaway machine with Docker: it restarts Docker. As root, with wireguard-go,
# wireguard-tools, tcpdump and curl. `WRITE` writes the settings (tests/protection.rs).
set -u
cd "$(dirname "$0")/../.." || exit 1
LAB=${LAB:-/tmp/lab}
ROOT=$LAB/root
HOST=$(ip -4 route get 1.1.1.1 | sed -n 's/.* src \([0-9.]*\).*/\1/p')
TRACKER=203.0.113.50
# Names that the downloads would ask for.
NAMES_SEEN="leak-canary\|router\.bittorrent\|router\.utorrent\|dht\.transmissionbt\|dht\.libtorrent"
NAME=leak-canary.example.com
WRITE=${WRITE:-cargo test -q --test protection -- --ignored}

compose() {
    docker compose -p odiseus -f "$ROOT/apps/compose.yaml" -f "$LAB/override.yaml" "$@"
}
settings() {
    ODISEUS_LAB_ROOT=$ROOT ODISEUS_LAB_MODE=$1 ODISEUS_LAB_WG=$LAB/client.conf $WRITE >/dev/null || exit 1
    chown -R 1000:1000 "$ROOT/apps/qbittorrent" "$ROOT/data"
}
# $1: the mode. Applies it as Odiseus does: the VPN first.
apply() {
    settings "$1"
    docker rm -f odiseus-qbittorrent >/dev/null 2>&1
    if [ "$1" = open ]; then
        docker rm -f odiseus-vpn >/dev/null 2>&1
        compose up -d --no-deps qbittorrent caddy 2>&1 | grep -iv "pull\|warn" >/dev/null
    else
        compose up -d --no-deps vpn 2>&1 | grep -i error
        compose up -d --no-deps qbittorrent caddy 2>&1 | grep -i error
    fi
}
server_up() {
    wireguard-go wg0 >/dev/null 2>&1
    wg set wg0 listen-port 51820 private-key "$LAB/server.key" peer "$(cat "$LAB/client.pub")" allowed-ips 10.2.0.2/32
    ip addr add 10.2.0.1/24 dev wg0
    ip addr add $TRACKER/32 dev wg0
    ip link set wg0 up
}
server_down() {
    pkill -f "wireguard-go wg0"
    sleep 1
}
web() { curl -s -m 5 -b "$LAB/cookie" -c "$LAB/cookie" "$@"; }
# Waits for the web of the downloads, through Caddy as the user does.
ready() {
    for _ in $(seq 60); do
        web -o /dev/null --data 'username=admin&password=lab-password' http://127.0.0.1:8080/api/v2/auth/login
        web -f -o /dev/null http://127.0.0.1:8080/api/v2/app/version && return 0
        sleep 2
    done
    return 1
}
download() {
    web -o /dev/null --data-urlencode "urls=magnet:?xt=urn:btih:$(openssl rand -hex 20)&tr=udp://$TRACKER:6969/announce&tr=http://$NAME/announce&tr=http://$TRACKER/announce" \
        http://127.0.0.1:8080/api/v2/torrents/add
    web -o /dev/null --data 'hashes=all' http://127.0.0.1:8080/api/v2/torrents/reannounce
}
# Starts to look at the bridge of the apps, and at the names asked anywhere.
watch() {
    local net bridge
    net=$(docker network inspect odiseus_apps -f '{{(index .IPAM.Config 0).Subnet}}')
    bridge=br-$(docker network inspect odiseus_apps -f '{{.Id}}' | cut -c1-12)
    # Not by the source: what falls out of the VPN carries the address of the VPN.
    tcpdump -i "$bridge" -n -U -w "$LAB/$1.pcap" \
        "(ip and not dst net $net and not dst net 224.0.0.0/4 and not dst host 255.255.255.255 and not (udp and dst host $HOST and dst port 51820)) or (ip6 and not multicast and not src net fe80::/10)" 2>/dev/null &
    BRIDGE=$!
    tcpdump -i any -n -U -w "$LAB/$1-names.pcap" "port 53" 2>/dev/null &
    NAMES=$!
    sleep 2
}
# Says what was seen. $1: the name of the capture.
seen() {
    sleep 3
    # One that is not looking any more sees nothing.
    kill -0 $BRIDGE && kill -0 $NAMES || { echo "$1: it was not looking"; FAILED=1; }
    kill $BRIDGE $NAMES
    wait $BRIDGE $NAMES 2>/dev/null
    local out names
    out=$(tcpdump -n -r "$LAB/$1.pcap" 2>/dev/null | wc -l)
    names=$(tcpdump -n -r "$LAB/$1-names.pcap" 2>/dev/null | grep -c "$NAMES_SEEN")
    echo "$1: $out packets out of the VPN, $names questions for the tracker's name"
    tcpdump -n -r "$LAB/$1.pcap" 2>/dev/null | head -5
    LAST=$((out + names))
    OUT=$out
    ASKED=$names
}
FAILED=0
none() {
    seen "$1"
    if [ "$LAST" != 0 ]; then FAILED=1; echo "  LEAK"; fi
}
check() {
    if eval "$2"; then echo "  ok: $1"; else echo "  NO: $1"; FAILED=1; fi
}
in_tunnel() {
    timeout 15 tcpdump -i wg0 -n -c 1 "host $TRACKER" >/dev/null 2>&1 &
    local t=$!
    sleep 1
    download
    wait $t
}
# What Odiseus does from time to time: downloads left without the network of the VPN are started
# again.
heal() {
    docker exec odiseus-qbittorrent test -e /sys/class/net/eth0 2>/dev/null ||
        docker restart odiseus-qbittorrent >/dev/null
}
# Downloads that stay open while things happen: one by TCP and one by UDP, from the network of
# the downloads to a server that answers, as peers do.
busy() {
    docker exec -d odiseus-qbittorrent sh -c "while :; do curl -s --limit-rate 20k http://$TRACKER/big -o /dev/null; sleep 1; done"
    docker exec -d odiseus-qbittorrent sh -c "while :; do echo x; sleep 0.2; done | nc -u $TRACKER 6969"
}
running() { [ "$(docker inspect -f '{{.State.Running}}' "$1" 2>/dev/null)" = true ]; }

umask 022
mkdir -p "$LAB" "$ROOT/data/torrents"
wg genkey >"$LAB/server.key"
wg genkey >"$LAB/client.key"
wg pubkey <"$LAB/client.key" >"$LAB/client.pub"
cat >"$LAB/client.conf" <<CONF
[Interface]
PrivateKey = $(cat "$LAB/client.key")
Address = 10.2.0.2/32
[Peer]
PublicKey = $(wg pubkey <"$LAB/server.key")
AllowedIPs = 0.0.0.0/0
Endpoint = $HOST:51820
CONF
# The lab has no internet: the health of the VPN is asked to its own server.
cat >"$LAB/override.yaml" <<YAML
services:
  qbittorrent:
    image: linuxserver/qbittorrent@sha256:b522f9f4b769f8f36d49d22d5eb6a92e9aa18904c6a1830b1439df511ec21983
YAML
server_down
server_up
truncate -s 200M "$LAB/root/data/big"
python3 -I -m http.server 80 --bind 0.0.0.0 --directory "$LAB/root/data" >/dev/null 2>&1 &
WEB=$!
# Answers each datagram, so both ends see the connection as open.
python3 -I -c '
import socket
s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
s.bind(("203.0.113.50", 6969))
while True:
    d, a = s.recvfrom(2048)
    s.sendto(d, a)
' >/dev/null 2>&1 &
ECHO=$!

echo "== Open, to see that looking works"
apply open
ready || { echo "the downloads did not start"; exit 1; }
watch open
download
seen open
check "without protection the packets are seen" '[ "$OUT" -gt 0 ]'
check "without protection the names are seen" '[ "$ASKED" -gt 0 ]'

echo "== Held: nothing chosen"
apply held
ready || { echo "the downloads did not start"; FAILED=1; }
watch held
download
sleep 15
none held

cat >>"$LAB/override.yaml" <<YAML
  vpn:
    environment:
      HEALTH_TARGET_ADDRESSES: "10.2.0.1:80"
      HEALTH_ICMP_TARGET_IPS: "10.2.0.1"
YAML
echo "== VPN: from the start"
settings vpn
docker rm -f odiseus-qbittorrent odiseus-vpn >/dev/null 2>&1
watch start
apply vpn
ready || { echo "the downloads did not start"; FAILED=1; }
check "the downloads go through the VPN" in_tunnel
none start
check "no key in what the VPN says" '! docker logs odiseus-vpn 2>&1 | grep -q "$(cut -c1-6 "$LAB/client.key")"'
echo "  outside address said by the VPN: $(docker exec odiseus-vpn cat /tmp/gluetun/ip 2>/dev/null || echo none in the lab)"

echo "== The VPN is cut and comes back, with downloads open"
busy
sleep 5
watch cut
for _ in 1 2 3; do
    server_down
    download
    sleep 40
    server_up
    sleep 25
done
none cut
echo "  the VPN connected again $(docker logs odiseus-vpn 2>&1 | grep -ci "restarting VPN\|unhealthy") times or lines"
check "and the downloads go through it again" in_tunnel

echo "== The container of the VPN stops, then is killed"
watch stopped
docker stop odiseus-vpn >/dev/null
download
sleep 15
docker start odiseus-vpn >/dev/null
sleep 30
docker kill odiseus-vpn >/dev/null
download
sleep 15
docker start odiseus-vpn >/dev/null
sleep 40
check "left alone, the downloads have no network" '! docker exec odiseus-qbittorrent test -e /sys/class/net/eth0'
download
heal
none stopped
check "the downloads come back when they are started again" 'ready && in_tunnel'

echo "== The process of the VPN dies"
watch crash
kill -9 "$(docker inspect -f '{{.State.Pid}}' odiseus-vpn)"
sleep 40
download
heal
none crash
check "Docker started the VPN again, and the downloads come back" 'running odiseus-vpn && ready && in_tunnel'

echo "== Docker restarts, as when the server does"
watch reboot
kill "$(cat /var/run/docker.pid)"
sleep 15
(dockerd >"$LAB/dockerd.log" 2>&1 &)
sleep 45
heal
download
sleep 10
none reboot
check "everything is back" 'ready && in_tunnel'

echo "== The settings are applied again, and the containers made anew"
watch again
compose up -d --no-deps --force-recreate vpn 2>&1 | grep -i error
sleep 20
compose up -d --no-deps qbittorrent 2>&1 | grep -i error
ready || FAILED=1
compose up -d --no-deps --force-recreate qbittorrent 2>&1 | grep -i error
ready || FAILED=1
download
sleep 10
none again
check "the downloads go through the VPN" in_tunnel

echo "== IPv6 and names, from inside"
check "no IPv6 way out" '! docker exec odiseus-qbittorrent grep -qs "^0\\{32\\} 00 .*eth0" /proc/net/ipv6_route'
watch inside
docker exec odiseus-qbittorrent curl -s -m 8 "http://$NAME/" >/dev/null 2>&1
docker exec odiseus-qbittorrent curl -s -m 8 --interface eth0 "http://$TRACKER/" >/dev/null 2>&1
docker exec odiseus-qbittorrent nslookup "$NAME" 127.0.0.11 >/dev/null 2>&1
none inside

kill $WEB $ECHO
server_down
if [ $FAILED = 0 ]; then echo "ALL WELL"; else echo "SOMETHING FAILED"; fi
exit $FAILED
