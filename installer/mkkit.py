#!/usr/bin/env python3
"""mkkit.py HAKIOS-PIXEL8 DIR: the installer's kit, compiled parts only, out of a finished build of github.com/DoomGuy41/HAKIOS-Pixel8
(./build.sh all but the images).

DIR/tree        the small image /hakios without what is Apple's, the phone's or the user's (small.py adds that)
DIR/boot        UEFI, shim, kernel and the boot-args (bootimg.py puts them together)
DIR/scripts     the scripts small.py runs (mkjobs.py, demo.plist, jobs.py's list)
Nothing of Apple's or Google's goes in: the check at the end stops if a file is the same as one of the IPSW's.
"""
import hashlib, os, plistlib, shutil, subprocess, sys, tempfile, zipfile
from concurrent.futures import ThreadPoolExecutor
if len(sys.argv) != 3:
    sys.exit(__doc__)
R = os.path.abspath(sys.argv[1])
T = R + '/ios26/root26-darwin-tree'
KERNEL = os.environ.get('KERNEL') or R + '/xnu-12377-hakios/BUILD/obj/mach.development.bcm2837'
MKAPFS = shutil.which('mkapfs', path=os.environ['PATH'] + ':/usr/sbin')     # apfsprogs
VAR_128 = 28675605 - 2900229        # blocks
# made by small.py on the user's computer
MADE = ('fw', 'media', 'xpc', 'LaunchDaemons', 'etc/ssh', 'etc/motd', 'etc/var.skel', 'etc/inject.conf', 'etc/var-apfs.tmpl')


def main():
    out = sys.argv[2]
    if os.path.exists(out):
        sys.exit(f'mkkit.py: {out} is there already')
    def skip(d, names):
        return [n for n in names if os.path.relpath(os.path.join(d, n), T) in MADE]
    shutil.copytree(T, out + '/tree', ignore=skip)
    os.makedirs(out + '/scripts')
    shutil.copy(R + '/hakios/userland/userland/mkjobs.py', out + '/scripts/')
    shutil.copy(R + '/hakios/userland/userland/launchd/demo.plist', out + '/scripts/')
    shutil.copy(R + '/tools/jobs.py', out + '/scripts/')
    # the boot chain: the UEFI with a loader that holds no iPhone's identity, and the kernel
    loader = open(R + '/hakios/arch/arm64/boot/loader.efi', 'rb').read()
    if b'iPhone1' in loader:
        sys.exit("mkkit.py: this loader holds an iPhone's identity (build it with IDENTITY=/nonexistent, without identity.h)")
    os.makedirs(out + '/boot')
    shutil.copy(R + '/uefi/out/bootshim.bin', out + '/boot/')
    shutil.copy(R + '/uefi/Build/ShibaPkg/DEBUG_GCC/FV/SHIBA_UEFI.fd', out + '/boot/uefi.fd')
    shutil.copy(KERNEL, out + '/boot/kernel')
    shutil.copy(R + '/hakios/arch/arm64/boot/mkidentity.py', out + '/scripts/')
    for f in ('stage0',):
        shutil.copy(f'{R}/ios26/obj/{f}', out + '/boot/')
    shutil.copy(R + '/ios26/flashboot.apfs', out + '/boot/')
    for f in ('fips26.py', 'mkvarskel.py'):
        shutil.copy(R + '/hakios/darwin/tools/' + f, out + '/scripts/')
    os.makedirs(out + '/scripts/cam')
    shutil.copy(R + '/tools/ampfw.py', out + '/scripts/')
    shutil.copy(R + '/tools/usfgen.py', out + '/scripts/')
    for f in ('mkcam.py', 'mktune.py', 'hakios.akita_camera.c'):
        shutil.copy(R + '/tools/cam/' + f, out + '/scripts/cam/')
    # empty data volumes: the 128 GB phone's own size, then one every 2 GiB
    with zipfile.ZipFile(out + '/var.zip', 'w', zipfile.ZIP_DEFLATED) as z, tempfile.TemporaryDirectory() as d:
        def empty(n):
            subprocess.run([sys.executable, os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), 'hakios', 'mkvarapfs.py'), f'{d}/{n}', str(n), MKAPFS], check=True, stdout=subprocess.DEVNULL)
            return n
        with ThreadPoolExecutor(4) as pool:
            for n in pool.map(empty, [VAR_128] + [g << 18 for g in range(80, 242, 2)]):
                z.write(f'{d}/{n}', str(n))
    env = subprocess.run(['bash', '-c', '. "$1"; printf "%s\\n%s" "$BASE" "$FEATURES"', '-', R + '/tools/features.sh'], capture_output=True, text=True, check=True)
    open(out + '/boot/cmdline', 'w').write(' '.join(env.stdout.split('\n')) + '\n')
    # the injection list before the applications' names were put in (they are read from the user's IPSW)
    names, lines = None, []
    for line in open(T + '/etc/inject.conf'):
        w = line.split()
        if w[0].endswith('/libhakios-statusbar.dylib'):
            names = set(w[1:])
        lines.append(w)
    lines = [[w[0]] + (['@apps'] + [x for x in w[1:] if x not in names or w[1:].count(x) > 1] if names <= set(w[1:]) else w[1:]) for w in lines]
    open(out + '/tree/etc/inject.conf', 'w').write(''.join(' '.join(w) + '\n' for w in lines))
    h = hashlib.sha256()
    for b, ds, fs in os.walk(out):
        ds.sort()
        for f in sorted(fs):
            with open(os.path.join(b, f), 'rb') as x:
                h.update(f.encode() + hashlib.sha256(x.read()).digest())
    with open(out + '/version', 'w') as f:
        f.write(h.hexdigest()[:16] + '\n')
    sizes = {}
    for b, _, fs in os.walk(out):
        for f in fs:
            p = os.path.join(b, f)
            sizes.setdefault(os.path.getsize(p), []).append(p)
    bad = []
    for root in ('rootfs', 'cryptex'):
        for b, _, fs in os.walk(os.path.join(R, 'ios26', root)):
            for f in fs:
                p = os.path.join(b, f)
                s = os.lstat(p).st_size
                if s in sizes and not os.path.islink(p):
                    h = hashlib.sha256(open(p, 'rb').read()).digest()
                    bad += [q for q in sizes[s] if hashlib.sha256(open(q, 'rb').read()).digest() == h]
    print(f'mkkit.py: {sum(map(len, sizes.values()))} files, {sum(k * len(v) for k, v in sizes.items()) >> 20} MiB')
    bad = [q for q in bad if not (q.endswith('.plist') and plistlib.load(open(q, 'rb')) == {})]      # (an empty list is nobody's)
    if bad:
        sys.exit("mkkit.py: Apple's own files in the kit:\n  " + '\n  '.join(sorted(set(bad))))


main()
