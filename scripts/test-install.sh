#!/bin/sh
# Checks dist/install.sh on this machine, without the network. Needs sudo; it leaves
# /usr/local/bin/odiseus in place.
set -eu
cd "$(dirname "$0")/.."
good="file://$PWD/dist"
bad=$(mktemp -d)
trap 'rm -rf "$bad"' EXIT

sudo rm -f /usr/local/bin/odiseus
if ODISEUS_URL="$good" sh dist/install.sh; then echo 'ran without root'; exit 1; fi

# A file that is not the released one changes nothing.
cp dist/odiseus-linux-amd64.tar.gz "$bad/"
echo x >> "$bad/odiseus-linux-amd64.tar.gz"
if sudo env ODISEUS_URL="file://$bad" sh dist/install.sh; then echo 'took a bad file'; exit 1; fi
[ ! -e /usr/local/bin/odiseus ]

# Nor does an installer cut at any line.
lines=$(wc -l < dist/install.sh)
n=1
while [ "$n" -lt "$lines" ]; do
    head -n "$n" dist/install.sh | sudo env ODISEUS_URL="$good" sh >/dev/null 2>&1 || true
    if [ -e /usr/local/bin/odiseus ]; then echo "a cut at line $n installed it"; exit 1; fi
    n=$((n + 1))
done

# As the README says, and again over the old one.
sudo env ODISEUS_URL="$good" sh < dist/install.sh
sudo env ODISEUS_URL="$good" sh < dist/install.sh
[ "$(stat -c '%U %a' /usr/local/bin/odiseus)" = 'root 755' ]
[ -z "$(find /usr/local/bin -name '.odiseus*')" ]
odiseus package check multimedia
echo 'install.sh: ok'
