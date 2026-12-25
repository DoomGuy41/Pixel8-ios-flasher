#!/bin/bash
# kit.sh OUT: the kit, compiled from the sources of github.com/DoomGuy41/HAKIOS-Pixel8 at the commit below (or HAKIOS_PIXEL8=DIR, a copy of it).
# On Ubuntu 26.04 with the packages of its docs/BUILDING.md. No IPSW is needed: stubs.py stands in for what the scripts read of it.
set -e -o pipefail
COMMIT=${HAKIOS_COMMIT:-088e535}
TOOLCHAIN=https://github.com/L1ghtmann/llvm-project/releases/download/test-210562a/iOSToolchain-x86_64.tar.xz
SDK=https://github.com/theos/sdks/releases/download/master-146e41f/iPhoneOS16.5.sdk.tar.xz
IPSW=https://updates.cdn-apple.com/2026SummerFCS/dbf69af4-cc4b-4533-894c-6991b6306d65/iPhone16,1_26.6.2_23G90_Restore.ipsw
OUT=$(realpath -m "${1:?kit.sh OUT}"); H=$(cd "$(dirname "$0")" && pwd)
R=$(realpath -m "${HAKIOS_PIXEL8:-$H/../build/HAKIOS-Pixel8}")
say() { echo "== $(date +%T) $*"; }
if [ ! -d "$R" ]; then
	say "sources ($COMMIT)"
	git clone -q https://github.com/DoomGuy41/HAKIOS-Pixel8 "$R"; git -C "$R" checkout -q "$COMMIT"
fi
export THEOS=${THEOS:-$HOME/theos}
if [ ! -x "$THEOS/toolchain/linux/iphone/bin/ld" ]; then
	say "compiler tools and SDK"
	mkdir -p "$THEOS/toolchain" "$THEOS/sdks"
	curl -fsSL "$TOOLCHAIN" | tar xJ -C "$THEOS/toolchain"; curl -fsSL "$SDK" | tar xJ -C "$THEOS/sdks"
	[ -x "$THEOS/toolchain/linux/iphone/bin/ld" ] || { find "$THEOS" -maxdepth 5 -name ld; exit 1; }
fi
export PATH=$PATH:/usr/sbin:$THEOS/toolchain/linux/iphone/bin METAL=1 SHARE=1 JOBS= PHONE_FW=/nonexistent IDENTITY=/nonexistent VAR_BLOCKS=25775376
export IOS=$R/ios26 OBJ=$R/ios26/obj; mkdir -p "$OBJ"
say "stand-ins for the IPSW"
python3 "$H/../hakios/aea.py" get "$IPSW" BuildManifest.plist "$R/BuildManifest.plist"
python3 "$H/stubs.py" "$R/BuildManifest.plist" "$IOS"
say loader and UEFI
rm -f "$R/hakios/arch/arm64/boot/identity.h"
"$R/build.sh" loader
echo none > "$R/none"; "$R/uefi/build.sh" "$R/none" "$R/none.img"; rm "$R/none" "$R/none.img"
say kernel; env -u JOBS "$R/build.sh" kernel
say Mesa; env -u JOBS "$R/build.sh" mesa
say Metal; "$R/build.sh" metal
say libraries; "$R/hakios/darwin/userland/inj26.sh"
say shell; "$R/hakios/darwin/userland/ssh.sh"; rm -rf "$OBJ/ssh-keys"
say signer; "$R/build.sh" signer
say "small image"; "$R/hakios/darwin/userland/root26-darwin.sh" | grep -v "signed ad hoc"
say kit; python3 "$H/mkkit.py" "$R" "$OUT"
(cd "$OUT" && find . -type f ! -name var.zip ! -name version | sort | xargs sha256sum) > "$OUT.sha256"
say done
