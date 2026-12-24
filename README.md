# Pixel8-ios-flasher

A program that takes a stock Google Pixel 8 to iOS 26, on Windows, macOS or Linux: one file, nothing to install beside it. In English and French.
It installs [HAKIOS-Pixel8](https://github.com/DoomGuy41/HAKIOS-Pixel8): that page says what works and what does not.

> **Experimental.** Download it from the [releases](https://github.com/DoomGuy41/Pixel8-ios-flasher/releases) (0.1.0 does not start on Windows; 0.2.0, the version shown here, is being compiled and replaces it). Its boot and system images run on a Pixel 8
> (128 GB); a whole installation from the window, starting from Android, has not been confirmed yet. It erases the phone.

![Preparing iOS](docs/prepare.png)

## What it does

1. Says what is lost and what does not work, and asks.
2. Fetches what it needs from Apple (some 10 GB of the iPhone 15 Pro's IPSW, iOS 26.6.2) and Google (450 MB of the Pixel 8's factory image), or takes your
   own files.
3. Asks which language and region iOS starts in: 53 languages.
4. Finds the phone, and helps to unlock its bootloader. That erases it.
5. Makes the images on your computer: 27 GB of free space, 10 to 40 minutes.
6. Writes them to the phone. Only `userdata` and `boot_a` are ever written.

| | |
|---|---|
| ![What to know first](docs/welcome.png) | ![Your files, or Apple's and Google's](docs/files.png) |
| ![The language of iOS](docs/language.png) | ![Finding the phone](docs/phone.png) |
| ![Nothing is erased without asking](docs/install.png) | ![The same in French](docs/prepare-fr.png) |

(Pictures of the pages with made-up data: `pixel8-ios-flasher window PAGE en|fr FILE.png` makes them.)

**Sensors:** motion, compass, light and proximity use your phone's own factory calibration. It never leaves the phone: iOS' driver reads it at each start from
Google's `persist` partition, which the installer does not touch.

**No file of Apple's or Google's is in here**, and none is passed on: each user's come from Apple and Google, and stay on their computer.

**Never lock the bootloader while iOS is installed:** the phone might not start again. To go back, flash Google's factory image first.

## The files

| File | What it does |
|---|---|
| `src/gui.rs`, `texts.rs`, `languages.rs` | the window, its words in each language, iOS' languages |
| `src/engine.rs` | the steps, each done once: a run that was stopped goes on where it was |
| `src/fastboot.rs` | speaks fastboot to the phone over USB, without Google's program. The only commands it ever gets: questions, writing `userdata` and `boot_a`, `set_active:a`, `reboot`, and `flashing unlock` when the user asks |
| `src/source.rs`, `aea.rs`, `apfs.rs`, `codec.rs`, `csrc/` | the IPSW's disk images, read where they are |
| `src/sysimage.rs`, `jobs.rs`, `pac.rs`, `mkapfs.rs` | iOS' system volume and shared cache, made from them |
| `src/small.rs`, `identity.rs`, `bootimg.rs`, `userdata.rs` | the small image, `boot.img`, `userdata.simg` |
| `src/firmware.rs`, `ext4.rs`, `amp.rs`, `usf.rs`, `camera.rs`, `emu.rs` | the phone's firmware out of Google's vendor partition; the camera tables are built by Google's own library, run in a small arm64 emulator |
| `src/keys.rs` | this phone's SSH keys and the seed of its serial number, kept on the user's computer |
| `src/cli.rs` | the same work from a terminal: `images`, `firmware`, `window` |
| `build.rs` | packs the kit (what is compiled for the phone) into the program |
| `compile/`, `hakios/` | compiles the kit from HAKIOS-Pixel8's sources; `mkkit.py` stops if a file of Apple's is in it |

## Building

[Rust](https://rustup.rs) and a C compiler; nothing else, on any of the three systems.

```sh
HAKIOS_KIT=$PWD/kit cargo build --release      # target/release/pixel8-ios-flasher: one file, everything in it
cargo test --release
```

The kit comes from GitHub (the `kit` artifact of a [build](https://github.com/DoomGuy41/Pixel8-ios-flasher/actions)) or from `compile/kit.sh kit`, on Ubuntu 26.04. Without it the
program is a preview that stops at its first page.

GitHub ([build.yml](.github/workflows/build.yml)) compiles all of it, the kit too, and checks on each system that the phone's firmware comes out the same, byte for byte. A tag `v*`
makes a release.

Another language for the window: one more block in `src/texts.rs`.

## Credits and licence

- **[HakiOS](https://github.com/oosexgang/hakios-xnu-kernel)**: the port of XNU underneath, and the tools in `hakios/`.
- **Martin Valba** ([Martinvlba](https://github.com/Martinvlba/hakios-devices-akita)) and **[3kierz](https://github.com/3kierz/hackios-devices-shiba)**: the Pixel 8a and Pixel 8 packages
  the phone's drivers started from, given out compiled here with their permission. Everyone else is named in [HAKIOS-Pixel8](https://github.com/DoomGuy41/HAKIOS-Pixel8#credits).
- **eafer** and Corellium (libzbitmap), Apple (lzfse), **egui**, **nusb**, **ring**, **ureq** and the other crates in `Cargo.toml`, the **Inter** typeface.
- **DoomGuy41**: the Pixel 8 port and this program. Written with [Claude Code](https://claude.com/claude-code).

GNU Affero General Public License v3.0 ([LICENSE](LICENSE)). What comes from others keeps its licence: HakiOS' tools, in `hakios/` and carried over to Rust in `src/`
([MIT](LICENSES/MIT), and [APSL-2.0](LICENSES/APSL-2.0) for what extends Apple's kernel), `libzbitmap` (MIT), `lzfse` ([BSD](csrc/LICENSE-lzfse)), Inter ([OFL](LICENSES/OFL-1.1-Inter)).

Not affiliated with Apple, Google or HakiOS. iOS and iPhone are Apple's trademarks; Pixel is Google's.
