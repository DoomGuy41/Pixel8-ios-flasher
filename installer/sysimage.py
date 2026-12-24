"""The system volume from the IPSW's three images: the tree mkimage26.py --full makes, without unpacking anything.

tree() gives {path: (mode, what)}: what is None (a directory), a string (a link's target), bytes, a file's path, a Source of the
IPSW, or ('pacstrip', Source): a program whose pointer-authentication instructions are rewritten as it is read (contents())."""
import os, plistlib, stat, struct, subprocess, tempfile, uuid
from volume import Source, Volume
CACHE = 'System/Cryptexes/OS/System/Library/Caches/com.apple.dyld'
STRIPE = {'wallpaperIdentifier': 7370, 'collectionIdentifier': '2939274C-F444-4AA8-806E-6E3FAFBA79B1'}
LEFT_OUT = ('Applications/Setup.app/',)
STAGED = 'private/var/staged_system_apps/'
MACHO = (b'\xcf\xfa\xed\xfe', b'\xca\xfe\xba\xbe')


def is_arm64e(head):
    if len(head) < 32:
        return False
    if head[:4] == b'\xcf\xfa\xed\xfe':
        cpu, sub = struct.unpack_from('<ii', head, 4)
        return cpu == 0x0100000c and sub & 0xff == 2
    if head[:4] in (b'\xca\xfe\xba\xbe', b'\xca\xfe\xba\xbf'):
        size = 32 if head[3] == 0xbf else 20
        for i in range(min(struct.unpack_from('>I', head, 4)[0], 16, (len(head) - 8) // size)):
            cpu, sub = struct.unpack_from('>ii', head, 8 + i * size)
            if cpu == 0x0100000c and sub & 0xff == 2:
                return True
    return False


def contents(what, pacstrip=None):
    if isinstance(what, bytes):
        return what
    if isinstance(what, str):
        with open(what, 'rb') as f:
            return f.read()
    if isinstance(what, Source):
        data = what.read()
        if not is_arm64e(data[:4096]):
            return data
        with tempfile.TemporaryDirectory() as d:
            with open(d + '/in', 'wb') as f:
                f.write(data)
            r = subprocess.run([pacstrip, 'macho', d + '/in', d + '/out'], capture_output=True, text=True)
            if r.returncode:
                raise RuntimeError('pacstrip: ' + r.stderr.strip())
            with open(d + '/out', 'rb') as f:
                return f.read()
    raise TypeError(what)


def tree(root, system, app, jobs, stage0, cache, image_id=None):
    """root, system, app: Volumes; jobs: small.py's jobs26; stage0: our first program; cache: the dyld cache's files, rewritten"""
    t = {}
    D = 0o40755
    def directories(path):
        while (path := path.rpartition('/')[0]) and path not in t:
            t[path] = (D, None)
    def put(path, mode, what):
        directories(path)
        t[path] = (mode, what)
    for d in ('dev', 'hakios', 'private/var', 'private/preboot', 'private/etc', 'private/tmp', 'System/Library', 'sbin', 'usr/lib', CACHE):
        directories(d + '/x')
    files, links, lprojs, here = {}, [], [], {}
    for path, oid, mode in root.walk():
        here[path] = mode
        if stat.S_ISLNK(mode):
            links.append((path, root.link(oid)))
            continue
        if path.startswith(STAGED):
            path = 'Applications/' + path[len(STAGED):]
        elif path.startswith('private/var/'):
            continue
        if stat.S_ISREG(mode):
            if not path.startswith(LEFT_OUT):
                files[path] = (mode, root.source(oid))
        elif stat.S_ISDIR(mode) and path.endswith('.lproj'):
            lprojs.append(path)
    def under_link(path):
        while (path := path.rpartition('/')[0]):
            if stat.S_ISLNK(here.get(path, 0)):
                return True
        return False
    for path, oid, mode in system.walk():
        if stat.S_ISREG(mode) and not path.startswith('System/Library/Caches/com.apple.dyld/'):
            src = system.source(oid)
            files['System/Cryptexes/OS/' + path] = (mode, src)
            if path not in here and not under_link(path) and src.read()[:4] in MACHO:
                files[path] = (mode, src)
    for path, oid, mode in app.walk():
        if stat.S_ISREG(mode):
            files['System/Cryptexes/App/' + path] = (mode, app.source(oid))
    for path, (mode, src) in files.items():
        put(path, mode, src)
    for path in lprojs:
        if path not in t and path.rpartition('/')[0] in t:
            t[path] = (D, None)
    # AV1 out of the lists of what plays: the Pixel 8 has no such decoder in iOS' reach
    for path in [p for p in t if p.startswith('System/Library/Frameworks/MediaToolbox.framework/') and p.endswith('/MediaValidator.plist') and p.count('/') == 5]:
        rules = plistlib.loads(t[path][1].read())
        had = [rules['VideoCodecProfiles'].pop(c, None) for c in ('av01', 'dav1')]
        if had != [None, None] or {'av01', 'dav1'} & set(rules['vide']):
            rules['vide'] = [c for c in rules['vide'] if c not in ('av01', 'dav1')]
            t[path] = (0o100644, plistlib.dumps(rules, fmt=plistlib.FMT_BINARY))
    put('System/Library/CoreServices/HakiosImageID', 0o100644, ((image_id or str(uuid.uuid4())).upper() + '\n').encode())
    t['sbin/launchd.darwin'] = t['sbin/launchd']
    t['sbin/launchd'] = (0o100755, stage0)
    for path, target in links:
        if path not in t and not path.startswith('System/Library/LaunchDaemons'):
            put(path, 0o120755, target)
    for path, target in (('System/Library/Audio/Plug-Ins/HAL/HakiosAudio.driver', '/hakios/lib/HakiosAudio.driver'),
                         ('System/Library/Extensions/HakiosMetal.bundle', '/hakios/lib/HakiosMetal.bundle')):
        if path not in t:
            put(path, 0o120755, target)
    # launchd's jobs are ours
    angels = {p.rpartition('/')[2] for p in here if p.startswith('System/Library/LaunchAngels/') and p.endswith('.plist')}
    for gone in ('System/Library/NanoLaunchDaemons', 'System/Library/LaunchAngels', 'System/Library/LaunchDaemons', 'System/Library/xpc/launchd.plist'):
        for path in [p for p in t if p == gone or p.startswith(gone + '/')]:
            del t[path]
    cached = {}
    for name in sorted(os.listdir(jobs)):
        with open(os.path.join(jobs, name), 'rb') as f:
            data = f.read()
        where = f"System/Library/{'LaunchAngels' if name in angels else 'LaunchDaemons'}/{name}"
        put(where, 0o100644, data)
        if name.endswith('.plist'):
            cached['/' + where] = plistlib.loads(data)
    xpc = 'System/Library/xpc/launchd.plist'
    oid = root.ROOT
    for part in xpc.split('/'):
        oid = dict(root.children[oid])[part]
    listing = plistlib.loads(root.source(oid).read())
    listing['LaunchDaemons'] = cached
    put(xpc, 0o100644, plistlib.dumps(listing, fmt=plistlib.FMT_BINARY))
    # a first wallpaper drawn for any screen
    path = 'Library/Wallpaper/DefaultWallpapers~iphone.plist'
    defaults = plistlib.loads(t[path][1].read())
    defaults['default'] = STRIPE
    t[path] = (0o100644, plistlib.dumps(defaults))
    for name in sorted(os.listdir(cache)):
        if not name.endswith(('.symbols', '.atlas')):
            put(f'{CACHE}/{name}', 0o100644, os.path.join(cache, name))
    path = 'System/Library/Caches/com.apple.dyld'
    if path not in t:
        put(path, 0o120755, '../../Cryptexes/OS/System/Library/Caches/com.apple.dyld')
    return t


class File:
    """An entry of the tree for mkapfs.py: its size, and its bytes when they are asked for, in whatever process"""
    def __init__(self, what, pacstrip):
        self.what, self.pacstrip = what, pacstrip
        self.size = len(what) if isinstance(what, bytes) else os.path.getsize(what) if isinstance(what, str) else what.size

    def read(self):
        return contents(self.what, self.pacstrip)


DATA_AT = 16384                     # the block the files' data starts at: past the checkpoints of a volume of any size here


def write(entries, out, pacstrip, name='System', workers=None, progress=None, when=1683900000):
    """The volume of tree()'s entries into out (userdata.Region, or any file open for writing). Everything is root's, as in the image
    the port was made with; set-user-id bits go."""
    import mkapfs
    top = mkapfs.Node('', 0o40755)
    for path in sorted(entries):
        mode, what = entries[path]
        above, _, leaf = path.rpartition('/')
        node = top
        for part in above.split('/') if above else ():
            node = node.children[part]
        mode &= ~0o6000
        if stat.S_ISLNK(mode):
            node.children[leaf] = mkapfs.Node(leaf, mode, target=what.encode('utf-8', 'surrogateescape'))
        else:
            node.children[leaf] = mkapfs.Node(leaf, mode, source=File(what, pacstrip) if stat.S_ISREG(mode) else None)
    v = mkapfs.Volume(0, name, top, True, when * 1000000000)
    v.direct, v.workers, v.progress = (out, DATA_AT), workers, progress
    c = mkapfs.Container([v], 256, 'system26-full.apfs')
    c.layout()
    c.write(out)
    return v.counts
