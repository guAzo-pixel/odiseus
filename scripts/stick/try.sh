#!/bin/sh
# Starts the trial image in simulated computers with different disks, and checks what it says of each one and that no
# disk changed (spec: docs/specs/usb-install.md, R3, R5, R8 to R12).
# Usage: sudo sh scripts/stick/try.sh <folder with some 3 GB free>
# Needs qemu-system-x86, ovmf, ntfs-3g, cryptsetup-bin, mdadm, lvm2, gdisk and jq.
set -eu
here=$(realpath "$(dirname "$0")")
image=$(realpath "$(dirname "$0")/../../dist/odiseus-usb-trial.img")
mkdir -p "$1"
cd "$(mktemp -d "$1/try.XXXXXX")"
echo "in $PWD"
trap 'rm -f ./*.disk vars.fd orders before.txt after.txt vmlinuz initrd; [ -z "${loop:-}" ] || losetup -d "$loop" 2>/dev/null || true' EXIT
bad=0

new() { rm -f "$1.disk"; truncate -s "${2:-40G}" "$1.disk"; }
table() { new "$1"; sgdisk -n1:2048:+"$2" -t1:"$3" "$1.disk" >/dev/null; loop=$(losetup -Pf --show "$1.disk"); }
# One line for each disk: a sum of every block that is not zeros, and its place. How the file is kept does not count.
sum_of() {
    python3 - ./*.disk <<'P'
import hashlib, os, sys
for name in sys.argv[1:]:
    total, at = hashlib.sha256(), 0
    with open(name, "rb", 0) as f:
        size = os.fstat(f.fileno()).st_size
        while at < size:
            try:
                at = os.lseek(f.fileno(), at, os.SEEK_DATA) // 4096 * 4096
                end = os.lseek(f.fileno(), at, os.SEEK_HOLE)
            except OSError:
                break
            while at < end:
                block = os.pread(f.fileno(), 4096, at)
                if block.strip(b"\0"):
                    total.update(at.to_bytes(8, "little") + block)
                at += 4096
    print(name, size, total.hexdigest())
P
}
done_() { sync; losetup -d "$loop"; loop=; }

new blank
new blank2
new small 8G
# Some photos in the middle, and nothing that says so.
new noise; dd if=/dev/urandom of=noise.disk bs=1M count=100 seek=9000 conv=notrunc status=none
new hidden; dd if=/dev/urandom of=hidden.disk bs=1M count=64 conv=notrunc status=none
new halftable; sgdisk -n1:0:0 halftable.disk >/dev/null; dd if=/dev/zero of=halftable.disk bs=512 count=34 conv=notrunc status=none
table windows 2G 0700
mkfs.ntfs -q -Q "${loop}p1"; mkdir -p mnt; ntfs-3g "${loop}p1" mnt; mkdir mnt/Windows; dd if=/dev/urandom of=mnt/foto.jpg bs=1M count=300 status=none; umount mnt; done_
table linux 2G 8300; mkfs.ext4 -q "${loop}p1"; mount "${loop}p1" mnt; dd if=/dev/urandom of=mnt/foto.jpg bs=1M count=200 status=none
# As a cut would leave it: with its journal pending.
sync; cp --sparse=always linux.disk cut.disk; umount mnt; done_
table locked 1G 8300; echo trial | cryptsetup luksFormat -q --pbkdf-force-iterations 1000 --pbkdf pbkdf2 "${loop}p1" -; done_
table raid 1G fd00; mdadm --create /dev/md/odi-trial --run --level=1 --raid-devices=2 --metadata=1.2 "${loop}p1" missing >/dev/null 2>&1; mdadm --stop /dev/md/odi-trial >/dev/null 2>&1; done_
table lvm 1G 8e00; pvcreate -q -y "${loop}p1" >/dev/null; done_
table together 1G 8300; new other; mkfs.btrfs -q -f "${loop}p1" other.disk; done_
# Another live system on a disk: it must not be the one that starts.
table decoy 1G 8300; mkfs.ext4 -q "${loop}p1"; mount "${loop}p1" mnt; mkdir mnt/live; echo no > mnt/live/filesystem.squashfs; umount mnt; done_
table dynamic 1G 5808C8AA-7E8F-42E0-85D2-E1E90434CFB3; done_
# To start without the stick, as when it takes long to appear.
loop=$(losetup -rPf --show "$image"); mount -o ro "${loop}p2" mnt; cp mnt/live/vmlinuz mnt/live/initrd .
line=$(sed -n 's/^ *linux [^ ]* //p' mnt/boot/grub/grub.cfg | head -1); umount mnt; done_
rmdir mnt
mkfifo orders

# start <name> <uefi|bios|late> <memory> <disk:serial:bus>...
start() {
    name=$1 way=$2 memory=$3; shift 3
    set -- "$@"
    args="-device qemu-xhci,id=x -device ahci,id=h"
    n=0
    before=$(sum_of)
    for d in "$@"; do
        file=${d%%:*}; rest=${d#*:}; serial=${rest%%:*}; bus=${rest#*:}
        args="$args -drive if=none,id=d$n,format=raw,file=$file.disk"
        case $bus in
        ssd) args="$args -device ide-hd,drive=d$n,bus=h.$n,serial=$serial,rotation_rate=1" ;;
        hdd) args="$args -device ide-hd,drive=d$n,bus=h.$n,serial=$serial,rotation_rate=7200" ;;
        nvme) args="$args -device nvme,drive=d$n,serial=$serial" ;;
        usb) args="$args -device usb-storage,bus=x.0,drive=d$n,serial=$serial" ;;
        esac
        n=$((n + 1))
    done
    if [ "$way" = late ]; then
        set -- -kernel vmlinuz -initrd initrd -append "$line"
    else
        set --
        args="$args -device usb-storage,bus=x.0,drive=u,bootindex=0,serial=STICK"
    fi
    if [ "$way" = uefi ]; then
        cp /usr/share/OVMF/OVMF_VARS_4M.ms.fd vars.fd
        args="$args -global driver=cfi.pflash01,property=secure,value=on"
        args="$args -drive if=pflash,format=raw,unit=0,readonly=on,file=/usr/share/OVMF/OVMF_CODE_4M.ms.fd"
        args="$args -drive if=pflash,format=raw,unit=1,file=vars.fd"
    fi
    stick="usb-storage,bus=x.0,drive=u,serial=STICK"
    : > "$name.log"
    # shellcheck disable=SC2086
    timeout 400 qemu-system-x86_64 -machine q35,smm=on -cpu max -smp 3 -m "$memory" -display none -no-reboot \
        "$@" $args -drive if=none,id=u,format=raw,readonly=on,file="$image" \
        -monitor stdio -nic user -serial "file:$name.log" < orders >/dev/null &
    pid=$!
    exec 3> orders
    [ "$way" != late ] || { sleep 40; echo "device_add $stick" >&3; }
    while kill -0 $pid 2>/dev/null && ! grep -aq '^DONE' "$name.log"; do sleep 2; done
    kill $pid 2>/dev/null || true
    wait $pid 2>/dev/null || true
    exec 3>&-
    tr -d '\r' < "$name.log" | sed -n '/^BEGIN/,/^END/{//!p}' > "$name.json"
    sum_of > after.txt
    is "$name: nothing on the disks changed" "" "$(echo "$before" | diff - after.txt || true)"
    is "$name: it started" 1 "$(grep -ac '^DONE' "$name.log")"
    said=$(tr -d '\r' < "$name.log")
    is "$name: every disk is seen, and read-only" "$((n + 1)) 0" \
        "$(echo "$said" | grep -acE '^ro .*/dev/(sd[a-z]|nvme[0-9]n1)$') $(echo "$said" | grep -acE '^rw .*/dev/(sd|nvme)')"
    # loop0 is the system of the stick itself.
    is "$name: only the stick is mounted" 1 "$(echo "$said" | sed -n '/^MOUNTS/,/^SWAPS/p' | grep -avE '^/dev/loop0 ' | grep -ac '^/dev/')"
    is "$name: no swap, no groups" "" "$(echo "$said" | sed -n '/^SWAPS/,/^DONE/p' | grep -aE '^(/dev|md[0-9])' || true)"
    is "$name: the stick is not in the list" 0 "$(jq '[.disks[]|select(.serial=="STICK")]|length' "$name.json")"
}
is() { if [ "$2" = "$3" ]; then echo "ok   $1"; else echo "BAD  $1: wanted «$2», got «$3»"; bad=$((bad + 1)); fi; }
# says <start> <serial> <what jq shows of it> <wanted>
says() { is "$1: $2" "$4" "$(jq -c --arg s "$2" ".disks[]|select(.serial==\$s)|$3" "$1.json")"; }
chosen() { is "$1: what comes chosen" "$2" "$(jq -r 'if .suggested==null then "none" else .disks[.suggested].serial end' "$1.json")"; }
short='[.cannot,.blank,(.against|join("+"))]'

