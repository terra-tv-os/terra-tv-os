#!/bin/sh
# Builds Terra TV OS inside the container from ./Dockerfile.
#   ./build.sh test   run all checks
#   ./build.sh deb    out/terra-tv-os_VERSION_amd64.deb
#   ./build.sh iso    out/terra-tv-os-VERSION-amd64.iso  (needs the .deb)
set -eu
cd "$(dirname "$0")"
if [ ! -e /opt/cargo ]; then
    docker build -q -t terra-builder - < Dockerfile
    export MSYS_NO_PATHCONV=1 # Git Bash would rewrite /src
    exec docker run --rm --privileged -e VERSION="${VERSION:-}" -e MIRROR="${MIRROR:-}" \
        -v "$(pwd -W 2>/dev/null || pwd)":/src -v terra-target:/target -v terra-cargo:/opt/cargo/registry \
        terra-builder sh /src/build.sh "$@"
fi
export CARGO_TARGET_DIR=/target
VERSION=${VERSION:-$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)}
mkdir -p out

case "${1:-}" in
test)
    # Quick checks first, so a typo does not wait for the compiler.
    shellcheck -s sh -e SC1091,SC2154 build.sh system/usr/lib/terra/* system/DEBIAN/p* \
        system/usr/share/initramfs-tools/scripts/local-bottom/terra-rollback iso/build iso/sign-repo
    sh tests/rollback.sh
    cargo test --locked
    ;;
deb)
    cargo build --release --locked
    root=$(mktemp -d)
    cp -r system/. "$root"
    install -Dm755 -t "$root/usr/bin" /target/release/terra-shell /target/release/terra-input
    install -Dm644 -t "$root/usr/share/terra/icons" shell/icons/*.svg
    install -Dm644 -t "$root/usr/share/terra" branding/logo.svg
    install -d "$root/usr/share/plymouth/themes/terra"
    rsvg-convert -w 320 branding/logo.svg -o "$root/usr/share/plymouth/themes/terra/logo.png"
    (cd webnav && zip -qrX "$root/usr/share/terra/webnav.xpi" .)
    sed -i "s/@VERSION@/$VERSION/" "$root/DEBIAN/control" "$root/usr/share/terra/os-release"
    # A Windows checkout loses permissions, so set them all here.
    find "$root" -type d -exec chmod 755 {} +
    find "$root/etc" "$root/usr/share" "$root/usr/lib/systemd" -type f -exec chmod 644 {} +
    chmod 755 "$root"/usr/lib/terra/* "$root"/DEBIAN/p* \
        "$root/usr/share/initramfs-tools/scripts/local-bottom/terra-rollback"
    dpkg-deb --root-owner-group --build "$root" "out/terra-tv-os_${VERSION}_amd64.deb"
    ;;
iso)
    sh iso/build "$VERSION"
    ;;
*)
    sed -n '2,5p' "$0"; exit 1 ;;
esac
