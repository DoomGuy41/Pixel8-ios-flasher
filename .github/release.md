Installs iOS 26.6.2 on a Google Pixel 8 (`shiba`). **Experimental, and it erases the phone.** Its images run on a 128 GB Pixel 8; a whole installation from
the window, starting from Android, has not been confirmed yet. What works in iOS and what does not: [HAKIOS-Pixel8](https://github.com/DoomGuy41/HAKIOS-Pixel8).

| System | File | To start it |
|---|---|---|
| Windows (64-bit) | `iOS-Pixel8-windows-x86_64.exe` | open it. "Windows protected your PC": More info, Run anyway |
| macOS 11 or later | `iOS-Pixel8-macos.dmg` | open it, then the app. The first time: System Settings, Privacy & Security, Open Anyway |
| Linux (x86_64) | `iOS-Pixel8-linux-x86_64` | `chmod +x` it, then run it |

Each is one file: nothing to install, nothing beside it. It fetches the current kernel and drivers from [HAKIOS-Pixel8](https://github.com/DoomGuy41/HAKIOS-Pixel8/tree/prebuilt), so they
stay up to date without a new program.

- 27 GB of free space, 10 to 40 minutes, and an unlocked bootloader (the program helps with that; it erases the phone).
- **Never lock the bootloader while iOS is installed.** To go back, flash Google's factory image first.
- The programs are not signed, so Windows and macOS warn about them.
- If Windows does not see the phone in fastboot, it needs [Google's USB driver](https://developer.android.com/studio/run/win-usb).

The program is compiled by GitHub from this tag. The kernel, drivers and libraries are compiled from [HAKIOS-Pixel8](https://github.com/DoomGuy41/HAKIOS-Pixel8), whose README names the
authors and licences; the drivers that started with Martin Valba's and 3kierz's work are given out with their permission. No file of Apple's or Google's is in any of it: the program fetches
those from them, for you.
