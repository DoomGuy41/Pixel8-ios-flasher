#!/usr/bin/env python3
"""test.py NATIVE: the installer's parts on whatever computer this is, with made-up data only (nothing of Apple's or Google's)."""
import ctypes, hashlib, io, os, random, shutil, stat, struct, subprocess, sys, tempfile, time, zipfile, zlib
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [HERE, HERE + '/../hakios']


def macho(code, seed):
    """a small arm64e program: one code section, and an ad hoc signature over its pages by three kinds of digest"""
    r = random.Random(seed)
    text = b''.join(struct.pack('<I', w) for w in code + [0xd503201f] * (0xc00 - len(code)))
    limit = 0x1000 + len(text)
    kinds = ((1, 20, 'sha1'), (2, 32, 'sha256'), (4, 48, 'sha384'))
    blobs, at = [], 12 + 8 * len(kinds)
    for kind, size, _ in kinds:
        n = limit // 0x1000
        cd = struct.pack('>IIIIIIIIIBBBBI', 0xfade0c02, 44 + n * size, 0x20001, 0, 44, 0, 0, n, limit, size, kind, 0, 12, 0) + bytes(r.randrange(256) for _ in range(n * size))
        blobs.append((at, cd))
        at += len(cd)
    sig = struct.pack('>III', 0xfade0cc0, at, len(kinds)) + b''.join(struct.pack('>II', i, a) for i, (a, _) in enumerate(blobs)) + b''.join(b for _, b in blobs)
    section = struct.pack('<16s16sQQIIIIIIII', b'__text', b'__TEXT', 0x1000, len(text), 0x1000, 2, 0, 0, 0x80000400, 0, 0, 0)
    segment = struct.pack('<II16sQQQQIIII', 0x19, 72 + 80, b'__TEXT', 0, limit, 0, limit, 5, 5, 1, 0) + section
    commands = segment + struct.pack('<IIII', 0x1d, 16, limit, len(sig))
    head = struct.pack('<IiiIIIII', 0xfeedfacf, 0x0100000c, -0x7ffffffe, 2, 2, len(commands), 0, 0) + commands
    return head.ljust(0x1000, b'\0') + text + sig, limit, blobs, kinds