start one uefi 3700 blank:BLANK1:ssd windows:WIN001:hdd linux:LINUX1:nvme cut:CUT001:hdd locked:LOCK01:ssd blank2:USBDISK1:usb
chosen one BLANK1
says one BLANK1 "$short" '[null,"proved",""]'
says one WIN001 '[.against[0],.fast,.parts[0].kind,(.parts[0].used>300000000)]' '["has_things",false,"windows",true]'
says one LINUX1 '[.against[0],.parts[0].kind,(.parts[0].used>200000000)]' '["has_things","linux",true]'
says one CUT001 '[.against[0],.parts[0].kind,.parts[0].at_least]' '["has_things","linux",true]'
says one LOCK01 '[(.against|join("+")),.parts[0].kind]' '["has_things+locked","locked"]'
says one USBDISK1 "$short" '[null,"proved","outside"]'
is "one: the computer" '[4,true,true,"plugged"]' "$(jq -c '.computer|[.sold_as,.finds_faces,.uefi,.cable]' one.json)"

start two bios 3000 hidden:HIDE01:ssd noise:NOISE1:ssd halftable:HALF01:hdd raid:RAID01:ssd lvm:LVM001:ssd dynamic:DYN001:hdd
chosen two none
says two HIDE01 "$short" '[null,"cannot_tell","cannot_tell"]'
says two NOISE1 "$short" '[null,"cannot_tell","cannot_tell"]'
says two HALF01 '(.blank=="proved")' false
says two RAID01 .cannot '"group"'
says two LVM001 .cannot '"group"'
says two DYN001 .cannot '"group"'
is "two: started without UEFI" false "$(jq .computer.uefi two.json)"

