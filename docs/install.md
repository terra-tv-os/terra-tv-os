# Installing

You need a 64-bit PC, 2 GB of memory, a 16 GB disk and a USB stick of 4 GB or more.
32-bit-only machines (roughly, before 2006) are not supported.

1. Download the `.iso` from [Releases](https://github.com/terra-tv-os/terra-tv-os/releases).
2. Write it to the USB stick with [Rufus](https://rufus.ie) (choose **DD image** if it asks), balenaEtcher, or `dd`.
   Everything on the stick is erased.
3. Plug the stick into the old computer and open its boot menu while it starts: usually F12, F9, F2 or Esc.
4. Terra starts from the stick without touching the disk. Check that picture, sound and Wi-Fi work.
5. Choose **Install Terra** and follow the steps. **Erase disk** deletes everything on that disk.
6. Restart and take the stick out.

Choose a password you will remember. The TV never asks for it, but the terminal and the desktop do.

## In a virtual machine

Give it a 20 GB disk, 2 GB of memory or more, and a 64-bit Linux type such as "Debian 64-bit".
**Terra TV OS 0.1.x** could not install in VMware with 3D graphics on ("It closed right away"): use 0.2.0 or later.
**VirtualBox on Windows with Hyper-V on** (Docker, WSL and Windows' memory protection use it) can stop on the logo,
because VirtualBox's clock stalls there. A green turtle at the bottom of its window is the sign. Reset the machine to try
again, or use VMware or Hyper-V off.

## Checking the download

```sh
sha256sum -c terra-tv-os-*-amd64.iso.sha256
```

## If it does not start

- **Black screen:** in the boot menu press `e`, add `nomodeset` to the line starting with `linux`, then press F10.
- **No Wi-Fi:** some older Broadcom chips need a driver Terra cannot include. Use a cable, open the Terminal and run
  `sudo apt install broadcom-sta-dkms linux-headers-amd64`, then restart.
