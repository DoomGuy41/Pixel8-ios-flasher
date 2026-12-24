"""The small image /hakios: the kit's tree and what comes from the user's own IPSW, phone firmware and computer.

The scripts of the repository (mkjobs.py, jobs.py) run as they are, on a small copy of the few lists they read."""
import contextlib, io, os, plistlib, runpy, shutil, sys, tempfile
JOBS = '''com.apple.notifyd com.apple.cfprefsd.xpc.daemon com.apple.cfprefsd.xpc.daemon.system com.apple.logd com.apple.syslogd
com.apple.distnoted.xpc.daemon com.apple.diagnosticd com.apple.fseventsd com.apple.containermanagerd com.apple.containermanagerd.system
com.apple.runningboardd com.apple.backboardd com.apple.mobile.usermanagerd com.apple.mobilegestalt.xpc com.apple.lsd com.apple.powerd
com.apple.analyticsd com.apple.logd_helper com.apple.iconservices.iconservicesagent com.apple.pluginkit.pkd com.apple.SpringBoard
com.apple.wifid com.apple.mobile.lockdown'''.split()
CRYPTEX = {'/System/Cryptexes/OS/': 'os', '/System/Cryptexes/App/': 'app'}


def put(path, data):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, 'wb') as f:
        f.write(data)


def script(path, argv, env):
    """One of our scripts in this process (the packaged application has no Python to start)."""
    old_argv, old_env, out = sys.argv, dict(os.environ), io.StringIO()
    try:
        sys.argv = [path] + argv
        os.environ.update(env)
        with contextlib.redirect_stdout(out):
            runpy.run_path(path, run_name='__main__')
    finally:
        sys.argv = old_argv
        os.environ.clear()
        os.environ.update(old_env)
    return out.getvalue()


def lists(system, work):
    """The IPSW's lists our scripts read, as a tiny unpacked system in WORK; an empty file stands for each job's program."""
    root = work + '/rootfs/'
    for d in ('System/Library/LaunchDaemons', 'System/Library/LaunchAngels', 'System/Library/xpc'):
        for name in system.names('root', d):
            if not system.isfile('root', f'{d}/{name}'):
                continue
            data = system.read('root', f'{d}/{name}')
            put(root + d + '/' + name, data)
            if d.endswith('xpc') or not name.endswith('.plist'):
                continue
            job = plistlib.loads(data)
            program = job.get('Program') or (job.get('ProgramArguments') or [''])[0]
            if not program.startswith('/'):
                continue
            volume, path, place = 'root', program.lstrip('/'), root
            for prefix, v in CRYPTEX.items():
                if program.startswith(prefix):
                    volume, path, place = v, program[len(prefix):], work + ('/cryptex/' if v == 'os' else '/cryptex-app/')
            if system.isfile(volume, path) and not os.path.exists(place + path):
                put(place + path, b'')


def applications(system):
    names = set()
    for base in ('Applications', 'private/var/staged_system_apps'):
        for app in system.names('root', base):
            if app.endswith('.app') and system.isfile('root', f'{base}/{app}/Info.plist'):
                info = plistlib.loads(system.read('root', f'{base}/{app}/Info.plist'))
                name = info.get('CFBundleExecutable') if 'hidden' not in info.get('SBAppTags', []) else None
                if name and ' ' not in name:
                    names.add(name)
    if not names:
        raise RuntimeError('no applications in this iOS')
    return sorted(names)


def build(kit, system, tree, work, var_skel, var_template, firmware=None, ssh=None, zone='UTC', language=None):
    """TREE: the small image's directory; WORK gets jobs26/ (for the system image). system: see system.py."""
    shutil.copytree(kit + '/tree', tree)
    version = plistlib.loads(system.read('root', 'System/Library/CoreServices/SystemVersion.plist'))
    if version['ProductBuildVersion'] != '23G90':
        raise RuntimeError(f"iOS {version['ProductVersion']} ({version['ProductBuildVersion']}): only 26.6.2 (23G90) works")
    # launchd's jobs
    lists(system, work)
    shutil.copytree(work + '/rootfs/System/Library/xpc', work + '/ios26/image-tree-full/System/Library/xpc')
    jobs = work + '/jobs26'
    os.makedirs(jobs)
    shutil.copy(kit + '/scripts/demo.plist', jobs)
    script(kit + '/scripts/mkjobs.py', ['--rest', work + '/rootfs', jobs] + JOBS, {'ALLOW': 'audio bluetooth locationd nfcd ', 'IOS': '/ios26'})
    os.remove(jobs + '/com.apple.ScreenTimeAgent.plist')
    # the list as the system image has it (mkimage26.py write_job_cache), then with what the small image shows over it (jobs.py)
    cache_path = work + '/ios26/image-tree-full/System/Library/xpc/launchd.plist'
    cache = plistlib.load(open(cache_path, 'rb'))
    angels = set(os.listdir(work + '/rootfs/System/Library/LaunchAngels'))
    cache['LaunchDaemons'] = {f"/System/Library/{'LaunchAngels' if n in angels else 'LaunchDaemons'}/{n}": plistlib.load(open(f'{jobs}/{n}', 'rb'))
                              for n in sorted(os.listdir(jobs)) if n.endswith('.plist')}
    put(cache_path, plistlib.dumps(cache, fmt=plistlib.FMT_BINARY))
    put(work + '/ios26/rootfs/System/Library/xpc/launchd.plist', system.read('root', 'System/Library/xpc/launchd.plist'))
    os.makedirs(work + '/tools')
    shutil.copy(kit + '/scripts/jobs.py', work + '/tools/')
    script(work + '/tools/jobs.py', [], {})
    shutil.copytree(work + '/ios26/root26-darwin-tree/xpc', tree + '/xpc')
    # the media lists of the model
    d83 = 'System/Library/Frameworks/MediaToolbox.framework/D83'
    for name in system.names('root', d83):
        if name.endswith('.plist'):
            put(f'{tree}/media/D83/{name}', system.read('root', f'{d83}/{name}'))
    # text files
    put(tree + '/etc/motd', f"Darwin with iOS {version['ProductVersion']} {version['ProductBuildVersion']} user space, HakiOS\n".encode())
    apps, lines = applications(system), []
    for line in open(tree + '/etc/inject.conf'):
        w = line.split()
        lines.append(' '.join([x for x in w if x != '@apps'] + apps if '@apps' in w else w))
    text = ('\n'.join(lines) + '\n').encode()
    if len(text) >= 4096:
        raise RuntimeError('inject.conf is longer than the kernel takes')
    put(tree + '/etc/inject.conf', text)
    put(tree + '/etc/var-apfs.tmpl', var_template)
    os.makedirs(tree + '/LaunchDaemons', exist_ok=True)
    if firmware:
        shutil.copytree(firmware, tree + '/fw')
    personal(tree, var_skel, zone, language, ssh)
    return jobs


