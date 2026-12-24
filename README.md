# Pixel8-ios-flasher

A window that takes a stock Google Pixel 8 to iOS 26, on Windows, macOS or Linux, without building anything. In English and French.
It installs [HAKIOS-Pixel8](https://github.com/DoomGuy41/HAKIOS-Pixel8): that page says what works and what does not.

> **Experimental.** The first [release](https://github.com/DoomGuy41/Pixel8-ios-flasher/releases) is being prepared. Its boot and system images run on a Pixel 8
> (128 GB); a whole installation from the window, starting from Android, has not been confirmed yet. It erases the phone.

## What it does

1. Says what is lost and what does not work, and asks.
2. Fetches what it needs from Apple (some 10 GB of the iPhone 15 Pro's IPSW, iOS 26.6.2) and Google (450 MB of the Pixel 8's factory image), or takes your
   own files.
3. Asks which language and region iOS starts in: 53 languages.
4. Finds the phone, and helps to unlock its bootloader. That erases it.
5. Makes the images on your computer: 27 GB of free space, 10 to 40 minutes.
6. Writes them to the phone. Only `userdata` and `boot_a` are ever written.

**Sensors:** motion, compass, light and proximity do not work after this installation yet. They need each phone's own calibration, which lies on the phone itself
(partition `persist`); iOS reading it there is being worked on.

**No file of Apple's or Google's is in here**, and none is passed on: each user's come from Apple and Google, and stay on their computer.

**Never lock the bootloader while iOS is installed:** the phone might not start again. To go back, flash Google's factory image first.

## The files

| File | What it does |
|---|---|
| `installer/window.py`, `texts.py`, `languages.py` | the window, its words in each language, iOS' languages |
| `installer/engine.py` | the steps, each done once: a run that was stopped goes on where it was. `engine.py --help` does it all without the window |
| `installer/phone.py` | the only commands the phone ever gets: questions, `flash userdata`, `flash boot_a`, `--set-active=a`, `reboot`, and `flashing unlock` when the user asks |
| `installer/volume.py`, `system.py`, `sysimage.py`, `dyld.py` | the IPSW's images read where they are; iOS' system volume and shared cache made from them |
| `installer/small.py`, `varskel.py`, `bootimg.py`, `userdata.py` | the small image, `/private/var`'s template, `boot.img`, `userdata.simg` |
| `installer/firmware.py`, `ext4.py`, `camtables.py` | the phone's firmware out of Google's vendor partition; the camera tables are built by Google's own library, run in an emulator |
| `installer/keys.py` | this phone's SSH keys and the seed of its serial number, kept on the user's computer |
| `installer/mkkit.py` | makes the kit from a finished build of HAKIOS-Pixel8, and stops if a file of Apple's is in it |
| `installer/test.py` | tests with made-up data |
| `hakios/` | HakiOS' APFS, IPSW and arm64e tools, changed to run on the three systems |
| `native/` | builds the two pieces in C for the three systems, all on one computer |

## Building

Python 3.13.

```sh
pip install -r installer/requirements.txt
git clone https://github.com/lzfse/lzfse && git -C lzfse checkout e634ca58b4821d9f3d560cdc6df5dec02ffc93fd
python native/build.py lzfse built
python installer/test.py built
python installer/mkkit.py ../HAKIOS-Pixel8 kit                  # Linux, after ./build.sh all there
HAKIOS_KIT=kit HAKIOS_TOOLS=built python installer/window.py    # run it
KIT=$PWD/kit NATIVE=$PWD/built pyinstaller installer/app.spec   # the program, for the system this is run on
```

GitHub ([build.yml](.github/workflows/build.yml)) compiles all of it, the kit too (`installer/kit.sh`, on Ubuntu 26.04, from HAKIOS-Pixel8's sources); a tag `v*` makes a release. A program built
without the kit stops at its first page.

Another language for the window: one more dictionary in `installer/texts.py`.

## Credits and licence

- **[HakiOS](https://github.com/oosexgang/hakios-xnu-kernel)**: the port of XNU underneath, and the tools in `hakios/`.
- **Martin Valba** ([Martinvlba](https://github.com/Martinvlba/hakios-devices-akita)) and **[3kierz](https://github.com/3kierz/hackios-devices-shiba)**: the Pixel 8a and Pixel 8 packages
  the phone's drivers started from, given out compiled here with their permission. Everyone else is named in [HAKIOS-Pixel8](https://github.com/DoomGuy41/HAKIOS-Pixel8#credits).
- **eafer** and Corellium (libzbitmap), Apple (lzfse), the **Unicorn** engine, **Qt**, **PyInstaller**, **zig**; Google's `fastboot`, fetched from Google.
- **DoomGuy41**: the Pixel 8 port and this program. Written with [Claude Code](https://claude.com/claude-code).

GNU Affero General Public License v3.0 ([LICENSE](LICENSE)), except `hakios/`, which keeps its authors' licences: HakiOS' ([MIT](LICENSES/MIT) for its own work,
[APSL-2.0](LICENSES/APSL-2.0) for what extends Apple's kernel), and MIT for `libzbitmap`.

Not affiliated with Apple, Google or HakiOS. iOS and iPhone are Apple's trademarks; Pixel is Google's.
