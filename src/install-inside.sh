# Runs inside the new Ubuntu, from the stick (src/install.rs). It can be repeated.
set -e
disk=$1
lang=$2
export DEBIAN_FRONTEND=noninteractive
apt="apt-get -q -y -o APT::Status-Fd=1 -o Acquire::Retries=3 -o Acquire::http::Timeout=30 -o DPkg::Lock::Timeout=60"

echo step:settings
rm -f /var/lib/odiseus/moved-in
# R17: nothing on the network can give it orders when it starts.
touch /etc/cloud/cloud-init.disabled
echo odiseus > /etc/hostname
grep -q '^127.0.1.1 ' /etc/hosts || echo '127.0.1.1 odiseus' >> /etc/hosts
rm -f /etc/netplan/*.yaml
# Only real cards: the ones of the containers are not touched.
printf '[Match]\nType=ether\nKind=!*\n\n[Network]\nDHCP=yes\n' > /etc/systemd/network/10-cable.network
mkdir -p /etc/systemd/system/systemd-networkd-wait-online.service.d
printf '[Service]\nExecStart=\nExecStart=/usr/lib/systemd/systemd-networkd-wait-online --any --timeout=60\n' \
    > /etc/systemd/system/systemd-networkd-wait-online.service.d/any.conf
systemctl enable -q systemd-networkd systemd-resolved
# By its own numbers, and not by names that another disk could have.
for at in / /boot /boot/efi; do
    if mountpoint -q "$at"; then
        id=$(blkid -p -o value -s UUID "$(findmnt -no SOURCE "$at")")
        sed -i -E "s#^[^\#[:space:]]+([[:space:]]+${at}[[:space:]])#UUID=$id\1#" /etc/fstab
        grep -qE "^UUID=${id}[[:space:]]+${at}[[:space:]]" /etc/fstab
    fi
done
# Without `nodefer`, the screen is taken when something is first written on it, and that puts other letters.
printf 'GRUB_CMDLINE_LINUX_DEFAULT="quiet fbcon=nodefer"\nGRUB_CMDLINE_LINUX=""\nGRUB_TERMINAL=console\nGRUB_TIMEOUT=0\nGRUB_RECORDFAIL_TIMEOUT=3\nGRUB_DISABLE_OS_PROBER=true\nGRUB_FORCE_PARTUUID=\n' \
    > /etc/default/grub.d/90-odiseus.cfg

# Any computer can start it, not only this one.
mkdir -p /etc/dracut.conf.d
printf 'hostonly="no"\nhostonly_cmdline="no"\n' > /etc/dracut.conf.d/90-odiseus.conf

echo step:drivers
dpkg --configure -a >&2
$apt update >&2
$apt install linux-image-generic unattended-upgrades

echo step:network
# R16: nobody can enter through the network.
$apt purge openssh-server openssh-sftp-server >&2
# Nobody has a password, and none is empty.
if grep -E '^[^:]*:[^!*]' /etc/shadow || grep -E '^[^:]*::' /etc/shadow; then
    echo "somebody has a password" >&2
    exit 1
fi
# The account of an expert, without a password until they choose it on the screen of the server.
id owner >/dev/null 2>&1 || useradd --create-home --shell /bin/bash owner >&2
usermod --append --groups sudo,adm owner
# What Odiseus runs, and its screen in the place of the first console.
install -d -m 700 /var/lib/odiseus
touch /var/lib/odiseus/no-password-yet
echo "$lang" > /var/lib/odiseus/language
if [ "$lang" = es ]; then
    sed -i 's/^XKBLAYOUT=.*/XKBLAYOUT="es"/' /etc/default/keyboard
    grep -q '^XKBLAYOUT="es"' /etc/default/keyboard
fi
# The letters are the ones of Odiseus: Ubuntu does not put its own after them.
sed -i -E 's/^(FONTFACE|FONTSIZE)=.*/\1=""/' /etc/default/console-setup
setupcon --save-only --force >&2
odiseus service prepare >&2
systemctl mask -q getty@tty1.service setvtrgb.service
# The security updates of Ubuntu put themselves in.
printf 'APT::Periodic::Update-Package-Lists "1";\nAPT::Periodic::Unattended-Upgrade "1";\n' > /etc/apt/apt.conf.d/20auto-upgrades

echo step:start
# The image starts without the first drivers, which only works in simulated computers.
new=$(readlink /boot/vmlinuz)
new=${new#vmlinuz-}
for old in /boot/vmlinuz-*; do
    old=${old#/boot/vmlinuz-}
    [ "$old" = "$new" ] && continue
    # All of that version at once, or apt changes one of its packages for another.
    # shellcheck disable=SC2046
    $apt purge linux-image-virtual $(dpkg-query -W -f '${Package}\n' "linux-*-$old") >&2
    [ ! -e "/boot/vmlinuz-$old" ]
done
update-initramfs -c -k "$new" >&2
[ -s "/boot/initrd.img-$new" ]
# The next versions of what starts it have to know where it is.
id=$(udevadm info -q symlink -n "$disk" | tr ' ' '\n' | grep '^disk/by-id/' | grep -vE '/(wwn|nvme-eui|nvme-nvme)' | head -n 1)
[ -n "$id" ]
efi=$(findmnt -no SOURCE /boot/efi)
printf 'grub-pc grub-pc/install_devices multiselect /dev/%s\ngrub-pc grub-pc/install_devices_empty boolean false\ngrub-pc grub-efi/install_devices multiselect %s\n' \
    "$id" "/dev/$id-part${efi##*[!0-9]}" | debconf-set-selections
grub-install --target=i386-pc "$(realpath "$disk")" >&2
grub-install --target=x86_64-efi --efi-directory=/boot/efi --uefi-secure-boot --no-nvram >&2
grub-install --target=x86_64-efi --efi-directory=/boot/efi --uefi-secure-boot --no-nvram --removable >&2
update-grub >&2
# Every way to start is by its number, and with the drivers.
[ "$(grep -c '^[[:space:]]*linux[[:space:]]' /boot/grub/grub.cfg)" = "$(grep -c "root=UUID=$(blkid -p -o value -s UUID "$(findmnt -no SOURCE /)") " /boot/grub/grub.cfg)" ]
grep -q "initrd.*/initrd.img-$new" /boot/grub/grub.cfg
touch /var/lib/odiseus/moved-in
echo pmstatus:end:100:
