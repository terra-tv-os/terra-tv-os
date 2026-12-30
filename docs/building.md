# Building it yourself

You need Docker and about 15 GB of free space. The same commands run in CI.

```sh
./build.sh test   # all checks
./build.sh deb    # the terra-tv-os package
./build.sh iso    # the ISO, from that package
```

To work on the interface you only need Rust. It runs in a window on Linux, Windows and macOS, without the parts that
need the real system:

```sh
cargo run -p terra-shell
```

## What is where

| | |
|---|---|
| `shell/` | The TV interface: Rust, with the screens in `ui/app.slint` |
| `input/` | Turns gamepads into a remote |
| `webnav/` | Firefox extension for moving around websites with arrow keys |
| `system/` | Everything else in the package, laid out as on the disk. The updater is `usr/lib/terra/update` |
| `iso/` | Package list, installer settings and image build |

## Releasing

1. Raise `version` in `Cargo.toml`, run `cargo update --workspace`, commit.
2. `git tag v0.2.0 && git push origin main v0.2.0`

CI builds the package and ISO, creates the release, and publishes the package to the update repository. Every installed
Terra picks it up within a week.

Packages are signed with the key in the `SIGNING_KEY` secret. **If that key is lost, installed systems stop accepting
updates.** The public half is `branding/terra-tv-os.gpg`.

## Moving to the next Debian

Terra follows Debian 13, supported until 2030. For Debian 14, change the release name in `iso/build` and ship a package
that switches the Debian lines in `/etc/apt`. The update then runs like any other, with the same safety net.
