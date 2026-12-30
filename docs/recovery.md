# When something breaks

## After an update

Terra keeps the system from before each update. If the TV interface does not come up, the computer restarts by itself
after five minutes. After three failed starts it puts the old system back. This can take 15 to 20 minutes; you can
speed it up by switching off and on. Settings then shows "Went back to the version before the last update".

Your files, apps and sign-ins are stored separately and do not change.

## It stops before the Terra logo

The automatic way needs the Linux kernel to start. If even that fails, choose
*Advanced options* in the boot menu and pick the older kernel.

## By hand

From a Terra USB stick, open the Terminal (find your disk with `lsblk`, here `sda1`):

```sh
sudo mount -o subvolid=5 /dev/sda1 /mnt
ls /mnt                         # @ is the system, @previous the one before the last update
sudo mv /mnt/@ /mnt/@broken
sudo mv /mnt/@previous /mnt/@
sudo rm -f /mnt/terra-pending
sudo umount /mnt
```

## Reporting a problem

Open the Terminal and save the log, then attach it to an
[issue](https://github.com/terra-tv-os/terra-tv-os/issues). Look through it first; it can contain your network's name.

```sh
journalctl -b > log.txt
```
