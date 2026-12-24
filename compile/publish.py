#!/usr/bin/env python3
"""publish.py KIT HAKIOS-PIXEL8 COMMIT [push]: puts a kit (mkkit.py's folder, compiled from COMMIT) where the installer fetches it: the branch
`prebuilt` of the port's repository, one file, of which only the last two versions are kept. The program itself does not change.
Without `push` it is only made, in build/prebuilt."""
import hashlib, json, os, shutil, struct, subprocess, sys, time, zipfile, zlib
# What the program knows how to put together (src/kit.rs). Count both up when a kit needs a newer program than the one people have.
FORMAT = 1
# HakiOS' own scripts the program does the work of, as they were then. Another one: carry its change over to the module, put its sum here, and
# count FORMAT up if the older program would make something wrong.
SCRIPTS = {
    'ampfw.py': ('amp.rs', 'e6169c43d66897a3f16c5baf972243f1810691247086c316b784908dc39ebd85'),
    'cam/hakios.akita_camera.c': ('camera.rs', 'c38b30e01de475ac99ca3556b0021ebc62b87d4f21fde245147f58289d9834e9'),
    'cam/mkcam.py': ('camera.rs', '16b26cfa1df2c80311033f39c87ceee83d4caff5a2135d780278283599ef2329'),
    'cam/mktune.py': ('camera.rs', '2dc51ed7000563635a0e9d511bc1827e4e30328519367ef67daa8f31ed60a064'),
    'demo.plist': ('jobs.rs', 'e52c6fd9059a37b1d3b55a5dd5cded58bec53e5f7a40d8f58b8501eabbc10741'),
    'fips26.py': ('sysimage.rs', '1e8f6263566096f0bb92ef71840a038151c9a9aed3de7dc92116b68b1512d58a'),
    'jobs.py': ('jobs.rs', '0dab3c7b806193abb0408b4d9273611211840c37b875a09ab2d199ce4252e388'),
    'mkidentity.py': ('identity.rs', '4c79a6d8acf59885baca5c1b132501a84603f5e46da0e4c2999cbc9ccfb4a7de'),
    'mkjobs.py': ('jobs.rs', 'ebe03b09e3653202aaff48ebc5b5136ef99e0366d78c25612caf48d009c9533f'),
    'mkvarskel.py': ('small.rs', '42c9b18e943d587eb3310893f1dd47aeb7aeaaa01f4491f4df77155d53564d44'),
    'usfgen.py': ('usf.rs', '5a41c53d72cf62b99dceca8f22ff68b6bb6dc272e4ba787385998c2ea44298ea'),
}
KEEP = ('scripts/demo.plist', 'scripts/cam/hakios.akita_camera.c')
README = """# Compiled parts

What [the installer](https://github.com/DoomGuy41/Pixel8-ios-flasher) fetches: the kernel with its drivers, UEFI, and the small image's programs and
libraries, compiled from [`{commit}`](https://github.com/DoomGuy41/HAKIOS-Pixel8/tree/{commit}) of this repository on {date}. No file of Apple's or
Google's is in it. The sources, the authors and the licences are on the [main branch](https://github.com/DoomGuy41/HAKIOS-Pixel8).

`kit.json` names the current file and its SHA-256. The file is a zlib stream of: length of the name (u32), of the data (u64), name, data.
"""


def pack(kit):
    files = {}
    for b, _, fs in os.walk(kit):
        for f in fs:
            p = os.path.join(b, f)
            files[os.path.relpath(p, kit).replace(os.sep, '/')] = open(p, 'rb').read()
    for name, (module, want) in SCRIPTS.items():
        now = hashlib.sha256(files.get('scripts/' + name, b'')).hexdigest()
        if now != want:
            sys.exit(f'publish.py: scripts/{name} changed: carry the change over to src/{module}, then put its sum {now} here')
    files = {n: d for n, d in files.items() if not n.startswith('scripts/') or n in KEEP}
    with zipfile.ZipFile(os.path.join(kit, 'var.zip')) as z:
        files.update({'var/' + n: z.read(n) for n in z.namelist()})
    del files['var.zip']
    home = os.path.expanduser('~').encode()
    bad = [n for n, d in files.items() if len(home) > 5 and home in d or b'PRIVATE KEY-----' in d and n != 'tree/bin/dropbear']
    if bad:
        sys.exit("publish.py: this computer's paths or a key are in: " + ', '.join(bad))
    names = sorted(files, key=lambda n: n.encode())
    return files['version'].decode().strip(), zlib.compress(b''.join(struct.pack('<IQ', len(n.encode()), len(files[n])) + n.encode() + files[n] for n in names), 9)


def main():
    if len(sys.argv) not in (4, 5):
        sys.exit(__doc__)
    kit, repo, commit = sys.argv[1:4]
    git = lambda *a, **k: subprocess.run(['git', '-C', repo, *a], check=True, stdout=subprocess.PIPE, **k).stdout
    commit = git('rev-parse', '--short', commit).decode().strip()
    out = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), 'build', 'prebuilt')
    shutil.rmtree(out, ignore_errors=True)
    os.makedirs(out)
    version, data = pack(kit)
    file, date = f'kit-{version}.bin', time.strftime('%Y-%m-%d')
    if git('ls-remote', 'origin', 'refs/heads/prebuilt'):       # the one before stays: GitHub's copies of kit.json live for some minutes
        git('fetch', '-q', 'origin', 'prebuilt')
        old = json.loads(git('show', 'FETCH_HEAD:kit.json'))['file']
        open(os.path.join(out, old), 'wb').write(git('show', 'FETCH_HEAD:' + old))
    open(os.path.join(out, file), 'wb').write(data)
    open(os.path.join(out, 'README.md'), 'w').write(README.format(commit=commit, date=date))
    with open(os.path.join(out, 'kit.json'), 'w') as f:
        json.dump({'format': FORMAT, 'version': version, 'source': commit, 'date': date, 'file': file, 'size': len(data), 'sha256': hashlib.sha256(data).hexdigest()}, f, indent=1)
        f.write('\n')
    print(open(os.path.join(out, 'kit.json')).read(), *sorted(os.listdir(out)))
    if sys.argv[4:] == ['push']:
        # a commit without a parent: the branch never grows by what is no longer in it
        env = dict(os.environ, GIT_INDEX_FILE=os.path.join(out, '..', 'index'))
        if os.path.exists(env['GIT_INDEX_FILE']):
            os.unlink(env['GIT_INDEX_FILE'])
        git('--work-tree', out, 'add', '-A', '-f', '.', env=env)
        tree = git('write-tree', env=env).decode().strip()
        new = git('commit-tree', tree, '-m', f'Compiled parts {version}, from {commit}').decode().strip()
        git('push', '-q', '--force', 'origin', new + ':refs/heads/prebuilt')
        print('published', new[:7])


main()