def pacstrip(tool, d):
    was = [0xd65f0bff, 0xd71f0911, 0xd73f0911, 0xdac10020, 0xf8200420, 0xd503233f, 0x8b020020]         # retaa braa blraa pacia ldraa pacibsp add
    now = [0xd65f03c0, 0xd61f0100, 0xd63f0100, 0xd503201f, 0xf9400020, 0xd503233f, 0x8b020020]
    data, limit, blobs, kinds = macho(was, 1)
    with open(d + '/in', 'wb') as f:
        f.write(data)
    subprocess.run([tool, 'macho', d + '/in', d + '/out'], check=True, stdout=subprocess.DEVNULL)
    with open(d + '/out', 'rb') as f:
        out = f.read()
    assert len(out) == len(data) and list(struct.unpack_from('<7I', out, 0x1000)) == now, [hex(x) for x in struct.unpack_from('<7I', out, 0x1000)]
    for (at, cd), (_, size, name) in zip(blobs, kinds):
        for i in range(limit // 0x1000):
            assert out[limit + at + 44 + i * size:][:size] == hashlib.new(name, out[i * 0x1000:(i + 1) * 0x1000]).digest(), (name, i)


def decoders():
    import apfs
    # LZFSE's plain and LZVN blocks, by hand: "bvx-" raw, then "bvxn" of literals, end
    raw = b'hello, pixel ' * 9
    lz = b'bvx-' + struct.pack('<I', len(raw)) + raw + b'bvx$'
    assert apfs._lzfse(lz, len(raw)) == raw
    lit = bytes([0xe0, len(raw) - 16]) + raw + b'\x06' + b'\0' * 7
    lz = b'bvxn' + struct.pack('<II', len(raw), len(lit)) + lit + b'bvx$'
    assert apfs._lzfse(lz, len(raw)) == raw
    try:
        apfs._lzbitmap(b'not one at all', 100)
    except apfs.ApfsError:
        pass
    else:
        raise AssertionError('zbitmap took rubbish')


def system_volume(tool, d):
    """a volume with one of each kind of file, streamed into userdata.simg, and read back"""
    import sysimage, userdata, volume, apfs
    r = random.Random(2)
    noise = lambda n: bytes(r.getrandbits(8) for _ in range(n))
    program = macho([0xd65f0bff], 3)[0]
    with open(d + '/program.apfs.in', 'wb') as f:
        f.write(program)
    entries = {'a': (0o40755, None), 'a/small': (0o100644, b'words ' * 30), 'a/big': (0o100755, b'some words, again ' * 60000), 'a/noise': (0o100644, noise(300000)),
               'a/none': (0o100644, b''), 'link': (0o120755, '../a/big'), 'a/\u00e9t\u00e9 \u65e5\u672c': (0o100600, noise(5000)), 'cache': (0o100644, d + '/program.apfs.in')}
    entries.update({f'a/n{i}': (0o100644, noise(i % 97 * 50)) for i in range(400)})
    blocks = 3200000
    seen = []
    userdata.build(d + '/u.simg', blocks, b'\1' * 5000, lambda region: sysimage.write(entries, region, tool, workers=2, progress=lambda a, b: seen.append((a, b))))
    assert seen[-1][0] == seen[-1][1] > 0
    raw, at = d + '/system.apfs', 0
    with open(d + '/u.simg', 'rb') as f, open(raw, 'wb') as out:
        h = struct.unpack('<IHHHHIIII', f.read(28))
        assert h[0] == 0xed26ff3a and h[6] == blocks
        for _ in range(h[7]):
            kind, _, n, size = struct.unpack('<HHII', f.read(12))
            if kind == 0xcac1:
                data = f.read(n * 4096)
                assert len(data) == n * 4096 == size - 12
                if at == 0:
                    assert data[510:512] == b'\x55\xaa' and data[4096:4104] == b'EFI PART'
                if 256 + 16384 <= at < 256 + 16384 + 11264 * 256:
                    out.seek((at - 256 - 16384) * 4096)
                    out.write(data)
            at += n
        assert at == blocks and not f.read(1)
    v = volume.Volume(raw)
    got = {p: (m, v.link(o) if stat.S_ISLNK(m) else v.source(o).read() if stat.S_ISREG(m) else None) for p, o, m in v.walk()}
    want = {p: (m, sysimage.contents(w, tool) if stat.S_ISREG(m) else w) for p, (m, w) in entries.items()}
    assert got == want, [p for p in want if got.get(p) != want[p]][:5]
    kept = volume.Kept(v, d + '/kept', ('a/n',))
    assert {p for p, _, _ in kept.walk()} == {p for p in want if not p.startswith('a/n')} and kept.source(dict(kept.children[2])['cache']).read() == program
    volume.forget()
    os.unlink(raw)


def firmware_files(d):
    """a factory .zip in a .zip, and an ext4 image made by hand"""
    import ext4, firmware, texts
    img = bytearray(64 * 4096)
    struct.pack_into('<IIIIIII', img, 1024, 64, 64, 0, 0, 0, 0, 2)
    struct.pack_into('<II', img, 1024 + 0x20, 32768, 32768)
    struct.pack_into('<I', img, 1024 + 0x28, 64)
    img[1024 + 0x38:1024 + 0x3a] = b'\x53\xef'
    struct.pack_into('<H', img, 1024 + 0x58, 256)
    struct.pack_into('<I', img, 1024 + 0x60, 0x40)
    struct.pack_into('<I', img, 4096 + 8, 2)
    def inode(n, mode, size, first, count, link=b''):
        at = 2 * 4096 + (n - 1) * 256
        struct.pack_into('<HHI', img, at, mode, 0, size)
        if link:
            img[at + 40:at + 40 + len(link)] = link
            return
        struct.pack_into('<I', img, at + 0x20, 0x80000)
        struct.pack_into('<HHHHI', img, at + 40, 0xf30a, 1, 4, 0, 0)
        struct.pack_into('<IHHI', img, at + 52, 0, count, 0, first)
    def folder(block, names):
        at = block * 4096
        for i, (name, n) in enumerate(names):
            length = 4096 - (at - block * 4096) if i == len(names) - 1 else (8 + len(name) + 3) & ~3
            struct.pack_into('<IHBB', img, at, n, length, len(name), 0)
            img[at + 8:at + 8 + len(name)] = name
            at += length
    data = bytes(range(256)) * 40
    inode(2, 0o40755, 4096, 20, 1), folder(20, [(b'.', 2), (b'..', 2), (b'firmware', 12), (b'also', 14)])
    inode(12, 0o40755, 4096, 21, 1), folder(21, [(b'.', 12), (b'..', 2), (b'a.bin', 13)])
    inode(13, 0o100644, len(data), 30, 3)
    inode(14, 0o120777, 8, 0, 0, b'firmware')
    img[30 * 4096:30 * 4096 + len(data)] = data
    inner = io.BytesIO()
    with zipfile.ZipFile(inner, 'w', zipfile.ZIP_DEFLATED) as z:
        z.writestr('vendor.img', bytes(img))
    for name, good in ((f'shiba-{firmware.BUILD}/image-shiba-{firmware.BUILD}.zip', True), ('akita-x/image-akita-x.zip', False)):
        with zipfile.ZipFile(d + '/factory.zip', 'w') as z:
            z.writestr(name, inner.getvalue())
        try:
            firmware.partition(d + '/factory.zip', 'vendor.img', d + '/vendor.img')
        except firmware.Said as e:
            assert not good and e.key == 'e_factory' and 'akita' in e.text(texts.FR)
        else:
            assert good
            with open(d + '/vendor.img', 'rb') as f:
                e = ext4.Ext4(f)
                assert e.read('/firmware/a.bin') == e.read('/also/a.bin') == data
    import camtables
    from unicorn import Uc                          # (it is there, and it starts)


def own_keys(d):
    import keys
    a, seed = keys.of_phone(d + '/phone')
    assert keys.of_phone(d + '/phone') == (a, seed) and len(a['dropbear_ed25519_host_key']) == 83 and a['authorized_keys'].startswith(b'ssh-ed25519 AAAA')
    with open(d + '/phone/id_phone', 'rb') as f:
        assert b'\r' not in f.read()


def os_languages(d):
    """the first-start settings, and every message in every language with the same things to fill in"""
    import languages, plistlib, small, string, texts
    assert languages.settings('fr', 'BE') == (['fr-BE', 'en-US'], 'fr_BE') and languages.settings('zh-Hant-HK', 'HK') == (['zh-Hant-HK', 'en-US'], 'zh-Hant_HK')
    assert languages.settings('en', 'US') == (['en-US'], 'en_US') and languages.nearest('fr', '', 'CH') == 'fr' and languages.nearest('xx') == 'en'
    for bad in (('xx', 'FR'), ('fr', 'fr'), ('fr', '../'), ('fr', '')):
        try:
            languages.settings(*bad)
        except ValueError:
            continue
        raise AssertionError(bad)
    holes = lambda t: {f for _, f, _, _ in string.Formatter().parse(t) if f}
    assert all(holes(texts.EN[k]) == holes(texts.FR[k]) for k in texts.EN)
    for f in ('var/preferences/FeatureFlags/Domain/x.plist', 'var/hakios-store.conf', 'var/keybags/persona.kb') + tuple('var/mobile/Library/Preferences/' + n for n in (
            *(f'com.apple.{x}.plist' for x in ('assistant.support', 'coremedia', 'frontboard', 'keyboard.preferences', 'migration', 'purplebuddy', 'springboard', 'VideoProcessing')),
            'com.apple.imdsmsrecordstore.plist', 'ByHost/com.apple.imdsmsrecordstore..plist')):
        small.put(f'{d}/tree/{f}', b'x')
    for lang in (('fr', 'FR'), ('ja', 'JP')):                   # (made again over the first: the last one counts, once)
        small.personal(d + '/tree', '', 'Europe/Paris', languages.settings(*lang))
    with open(d + '/tree/etc/var.skel', 'rb') as f:
        skel = f.read()
    where = '/var/mobile/Library/Preferences/.GlobalPreferences.plist'
    assert skel.count(f'f\t600\t501\t501\t/private{where}\t{where}\n'.encode()) == 1 and b'\r' not in skel and len(skel) < 16384
    with open(d + '/tree' + where, 'rb') as f:
        assert plistlib.load(f) == {'AppleLanguages': ['ja-JP', 'en-US'], 'AppleLocale': 'ja_JP'}


def pretend_phone(d):
    """phone.py with a fastboot that writes down what it is told"""
    import phone
    fake = d + '/fake.py'
    with open(fake, 'w') as f:
        f.write('''import os, sys
a = sys.argv[1:]
open(os.environ['FAKE_LOG'], 'a').write(' '.join(a) + chr(10))
if a[0] == '-s': a = a[2:]
e = os.environ.get
if a == ['devices']: print('X1\\tfastboot') if not e('FAKE_NONE') else None
elif a[0] == 'getvar': print(a[1] + ': ' + {'product': e('FAKE_PRODUCT', 'shiba'), 'unlocked': e('FAKE_UNLOCKED', 'yes'), 'partition-size:userdata': '0x1000000'}[a[1]], file=sys.stderr)
elif a[:2] == ['flash', 'userdata']:
    for i in (1, 2): print(f"Sending sparse 'userdata' {i}/2 (4 KB) OKAY")
''')
    run = subprocess.run
    class Phone(phone.Phone):
        def _run(self, *args, timeout=20):
            r = run([sys.executable, fake, *(['-s', self.serial] if self.serial else []), *args], capture_output=True, text=True)
            return r.returncode, r.stdout + r.stderr
    popen = subprocess.Popen
    phone.subprocess = type('S', (), {'Popen': staticmethod(lambda a, **k: popen([sys.executable, fake] + a[1:], **k)), 'PIPE': subprocess.PIPE, 'STDOUT': subprocess.STDOUT})
    os.environ['FAKE_LOG'] = d + '/log'
    def go(blocks=4096, **env):
        open(d + '/log', 'w').close()
        os.environ.update(env)
        p, seen = Phone('fastboot'), []
        try:
            p.find() and p.install('U', 'B', blocks, lambda a, b: seen.append((a, b)))
            said = ''
        except phone.PhoneError as e:
            said = str(e)
        for k in env:
            del os.environ[k]
        with open(d + '/log') as f:
            log = f.read()
        assert not any(w in log for w in ('oem', 'super', 'flashing', 'bootloader')), log
        return said, 'flash ' in log or 'active' in log, seen, log
    said, wrote, seen, log = go()
    assert not said and seen == [(1, 2), (2, 2)] and log.count('flash ') == 2 and 'flash userdata U' in log and 'flash boot_a B' in log, (said, log)
    for blocks, env in ((4096, {'FAKE_PRODUCT': 'akita'}), (4096, {'FAKE_UNLOCKED': 'no'}), (5, {}), (4096, {'FAKE_NONE': '1'})):
        said, wrote, _, log = go(blocks, **env)
        assert not wrote and (said or env.get('FAKE_NONE')), (env, log)


def window(d):
    """the window opens, without a screen"""
    os.environ.update(QT_QPA_PLATFORM='offscreen', HAKIOS_LANG='fr', HAKIOS_KIT=d + '/kit', XDG_CONFIG_HOME=d, APPDATA=d)
    import window as w
    app, shown = w.gui()
    win = shown[0]
    app.processEvents()
    assert win.isVisible() and not win.go.isEnabled()
    win.agree.setChecked(True)
    assert not win.go.isEnabled()           # no kit: no further
    os.makedirs(d + '/kit', exist_ok=True)
    with open(d + '/kit/version', 'w') as f:
        f.write('x')
    win.refresh()
    win.go.click()
    assert win.pages.currentIndex() == 1
    win.os_language.setCurrentIndex(win.os_language.findData('ja'))
    before = win.go.text()
    win.speaks.setCurrentIndex(win.speaks.findData('en'))
    win.on_speak()
    app.processEvents()
    win = shown[0]
    assert len(shown) == 1 and win.go.text() != before and win.pages.currentIndex() == 1 and win.os_language.currentData() == 'ja' and win.agree.isChecked()
    win.close()


def main():
    import engine
    tool = engine.native(os.path.abspath(sys.argv[1]))
    failed = 0
    for name, test in (('pacstrip', lambda d: pacstrip(tool, d)), ('decoders', lambda d: decoders()), ('system volume', lambda d: system_volume(tool, d)),
                       ('firmware', firmware_files), ('keys', own_keys), ('languages', os_languages), ('phone', pretend_phone), ('window', window)):
        t = time.time()
        d = tempfile.mkdtemp()
        try:
            test(d)
            print(f'ok      {name} ({time.time() - t:.1f} s)', flush=True)
        except Exception:
            import traceback
            failed += 1
            print(f'FAILED  {name}\n{traceback.format_exc()}', flush=True)
        shutil.rmtree(d)
    sys.exit(bool(failed))


if __name__ == '__main__':
    main()
