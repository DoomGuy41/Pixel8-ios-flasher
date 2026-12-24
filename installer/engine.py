"""The installation, step by step, for the window (window.py) or a terminal (engine.py --help). A step that is done is not done again:
its result is in the work folder. Nothing here writes to the phone: that is phone.py."""
import json, os, plistlib, shutil, sys, time
from concurrent.futures import ProcessPoolExecutor
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [HERE, os.path.join(HERE, '..', 'hakios')]
IOS_URL = 'https://updates.cdn-apple.com/2026SummerFCS/dbf69af4-cc4b-4533-894c-6991b6306d65/iPhone16,1_26.6.2_23G90_Restore.ipsw'
MODEL, BUILD = 'iPhone16,1', '23G90'
SYSTEM_BLOCKS = 2900229             # of userdata, before /private/var (and the table's copy after it)
ROOM = 27 << 30                     # what the work folder holds at most, and a little more


from texts import Said as Stop


def native(folder):
    name = {'win32': 'windows-x86_64', 'darwin': 'macos-' + ('arm64' if os.uname().machine == 'arm64' else 'x86_64') if sys.platform == 'darwin' else ''}.get(sys.platform, 'linux-x86_64')
    end, lib = {'win32': ('.exe', '.dll'), 'darwin': ('', '.dylib')}.get(sys.platform, ('', '.so'))
    folder = os.path.join(folder, name)
    codec = os.path.join(folder, 'imgcodec' + lib)
    os.environ['LZFSE_LIB'] = os.environ['ZBITMAP_LIB'] = codec       # (the processes started from here on have it too)
    return os.path.join(folder, 'pacstrip' + end)


