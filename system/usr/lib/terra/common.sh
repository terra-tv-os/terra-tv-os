# shellcheck shell=sh
# Shared by the updater and the boot checks. The disk's top level holds the
# running system (@), the one before the last update (@previous) and the note
# "terra-pending", which exists from an update until a boot has proved it works.
top=/run/terra-top

status() { echo "$1" > /var/lib/terra/update-status; }

mount_top() {
    [ "$(findmnt -no FSTYPE /)" = btrfs ] || return 1
    mkdir -p "$top"
    mountpoint -q "$top" || mount -o subvolid=5 "$(findmnt -nvo SOURCE /)" "$top"
}
