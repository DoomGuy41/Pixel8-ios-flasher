Installs iOS 26.6.2 on a Google Pixel 8 (`shiba`). **Experimental, and it erases the phone.** Its images run on a 128 GB Pixel 8; a whole installation from
the window, starting from Android, has not been confirmed yet. What works in iOS and what does not: [HAKIOS-Pixel8](https://github.com/DoomGuy41/HAKIOS-Pixel8).

| System | File | To start it |
|---|---|---|
| Windows (64-bit) | `iOS-Pixel8-Installer-windows-x86_64.zip` | unpack it to a short path, run `iOS-Pixel8-Installer.exe` |
| macOS (Apple silicon) | `iOS-Pixel8-Installer-macos-arm64.zip` | unpack, open the app |
| Linux (x86_64) | `iOS-Pixel8-Installer-linux-x86_64.tar.gz` | unpack, run `iOS-Pixel8-Installer` |

- 27 GB of free space, 10 to 40 minutes, and an unlocked bootloader (the program helps with that; it erases the phone).
- **Never lock the bootloader while iOS is installed.** To go back, flash Google's factory image first.
- The programs are not signed, so Windows and macOS warn about them.
- On Windows the phone needs [Google's USB driver](https://developer.android.com/studio/run/win-usb) to be seen in fastboot.

Everything is compiled by GitHub: this program from this tag, the kernel, drivers and libraries inside it from
[HAKIOS-Pixel8](https://github.com/DoomGuy41/HAKIOS-Pixel8/tree/9b224be), whose README names the authors and licences; the drivers that started with Martin Valba's and 3kierz's work are
in it with their permission. No file of Apple's or Google's is inside: the program fetches those from them, for you.
