"""iOS' shared cache without pointer authentication, from the OS cryptex: the files out of the image, rewritten where they are, and
corecrypto's own checksum made right (the kit's fips26.py)."""
import hashlib, hmac, os, runpy, stat, subprocess, sys
WHERE = 'System/Library/Caches/com.apple.dyld/'


def run(pacstrip, *args):
    r = subprocess.run([pacstrip, *args], capture_output=True, text=True)
    if r.returncode:
        raise RuntimeError(f'pacstrip {args[0]}: {r.stderr[-500:]}')


def make(system, out, pacstrip, fips, progress=None):
    """system: the OS cryptex's Volume; out: the directory the files go to; fips: fips26.py's path"""
    os.makedirs(out, exist_ok=True)
    files = [(p[len(WHERE):], system.source(o)) for p, o, m in system.walk() if p.startswith(WHERE + 'dyld_shared_cache_arm64e') and stat.S_ISREG(m)
             and not p.endswith(('.symbols', '.atlas', '.map'))]
    total, done = sum(s.size for _, s in files), 0
    for name, source in files:
        with open(os.path.join(out, name), 'wb') as f:
            f.write(source.read())
        done += source.size
        if progress:
            progress(done, 2 * total)
    paths = [os.path.join(out, name) for name, _ in files]
    try:
        corecrypto = runpy.run_path(fips, run_name='fips26')['corecrypto']
        text, stored = corecrypto(out)
        if hmac.new(b'\0', text, hashlib.sha256).digest() != stored:
            raise ValueError("corecrypto's checksum is not worked out as in the version this was made for")
        run(pacstrip, 'inplace', *paths)
        computed = hmac.new(b'\0', corecrypto(out)[0], hashlib.sha256).digest()
    except SystemExit as e:
        raise ValueError(str(e)) from None
    changed = []
    for path in paths:
        with open(path, 'r+b') as f:
            data = f.read()
            at = data.find(stored)
            if at >= 0:
                if data.find(stored, at + 1) >= 0:
                    raise ValueError(f'{path}: the stored checksum is there more than once')
                f.seek(at)
                f.write(computed)
                changed.append(path)
    if not changed:
        raise ValueError("corecrypto's checksum is not in the cache")
    run(pacstrip, 'resign', *changed)
    if progress:
        progress(2 * total, 2 * total)
