<p align="center"><img src="branding/logo.svg" width="180" alt="Terra TV OS logo: a white poison tree on black"></p>

# Terra TV OS

Turns an old laptop or PC into a TV box. Plug it into a TV, pick an app, watch.

- **Streaming, music and social apps ready on the home screen**, with ads blocked by uBlock Origin
- **A Store** with all of Flathub, plus a **+** button that adds apps from any GitHub repo or org
- **Works with what you have**: keyboard, air mouse, media remote or gamepad
- **Yours to change**: liquid glass, wallpapers, your own pictures, colours, sizes, favourites and a screen saver
- **Hard to break**: every update is snapshotted, and a system that stops starting goes back by itself
- **Closed by default**: the ufw firewall blocks everything incoming
- **Still a real computer**: a desktop and a terminal are one press away

> **This is a beta.** It has been tested in virtual machines, not yet on much real hardware.
> Installing it erases the disk you choose.

## Get it

1. Download the ISO from [Releases](https://github.com/terra-tv-os/terra-tv-os/releases).
2. Write it to a USB stick and start the old computer from it: [Installing](docs/install.md).
3. Try it without installing, or choose **Install Terra**.

Needs a 64-bit PC (most from 2008 on), 2 GB of memory and a 16 GB disk.

## Make apps for it

A website can be an app with five lines of JSON. Native apps are Flatpaks attached to a GitHub release.
Nobody has to approve them: [Making apps](docs/making-apps.md).

## More

[Using it](docs/using.md) · [When something breaks](docs/recovery.md) · [Building it yourself](docs/building.md)

Built with Rust and [Slint](https://slint.dev), on top of Debian 13, Firefox, labwc and Flatpak.
Licensed under the [GPL v3](LICENSE). App names and logos belong to their owners; Terra is not connected with them.
Icons come from [Simple Icons](https://simpleicons.org).
