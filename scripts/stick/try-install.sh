#!/bin/sh
# Installs with the trial image in a simulated computer, and starts the installed disk without the stick
# (spec: docs/specs/usb-install.md, R13 to R19). The other disk is another Odiseus, the hardest neighbour: the same
# image, that must not change nor be the one that starts.
# Usage: sudo sh scripts/stick/try-install.sh <folder with some 15 GB free> <uefi|bios>
# It needs internet, and the same programs as try.sh.
set -eu
here=$(realpath "$(dirname "$0")")
image=$(realpath "$here/../../dist/odiseus-usb-trial.img")
way=$2
mkdir -p "$1"
cd "$1"
bad=0
is() { if [ "$2" = "$3" ]; then echo "ok   $1"; else echo "BAD  $1: wanted «$2», got «$3»"; bad=$((bad + 1)); fi; }
# drive <name> <disks> <step>...
drive() {
    name=$1 with=$2
    shift 2
    # shellcheck disable=SC2086
    if LIMIT=3000 python3 "$here/drive.py" "$image" "$PWD" "$way" 3700 $with -- "$@" > "$name.txt" 2>&1; then
        echo "ok   $name"
    else
        cat "$name.txt"
        bad=$((bad + 1))
    fi
}
to_the_word='see:Soy Odiseus|keys:\n|see:pero justo|keys:\n'
install() {
    name=$1 with=$2 first=$3
    IFS='|'
    # shellcheck disable=SC2086
    set -- $to_the_word $first
    unset IFS
    drive "$name" "$with" "$@" 'keys:borrar\n' "see:Voy a por mis cosas" "see:Me estoy instalando" "see:Ya estoy en casa" photo:end \
        "gone:STICK" "wait:3" 'keys:\n' "wait:5" "ended:"
}
# What the installed system says of itself when it starts, by the serial port.
say() {
    loop=$(losetup -Pf --show "$1.disk")
    udevadm settle
    mkdir -p root
    mount "$(lsblk -nrpo NAME,PARTLABEL "$loop" | awk '$2=="odiseus"{print $1}')" root
    cat > root/etc/systemd/system/say.service <<'S'
[Unit]
After=multi-user.target systemd-networkd-wait-online.service
Wants=systemd-networkd-wait-online.service
[Service]
Type=oneshot
ExecStart=/bin/sh -c 'echo BEGIN; findmnt -no UUID /; cat /etc/hostname; uname -r; networkctl --no-legend; ls /sys/class/net; ss -ltunH; systemctl --failed --no-legend; df -h /; apt-config dump APT::Periodic::Unattended-Upgrade; dpkg-query -W linux-firmware openssh-server; grep -c "^[^:]*:[^!*]" /etc/shadow; odiseus --version; echo END'
StandardOutput=tty
StandardError=tty
TTYPath=/dev/ttyS0
[Install]
WantedBy=graphical.target
S
    mkdir -p root/etc/systemd/system/graphical.target.wants
    ln -sf /etc/systemd/system/say.service root/etc/systemd/system/graphical.target.wants/say.service
    umount root
    losetup -d "$loop"
}
uuid_of() {
    loop=$(losetup -Pf --show "$1.disk")
    udevadm settle
    blkid -p -o value -s UUID "$(lsblk -nrpo NAME,PARTLABEL "$loop" | awk '$2=="odiseus"{print $1}')"
    losetup -d "$loop"
}

if [ ! -e other.disk ]; then
    truncate -s 40G other.disk
    install the-other other:OTHER1:hdd "see:buen sitio|keys:1|see:se va a borrar"
    chmod a-w other.disk
fi
rm -f new.disk
truncate -s 50G new.disk
sha256sum other.disk > before.txt
install the-new "other:OTHER1:hdd new:NEWNEW1:ssd" "see:Aquí ya vivo yo|keys:2|see:buen sitio|see:En el 2 ya vivo yo|keys:1|see:se va a borrar"
is "the other disk did not change" "" "$(sha256sum other.disk | diff before.txt - || true)"
say new
# The other one is before it, and is the same system.
STICK=no drive start "other:OTHER1:hdd new:NEWNEW1:ssd:first" "serial:END" photo:started
sed -n '/^BEGIN/,/^END/p' serial.log
is "it started from its own disk" "$(uuid_of new)" "$(tr -d '\r' < serial.log | sed -n '/^BEGIN/{n;p}')"
# From outside, only the answers to its own questions of the network (DHCP, the name of the machine) and the clock.
is "nobody can enter it" "" "$(tr -d '\r' < serial.log | sed -n '/^BEGIN/,/^END/p' | awk '($1=="tcp"||$1=="udp") && $5 !~ /^(127\.|\[::1\])/ && $5 !~ /:(68|546)$/')"
is "no service failed" "" "$(tr -d '\r' < serial.log | sed -n '/^BEGIN/,/^END/p' | grep -E ' failed ' || true)"
is "it puts its updates in" 1 "$(grep -c 'Unattended-Upgrade "1"' serial.log)"
drive again "new:NEWNEW1:ssd" "see:Soy Odiseus" 'keys:\n' "see:pero justo" 'keys:\n' "see:Aquí ya vivo yo" 'keys:\n' "see:No he tocado nada"
[ $bad = 0 ] || { echo "$bad wrong"; exit 1; }
echo "all right"
