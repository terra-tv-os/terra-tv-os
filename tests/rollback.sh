#!/bin/sh
# Runs the real rollback script against plain folders.
set -eu
script=system/usr/share/initramfs-tools/scripts/local-bottom/terra-rollback
TERRA_TOP=$(mktemp -d); export TERRA_TOP
export TERRA_REBOOT="touch $TERRA_TOP/rebooted"
mkdir -p "$TERRA_TOP/@/var/lib/terra" "$TERRA_TOP/@previous/var/lib/terra"
echo new > "$TERRA_TOP/@/v"; echo old > "$TERRA_TOP/@previous/v"
version() { cat "$TERRA_TOP/@/v"; }

sh "$script"; [ "$(version)" = new ]                              # nothing pending: does nothing
echo 0 > "$TERRA_TOP/terra-pending"
for want in 1 2 3; do
    sh "$script"; [ "$(cat "$TERRA_TOP/terra-pending")" = $want ]; [ "$(version)" = new ]
done
sh "$script"                                                      # fourth boot: back to the old one
[ "$(version)" = old ]; [ -e "$TERRA_TOP/rebooted" ]
[ ! -e "$TERRA_TOP/terra-pending" ]; [ "$(cat "$TERRA_TOP/@broken/v")" = new ]

echo 9 > "$TERRA_TOP/terra-pending"; sh "$script"                 # no snapshot left: never touches @
[ "$(version)" = old ]
: > "$TERRA_TOP/terra-pending"; sh "$script"                      # empty note after a power cut
[ "$(cat "$TERRA_TOP/terra-pending")" = 1 ]
rm -r "$TERRA_TOP"
echo "rollback: ok"
