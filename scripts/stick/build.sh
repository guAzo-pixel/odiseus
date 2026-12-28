#!/bin/sh
# Builds the image of the USB stick, dist/odiseus-usb.img (spec: docs/specs/usb-install.md, R1 to R3, R8).
# Usage: sudo sh scripts/stick/build.sh <odiseus program> [--trial]
# `--trial` makes odiseus-usb-trial.img, that also says by the serial port what it sees, for try.sh.
# Needs mmdebstrap, debian-archive-keyring, squashfs-tools, dosfstools, gdisk, grub2-common,
# grub-pc-bin, python3, console-setup-linux and ubuntu-cloudimage-keyring. Writes only in dist/.
set -eu
umask 022
program=$(realpath "$1")
trial=${2:-}
case "$trial" in
"") name=odiseus-usb.img ;;
--trial) name=odiseus-usb-trial.img ;;
*) echo "what is $trial?" >&2; exit 2 ;;
esac
cd "$(dirname "$0")"
here=$PWD
mkdir -p ../../dist
out=$(realpath ../../dist)/$name
work=$(mktemp -d /var/tmp/odiseus-usb.XXXXXX)
loop=
clean() {
    mountpoint -q "$work/stick" && umount "$work/stick"
    [ -z "$loop" ] || losetup -d "$loop"
    rm -rf --one-file-system "$work"
}
trap clean EXIT
root=$work/root
live=$work/live

# mdadm, lvm2, zfs and the like stay out on purpose: what is not here cannot put disks together.
packages=linux-image-amd64,live-boot,systemd-sysv,systemd-resolved,udev,kbd,zstd,ca-certificates,smartmontools,systemd-timesyncd
# To install: Canonical's signature, the image, the table of the disk and the list of the computer.
packages=$packages,gpgv,qemu-utils,gdisk,fdisk,parted,dosfstools,efibootmgr
packages=$packages,ntfs-3g,e2fsprogs,iproute2,shim-signed,grub-efi-amd64-signed,grub-pc-bin
packages=$packages,firmware-realtek,firmware-bnx2,firmware-bnx2x,firmware-misc-nonfree
packages=$packages,firmware-intel-graphics,firmware-amd-graphics
# To draw (R20): a browser on the whole screen, also without a graphics card.
packages=$packages,cage,cog,libgl1-mesa-dri,libegl1,vmtouch
parts="main contrib non-free-firmware"
mmdebstrap --quiet --variant=minbase --keyring=/usr/share/keyrings/debian-archive-keyring.pgp \
    --include="$packages" stable "$root" \
    "deb https://deb.debian.org/debian stable $parts" \
    "deb https://deb.debian.org/debian stable-updates $parts" \
    "deb https://deb.debian.org/debian-security stable-security $parts"

# If the stick takes long to appear, live-boot looks for a system in every disk, and mounts them. Never here:
# it waits for the stick. If Debian changes that part, the build stops.
finder=$root/usr/lib/live/boot/9990-misc-helpers.sh
[ "$(grep -c '# or do the scan of block devices' "$finder")" = 1 ] || { echo "live-boot has changed" >&2; exit 1; }
sed -i 's/# or do the scan of block devices/return 1 # Odiseus: only the stick/' "$finder"

install -m 755 "$program" "$root/usr/local/bin/odiseus"
install -m 644 read-only.rules "$root/etc/udev/rules.d/00-odiseus-read-only.rules"
install -m 755 read-only.hook "$root/etc/initramfs-tools/hooks/odiseus-read-only"
install -m 755 odiseus-font "$root/usr/local/lib/odiseus-font"
mkdir -p "$root/usr/share/odiseus"
python3 font.py /usr/share/consolefonts/Uni2-Terminus16.psf.gz "$root/usr/share/odiseus/letters.psf"
install -m 644 /usr/share/keyrings/ubuntu-cloudimage-keyring.gpg "$root/usr/share/odiseus/ubuntu-images.gpg"
install -m 644 odiseus-stick.service "$root/etc/systemd/system/odiseus-stick.service"
if [ "$trial" = --trial ]; then
    install -m 644 odiseus-trial.service "$root/etc/systemd/system/odiseus-trial.service"
    chroot "$root" systemctl enable -q odiseus-trial
    mkdir -p "$root/etc/systemd/system/odiseus-stick.service.d"
    printf '[Service]\nEnvironment=ODISEUS_TRIAL=1\n' > "$root/etc/systemd/system/odiseus-stick.service.d/trial.conf"