class Engine:
    def __init__(self, kit, tools, work, phone, ios=IOS_URL, factory=None, userdata_blocks=28675605, zone='UTC', language=('en', 'US'), report=None, workers=None):
        """phone: the folder of this phone's keys; language: of languages.IOS, and the region; ios, factory: files, or https addresses; report(step, fraction or None)"""
        import firmware, languages
        self.language, self.settings = '-'.join(language), languages.settings(*language)
        self.kit, self.work, self.phone = kit, work, phone
        self.ios, self.factory = ios, factory or firmware.URL
        self.blocks, self.zone, self.workers = userdata_blocks, zone, workers or min(os.cpu_count() or 1, 16)
        self.report = report or (lambda step, part: None)
        self.pacstrip = native(tools)
        os.makedirs(work, exist_ok=True)
        self.state_path = os.path.join(work, 'done.json')
        try:
            with open(self.state_path) as f:
                self.state = json.load(f)
        except (OSError, ValueError):
            self.state = {}

    def at(self, *p):
        return os.path.join(self.work, *p)

    def step(self, name, make, *results, key=''):
        """make() unless its results are there from an earlier run with the same key"""
        key = str(key)
        if self.state.get(name) == key and all(os.path.exists(self.at(r)) for r in results):
            return
        self.state.pop(name, None)
        self.report(name, 0)
        make(lambda done, total: self.report(name, done / total if total else None))
        self.state[name] = key
        with open(self.state_path + '.new', 'w') as f:
            json.dump(self.state, f)
        os.replace(self.state_path + '.new', self.state_path)
        self.report(name, 1)

    def run(self):
        if len(os.path.abspath(self.work)) > 120:
            raise Stop('e_path')
        if 'system' not in self.state:
            have = sum(os.path.getsize(os.path.join(b, f)) for b, _, fs in os.walk(self.work) for f in fs)
            free = shutil.disk_usage(self.work).free
            if free + have < ROOM:
                raise Stop('e_room', need=(ROOM - have) >> 30, free=free >> 30)
        try:
            self.steps()
        except SystemExit as e:                                 # (how our command-line tools say it)
            raise Stop('e_other', why=str(e)) from None
        return self.at('userdata.simg'), self.at('boot.img')

    def steps(self):
        import aea, firmware
        # --- iOS: what is needed of the IPSW, nothing else
        source = aea.Source(self.ios)
        def manifest(progress):
            aea.get(source, 'BuildManifest.plist', self.at('BuildManifest.plist'))
            with open(self.at('BuildManifest.plist'), 'rb') as f:
                m = plistlib.load(f)
            if m['ProductBuildVersion'] != BUILD or MODEL not in m['SupportedProductTypes']:
                raise Stop('e_ipsw', version=m['ProductVersion'], build=m['ProductBuildVersion'], models=', '.join(m['SupportedProductTypes']))
        self.step('ios', manifest, 'BuildManifest.plist', key=self.ios)
        with open(self.at('BuildManifest.plist'), 'rb') as f:
            parts = plistlib.load(f)['BuildIdentities'][0]['Manifest']
        def image(key, out):
            name = parts[key]['Info']['Path']
            if name.endswith('.aea'):
                return lambda progress: aea.decrypt(source, name, self.at(out), progress=progress)
            return lambda progress: aea.get(source, name, self.at(out))
        self.step('devicetree', image('DeviceTree', 'devicetree.im4p'), 'devicetree.im4p')
        self.step('app', image('Cryptex1,AppOS', 'app.dmg'), 'app.dmg')
        # --- the phone's firmware
        def phone_firmware(progress):
            try:
                firmware.partition(self.factory, 'vendor.img', self.at('vendor.img'), progress)
                firmware.phone(self.at('vendor.img'), self.kit, self.at('fw'))
            except (ValueError, KeyError, FileNotFoundError) as e:
                raise Stop('e_other', why=f'Google: {e}') from e
            os.unlink(self.at('vendor.img'))
        self.step('firmware', phone_firmware, 'fw', key=self.factory)
        final = f'{self.blocks} {self.kit_version()}'
        if self.state.get('system') != final or not os.path.exists(self.at('userdata.simg')):
            self.step('system files', image('OS', 'root.dmg'), 'root.dmg')
            if not (self.state.get('cache') == '' and os.path.exists(self.at('rest.pickle'))):
                self.step('libraries', image('Cryptex1,SystemOS', 'os.dmg'), 'os.dmg')
            self.step('cache', self.cache, 'dyld', 'rest.pickle', 'rest.bin')
        self.step('system', self.system, 'userdata.simg', 'small', 'var.skel', key=final)
        self.step('boot', self.boot, 'boot.img', key=f'{final} {self.zone} {self.language}')

    def read(self, *path):
        with open(os.path.join(self.kit, *path), 'rb') as f:
            return f.read()

    def kit_version(self):
        return self.read('version').decode().strip()

    def cache(self, progress):
        import dyld, pickle, volume
        shutil.rmtree(self.at('dyld'), ignore_errors=True)
        with ProcessPoolExecutor(1) as pool:                    # (a process of its own: its memory goes with it)
            v = pool.submit(volume.Volume, self.at('os.dmg')).result()
        dyld.make(v, self.at('dyld'), self.pacstrip, os.path.join(self.kit, 'scripts', 'fips26.py'), progress)
        rest = volume.Kept(v, self.at('rest.bin'), (dyld.WHERE,))
        with open(self.at('rest.pickle'), 'wb') as f:
            pickle.dump(rest, f)
        volume.forget()
        os.unlink(self.at('os.dmg'))                            # 5 GB, and nothing of it is needed any more

    def system(self, progress):
        import pickle, small, sysimage, system, userdata, varskel, volume
        kit = lambda *p: os.path.join(self.kit, *p)
        with ProcessPoolExecutor(2) as pool:
            root, app = pool.map(volume.Volume, [self.at('root.dmg'), self.at('app.dmg')])
        with open(self.at('rest.pickle'), 'rb') as f:
            rest = pickle.load(f)
        for d in ('small', 'made'):
            shutil.rmtree(self.at(d), ignore_errors=True)
        skel = varskel.skeleton(root, self.read('scripts', 'mkvarskel.py').decode())
        with open(self.at('var.skel'), 'wb') as f:
            f.write(skel.encode())
        jobs = small.build(self.kit, system.Volumes(root=root, os=rest, app=app), self.at('small'), self.at('made'), skel, userdata.empty_var(kit('var.zip'), self.blocks - SYSTEM_BLOCKS),
                           self.at('fw', 'firmware', 'fw'))
        entries = sysimage.tree(root, rest, app, jobs, kit('boot', 'stage0'), self.at('dyld'))
        del root, app
        userdata.build(self.at('userdata.simg'), self.blocks, self.read('boot', 'flashboot.apfs'),
                       lambda region: sysimage.write(entries, region, self.pacstrip, workers=self.workers, progress=progress))

    def boot(self, progress):
        """The boot image: seconds, so another language or time zone does not mean another hour"""
        import bootimg, keys, mkapfs, small
        kit = lambda *p: os.path.join(self.kit, *p)
        secret, seed = keys.of_phone(self.phone)
        with open(self.at('var.skel'), 'rb') as f:
            small.personal(self.at('small'), f.read().decode(), self.zone, self.settings, secret)
        with open(self.at('small.manifest'), 'w', newline='\n') as f:
            f.write(small.manifest(self.at('small')))
        top = mkapfs.read_tree(self.at('small'))
        mkapfs.apply_manifest(top, self.at('small.manifest'))
        with open(self.at('small.spool'), 'w+b') as spool, open(self.at('small.apfs'), 'wb') as out:
            c = mkapfs.Container([mkapfs.Volume(0, 'hakios', top, True, 1683900000 * 1000000000, spool, ['fw'])], 256, 'root26-darwin.apfs')
            c.layout()
            c.write(out)
        os.unlink(self.at('small.spool'))
        small.script(kit('scripts', 'mkidentity.py'), ['--blob', self.at('identity'), self.at('devicetree.im4p')], {})
        made = {}
        for name in ('small.apfs', 'identity'):
            with open(self.at(name), 'rb') as f:
                made[name] = f.read()
        cmdline = f"{self.read('boot', 'cmdline').decode().strip()} epoch={int(time.time())} identity={seed:016x}"
        pay = bootimg.payload([('kernel', self.read('boot', 'kernel')), ('ramdisk', made['small.apfs']), ('identity', made['identity'])],
                              cmdline, os.path.getsize(kit('boot', 'flashboot.apfs')))
        with open(self.at('boot.img'), 'wb') as f:
            f.write(bootimg.boot_image(self.read('boot', 'bootshim.bin'), self.read('boot', 'uefi.fd'), pay))