def personal(tree, var_skel, zone, language=None, ssh=None):
    """What is one user's in the small image, and can be made again alone: time zone, language (AppleLanguages, AppleLocale), SSH keys."""
    start = []
    if language:
        data = plistlib.dumps({'AppleLanguages': language[0], 'AppleLocale': language[1]}, fmt=plistlib.FMT_BINARY)
        for home, user in (('mobile', 501), ('root', 0)):
            path = f'/var/{home}/Library/Preferences/.GlobalPreferences.plist'
            put(tree + path, data)
            start.append(f'f\t600\t{user}\t{user}\t/private{path}\t{path}')
    put(tree + '/etc/var.skel', (skeleton(var_skel, tree, zone) + ''.join(x + '\n' for x in start)).encode())
    for name, data in (ssh or {}).items():
        put(f'{tree}/etc/ssh/{name}', data)
        os.chmod(f'{tree}/etc/ssh/{name}', 0o600)
    if ssh:
        os.chmod(tree + '/etc/ssh', 0o700)


def skeleton(base, tree, zone):
    """/private/var's template (root26-darwin.sh): the IPSW's directories, the time zone, our files."""
    out = []
    for line in base.splitlines():
        if line == 'l\t/usr/share/zoneinfo\t/private/var/db/timezone/zoneinfo':
            line = 'l\t/usr/share/zoneinfo.default\t/private/var/db/timezone/zoneinfo'
        elif line.startswith('l\t/var/db/timezone/zoneinfo/') and line.endswith('\t/private/var/db/timezone/localtime'):
            line = f'l\t/var/db/timezone/zoneinfo/{zone}\t/private/var/db/timezone/localtime'
        out.append(line)
    m = 'mobile/Library/Preferences'
    out += [f'd\t755\t0\t0\t/private/var/root/Library/Preferences/ByHost', f'd\t755\t501\t501\t/private/var/{m}/ByHost']
    own = [m + '/com.apple.' + n + '.plist' for n in ('assistant.support', 'coremedia', 'frontboard',
           'keyboard.preferences', 'migration', 'purplebuddy', 'springboard', 'VideoProcessing')]
    out += [f'f\t644\t501\t501\t/private/var/{f}\t/var/{f}' for f in own]
    out += ['d\t700\t501\t501\t/private/var/mobile/tmp', 'd\t1777\t0\t0\t/private/var/db/hakios-metal-cache']
    out += [f'f\t600\t501\t501\t/private/var/{m}/{n}\t/var/{m}/{n}' for n in ('com.apple.imdsmsrecordstore.plist', 'ByHost/com.apple.imdsmsrecordstore..plist')]
    out += ['d\t700\t0\t0\t/private/var/keybags', 'f\t600\t0\t0\t/private/var/keybags/persona.kb\t/var/keybags/persona.kb']
    ff = 'preferences/FeatureFlags'
    out += [f'd\t755\t0\t0\t/private/var/{ff}', f'd\t755\t0\t0\t/private/var/{ff}/Domain']
    out += [f'f\t644\t0\t0\t/private/var/{ff}/Domain/{n}\t/var/{ff}/Domain/{n}' for n in sorted(os.listdir(f'{tree}/var/{ff}/Domain'))]
    out += ['f\t644\t0\t0\t/private/var/hakios-store.conf\t/var/hakios-store.conf']
    out += [f'd\t755\t501\t501\t/private/var/mobile/Library/{d}' for d in ('CoreDuet', 'CoreDuet/Knowledge')]
    for line in out:
        if line.startswith('f\t') and not os.path.isfile(tree + line.split('\t')[5]):
            raise RuntimeError('the kit has no ' + line.split('\t')[5])
    return '\n'.join(out) + '\n'


def manifest(tree):
    """Every file's mode for mkapfs.py (its manifest=), the same whatever the computer keeps of modes: Windows keeps none."""
    out = ['40755\t0\t0\t.']
    for base, dirs, files in os.walk(tree):
        for name in sorted(dirs + files):
            path = os.path.join(base, name)
            rel = os.path.relpath(path, tree).replace(os.sep, '/')
            if os.path.isdir(path):
                mode = 0o40700 if rel == 'etc/ssh' else 0o40755
            else:
                with open(path, 'rb') as f:
                    program = f.read(4) == b'\xcf\xfa\xed\xfe'
                mode = 0o100600 if rel.startswith('etc/ssh/') else 0o100755 if program or rel == 'etc/rc' else 0o100644
            out.append(f'{mode:o}\t0\t0\t{rel}')
    return '\n'.join(out) + '\n'
