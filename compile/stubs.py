"""stubs.py BUILDMANIFEST DIR: what HAKIOS-Pixel8's scripts look for in an unpacked IPSW while the kit is compiled, made up: names and version
numbers, no file of Apple's. What the scripts make of it is not in the kit (mkkit.py MADE); the installer makes it from the user's own IPSW."""
import os, plistlib, shutil, sys
manifest, out = sys.argv[1:]
with open(manifest, 'rb') as f:
    m = plistlib.load(f)
os.makedirs(out, exist_ok=True)
shutil.copy(manifest, out + '/BuildManifest.plist')
root = out + '/rootfs/System/Library/'
for d in ('LaunchDaemons', 'LaunchAgents', 'NanoLaunchDaemons', 'CoreServices', 'Frameworks/MediaToolbox.framework/D83', 'Frameworks', 'PrivateFrameworks', 'ExtensionKit/Extensions'):
    os.makedirs(root + d, exist_ok=True)
for d in ('rootfs/Applications', 'rootfs/usr/libexec', 'cryptex/os/System/Library/LaunchDaemons', 'cryptex/app/System/Library/LaunchDaemons'):
    os.makedirs(f'{out}/{d}', exist_ok=True)
with open(root + 'CoreServices/SystemVersion.plist', 'wb') as f:
    plistlib.dump({'ProductName': 'iPhone OS', 'ProductVersion': m['ProductVersion'], 'ProductBuildVersion': m['ProductBuildVersion']}, f)
with open(root + 'Frameworks/MediaToolbox.framework/D83/none.plist', 'wb') as f:
    plistlib.dump({}, f)
os.makedirs(out + '/rootfs/Applications/HakiosNoApp.app')
with open(out + '/rootfs/Applications/HakiosNoApp.app/Info.plist', 'wb') as f:
    plistlib.dump({'CFBundleExecutable': 'HakiosNoApp', 'CFBundleIdentifier': 'none.HakiosNoApp', 'CFBundlePackageType': 'APPL'}, f)
open(out + '/rootfs/Applications/HakiosNoApp.app/HakiosNoApp', 'w').close()
with open(out + '/var.skel', 'w') as f:
    f.write('d\t755\t0\t0\t/private/var\n')