OURS = ('BuildManifest.plist', 'devicetree.im4p', 'app.dmg', 'root.dmg', 'os.dmg', 'rest.bin', 'rest.pickle', 'dyld', 'fw', 'small', 'made', 'small.apfs',
        'small.manifest', 'small.spool', 'var.skel', 'vendor.img', 'identity', 'userdata.simg', 'boot.img', 'done.json', 'done.json.new')


def clean(work):
    """Deletes what the engine makes in its folder, by name: anything else in it stays, and the folder with it."""
    for name in OURS:
        path = os.path.join(work, name)
        if os.path.isdir(path) and not os.path.islink(path):
            shutil.rmtree(path)
        elif os.path.lexists(path):
            os.unlink(path)
    try:
        os.rmdir(work)
    except OSError:
        pass


def main():
    import argparse
    ap = argparse.ArgumentParser(description='Makes userdata.simg and boot.img for a Pixel 8 (flashing them is another matter: phone.py)')
    ap.add_argument('work')
    ap.add_argument('--kit', required=True)
    ap.add_argument('--tools', required=True, help="native/build.py's output")
    ap.add_argument('--phone', required=True, help="the folder for this phone's keys")
    ap.add_argument('--ipsw', default=IOS_URL)
    ap.add_argument('--factory')
    ap.add_argument('--blocks', type=int, default=28675605)
    ap.add_argument('--zone', default='UTC')
    ap.add_argument('--language', default='en', help='one of languages.py')
    ap.add_argument('--region', default='US')
    a = ap.parse_args()
    last = [None, 0]
    def report(step, part):
        if step != last[0] or part in (0, 1) or time.time() - last[1] > 15:
            last[:] = step, time.time()
            print(f'{time.strftime("%H:%M:%S")} {step} {"" if part is None else format(part, ".0%")}', flush=True)
    try:
        print(*Engine(a.kit, a.tools, a.work, a.phone, a.ipsw, a.factory, a.blocks, a.zone, (a.language, a.region), report).run(), sep='\n')
    except Stop as e:
        sys.exit(str(e))


if __name__ == '__main__':
    main()
