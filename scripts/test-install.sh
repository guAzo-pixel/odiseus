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

# Nor a second one at the same time.
if sudo flock /run/odiseus-install.lock env ODISEUS_URL="$good" sh dist/install.sh; then echo 'two at once'; exit 1; fi
[ ! -e /usr/local/bin/odiseus ]

# With an app update half done, the installed program stays. Only where there is no server.
if [ ! -e /srv/odiseus/state/odiseus.db ]; then
    sudo mkdir -p /srv/odiseus/state
    sudo touch /srv/odiseus/state/odiseus.db
    printf '%s\n' '#!/bin/sh' "echo '! UNFINISHED: the update of \`radarr\` to x did not finish.'" > "$bad/old"
    sudo install -m 755 "$bad/old" /usr/local/bin/odiseus
    if said=$(sudo env ODISEUS_URL="$good" sh dist/install.sh 2>&1); then echo 'updated over half'; exit 1; fi
    echo "$said" | grep -q 'sudo odiseus update radarr /srv/odiseus/state/update-package --rollback'
    sudo cmp -s "$bad/old" /usr/local/bin/odiseus
    printf '#!/bin/sh\necho busy >&2\nexit 1\n' > "$bad/old"
    sudo install -m 755 "$bad/old" /usr/local/bin/odiseus
    if sudo env ODISEUS_URL="$good" sh dist/install.sh; then echo 'updated while busy'; exit 1; fi
    sudo env ODISEUS_ANYWAY=1 ODISEUS_URL="$good" sh dist/install.sh
    sudo rm /srv/odiseus/state/odiseus.db /usr/local/bin/odiseus
fi

# As the README says, and again over the old one.
sudo env ODISEUS_URL="$good" sh < dist/install.sh
sudo env ODISEUS_URL="$good" sh < dist/install.sh
[ "$(stat -c '%U %a' /usr/local/bin/odiseus)" = 'root 755' ]
[ -z "$(find /usr/local/bin -name '.odiseus*')" ]
odiseus package check multimedia

# The service answers, only to root, and runs a job.
ask() { sudo curl -fsS --max-time 30 --unix-socket /run/odiseus/odiseus.sock "$@"; echo; }
ask http://odiseus/v1/health
if curl -s --unix-socket /run/odiseus/odiseus.sock http://odiseus/v1/health; then
    echo 'answers without root'
    exit 1
fi
id=$(ask --json '{"do":"doctor"}' http://odiseus/v1/jobs | sed 's/^{"id":\([0-9]*\),.*/\1/')
n=0
until ask "http://odiseus/v1/jobs/$id" | grep -q '"state":"\(done\|failed\)"'; do
    n=$((n + 1))
    [ "$n" -lt 60 ] || { echo 'the job does not end'; exit 1; }
    sleep 1
done
echo 'install.sh: ok'