start late late 3700 decoy:DECOY1:ssd cut:CUT001:ssd together:TOGE01:ssd
chosen late none
says late DECOY1 '.against[0]' '"has_things"'
says late TOGE01 .cannot '"group"'

start three uefi 3700 blank:SAME01:ssd blank2:SAME01:ssd small:SMALL1:ssd
chosen three none
is "three: two with the same number" '["same_serial","same_serial"]' "$(jq -c '[.disks[]|select(.serial=="SAME01")|.cannot]' three.json)"
says three SMALL1 .cannot '"too_small"'

start four bios 3700 blank:BLANK1:ssd blank2:BLANK2:ssd
chosen four none
is "four: as good" true "$(jq .tie four.json)"

# The questions, on their screens. Nothing that is pressed here may change a disk.
walk() {
    name=$1 way=$2 memory=$3 with=$4
    shift 4
    sum_of > before.txt
    # shellcheck disable=SC2086
    python3 "$here/drive.py" "$image" "$PWD" "$way" "$memory" $with -- "$@" > "$name.txt" || true
    is "$name: every step" "" "$(grep -A40 '^BAD' "$name.txt" || true)"
    sum_of > after.txt
    is "$name: nothing on the disks changed" "" "$(diff before.txt after.txt || true)"
}
enters='\n\n\n\n\n\n\n\n\n\n\n\n'
walk to-the-word uefi 3700 "windows:WIN001:hdd blank:BLANK1:ssd" "see:Soy Odiseus" 'keys:\n' "see:pero justo" 'keys:\n' "see:buen sitio" \
    "see:En el 2 vive tu Windows" "keys:2" "see:Aquí hay cosas" 'keys:\n' "see:buen sitio" "keys:1" "see:se va a borrar" "keys:$enters" \
    press:delete press:up press:home press:f1 "wait:2" "see:se va a borrar" 'keys:borra\n' "see:se va a borrar" "keys:<" "see:buen sitio"
walk all-with-things bios 3700 "windows:WIN001:hdd linux:LINUX1:ssd" "see:Soy Odiseus" "keys:2" "see:just about" "keys:$enters" \
    "see:All the disks have things" "keys:$enters" "see:All the disks have things" "keys:1" "see:There are things here"
walk little bios 1900 "blank:BLANK1:ssd" "see:Soy Odiseus" 'keys:\n' "see:tiene 2 GB y necesito 4" "keys:2" "see:A veces" 'keys:\n' "see:no quepo"
# The mouse, once its opening ends; and what happens when the browser is closed in the middle of the last question.
walk mouse bios 3700 "windows:WIN001:hdd blank:BLANK1:ssd" "see:Soy Odiseus" "click:11,37" "see:pero justo" 'keys:\n' "see:buen sitio" \
    "keys:1" "see:se va a borrar" "keys:borr" press:ctrl-w wait:15 "see:se va a borrar" "keys:$enters" "wait:2" "see:se va a borrar" "keys:<" "see:buen sitio"
# Pressed twice, it does not answer the question that comes after. And the browser killed, or that does not answer.
# And nothing of the stick listens to the network, except for the answers about its own address (DHCP).
open='ss -ltunH | grep -cvE "127\.0\.0\.|:(68|546) "'
walk twice bios 3700 "windows:WIN001:hdd blank:BLANK1:ssd" "see:Soy Odiseus" "run:(echo; echo OPEN\$($open)) > /dev/ttyS0" serial:OPEN0 'keys:\n' "see:pero justo" 'keys:\n' "see:buen sitio" \
    "keys:22" "see:Aquí hay cosas" "run:killall -9 cage" wait:10 "see:Aquí hay cosas" photo:killed 'keys:\n' "see:buen sitio"
walk frozen bios 3700 "windows:WIN001:hdd blank:BLANK1:ssd" "see:Soy Odiseus" 'keys:\n' "see:pero justo" "run:killall -STOP cage cog WPEWebProcess" wait:60 \
    photo:frozen 'keys:\n' "see:buen sitio"
esc="press:esc wait:1"
# shellcheck disable=SC2086
walk only-letters bios 3700 "blank:BLANK1:ssd" $esc $esc $esc $esc $esc $esc press:down press:ret "see:Soy Odiseus" 'keys:\n' "see:pero justo"
walk no-cable uefi 3700 "blank:BLANK1:ssd" "cable:off" "see:Soy Odiseus" 'keys:\n' "see:No me llega internet" "cable:on" "wait:5" 'keys:\n' "see:pero justo"

[ $bad = 0 ] || { echo "$bad wrong"; exit 1; }
echo "all right"