fi
printf '[Match]\nType=ether\n[Network]\nDHCP=yes\n' > "$root/etc/systemd/network/10-cable.network"
echo odiseus > "$root/etc/hostname"
# It only asks for names, and does not answer the neighbours.
mkdir -p "$root/etc/systemd/resolved.conf.d"
printf '[Resolve]\nLLMNR=no\nMulticastDNS=no\n' > "$root/etc/systemd/resolved.conf.d/quiet.conf"
chroot "$root" systemctl enable -q odiseus-stick systemd-networkd systemd-resolved
chroot "$root" systemctl mask -q getty@tty1 swap.target
chroot "$root" passwd -q -l root
chroot "$root" update-initramfs -u >/dev/null

mkdir "$live"
cp "$root"/boot/vmlinuz-* "$live/vmlinuz"
cp "$root"/boot/initrd.img-* "$live/initrd"
mksquashfs "$root" "$live/filesystem.squashfs" -comp zstd -Xcompression-level 19 -noappend -no-xattrs -quiet -no-progress \
    -e boot usr/share/doc usr/share/man usr/share/locale var/cache/apt var/lib/apt/lists

# Each image has its own number, so that no other disk can pass for the stick.
id=$(od -An -N4 -tx4 /dev/urandom | tr -d ' ' | tr a-f A-F)
uuid=$(echo "$id" | sed 's/^..../&-/')
sed "s/@UUID@/$uuid/g" grub.cfg.in > "$work/grub.cfg"
rm -f "$out"
truncate -s $(($(du -m "$live" | cut -f1) + 40))M "$out"
sgdisk -n1:2048:4095 -t1:ef02 -n2:4096:0 -t2:ef00 "$out" >/dev/null
loop=$(losetup -Pf --show "$out")
mkfs.vfat -F32 -i "$id" -n ODISEUS "${loop}p2" >/dev/null
mkdir "$work/stick"
mount "${loop}p2" "$work/stick"
mkdir -p "$work/stick/EFI/BOOT" "$work/stick/EFI/debian" "$work/stick/live"
cp "$live"/* "$work/stick/live/"
cp "$root/usr/lib/shim/shimx64.efi.signed" "$work/stick/EFI/BOOT/BOOTX64.EFI"
cp "$root/usr/lib/grub/x86_64-efi-signed/grubx64.efi.signed" "$work/stick/EFI/BOOT/grubx64.efi"
cp "$work/grub.cfg" "$work/stick/EFI/debian/grub.cfg"
# One whole sector that starts with the language. The program for Windows looks for the rest of it, and changes the
# first two letters (usb/src/record.rs).
printf '%-512s' 'es odiseus-language-sector-9c1f7e52' > "$work/stick/odiseus-language"
grub-install --target=i386-pc --boot-directory="$work/stick/boot" "$loop"
cp "$work/grub.cfg" "$work/stick/boot/grub/grub.cfg"
cd "$here"
umount "$work/stick"
losetup -d "$loop"
loop=
[ "$(grep -aobF 'es odiseus-language-sector-9c1f7e52' "$out" | awk -F: '$1 % 512 == 0' | wc -l)" = 1 ] ||
    { echo "the image does not have its language once" >&2; exit 1; }
[ "$(stat -c %s "$out")" -lt 1000000000 ] || { echo "the image is over 1 GB" >&2; exit 1; }
sha256sum "$out"
