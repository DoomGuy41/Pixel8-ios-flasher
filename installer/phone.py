"""The phone, through Google's fastboot. This file has the only commands the installer ever gives it: questions, flashing `userdata` and
`boot_a`, the active slot, unlocking when the user asks, and restarting. Nothing here locks the bootloader or writes another partition:
with this installed, a locked bootloader can leave a phone that starts nothing."""
import os, re, shutil, stat, subprocess, sys, urllib.request, zipfile
TOOLS = 'https://dl.google.com/android/repository/platform-tools-latest-{}.zip'
NONE = {'creationflags': 0x08000000} if sys.platform == 'win32' else {}     # no console window for each command


from texts import Said as PhoneError


def fetch(folder, progress=None):
    """fastboot: the one installed, else Google's own platform-tools, downloaded into folder"""
    name = 'fastboot.exe' if sys.platform == 'win32' else 'fastboot'
    mine = os.path.join(folder, 'platform-tools', name)
    if os.path.exists(mine):
        return mine
    if found := shutil.which('fastboot'):
        return found
    os.makedirs(folder, exist_ok=True)
    archive = os.path.join(folder, 'platform-tools.zip')
    system = {'win32': 'windows', 'darwin': 'darwin'}.get(sys.platform, 'linux')
    with urllib.request.urlopen(TOOLS.format(system), timeout=60) as r, open(archive, 'wb') as f:
        total, done = int(r.headers.get('Content-Length') or 0), 0
        while d := r.read(1 << 18):
            f.write(d)
            done += len(d)
            if progress:
                progress(done, total)
    with zipfile.ZipFile(archive) as z:
        z.extractall(folder)
    os.unlink(archive)
    os.chmod(mine, os.stat(mine).st_mode | stat.S_IXUSR | stat.S_IXGRP | stat.S_IXOTH)
    return mine


class Phone:
    def __init__(self, fastboot):
        self.fastboot, self.serial = fastboot, None

    def _run(self, *args, timeout=20):
        try:
            r = subprocess.run([self.fastboot, *(['-s', self.serial] if self.serial else []), *args], capture_output=True, text=True, errors='replace',
                               timeout=timeout, **NONE)
        except subprocess.TimeoutExpired:
            raise PhoneError('e_silent') from None
        return r.returncode, r.stdout + r.stderr

    def find(self):
        """the serial number of the one phone in fastboot, or None"""
        self.serial = None
        _, out = self._run('devices')
        found = re.findall(r'^(\S+)\s+fastboot', out, re.M)
        if len(found) > 1:
            raise PhoneError('e_many')
        self.serial = found[0] if found else None
        return self.serial

    def ask(self, name):
        code, out = self._run('getvar', name)
        m = re.search(rf'^(?:\(bootloader\) )?{re.escape(name)}: *(\S*)', out, re.M)
        return m.group(1) if m and not code else None

    def check(self):
        """{'product', 'unlocked', 'blocks'} after refusing any phone that is not a Pixel 8"""
        product = self.ask('product')
        if product != 'shiba':
            raise PhoneError('e_model', product=product)
        size = self.ask('partition-size:userdata')
        try:
            blocks = int(size, 16) // 4096
        except (TypeError, ValueError):
            raise PhoneError('e_size') from None
        return {'product': product, 'unlocked': self.ask('unlocked') == 'yes', 'blocks': blocks}

    def unlock(self):
        """Asks the phone to unlock: it then shows its own question, answered with its keys. Erases the phone."""
        code, out = self._run('flashing', 'unlock', timeout=600)
        if code:
            raise PhoneError('e_other', why=out.strip()[-400:])

    def _flash(self, partition, path, progress=None):
        if partition not in ('userdata', 'boot_a'):
            raise ValueError(partition)
        p = subprocess.Popen([self.fastboot, '-s', self.serial, 'flash', partition, path], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True,
                             errors='replace', bufsize=1, **NONE)
        said = []
        for line in p.stdout:
            said.append(line.strip())
            m = re.search(r"Sending sparse '[^']+' (\d+)/(\d+)", line)
            if m and progress:
                progress(int(m.group(1)), int(m.group(2)))
        if p.wait():
            raise PhoneError('e_write', partition=partition, why=' '.join(said[-3:]))

    def install(self, userdata, boot, blocks, progress=None):
        """The whole installation. ERASES the phone's data. blocks: the size the images were made for."""
        state = self.check()
        if not state['unlocked']:
            raise PhoneError('e_locked')
        if state['blocks'] != blocks:
            raise PhoneError('e_other_size')
        self._flash('userdata', userdata, progress)
        self._flash('boot_a', boot)
        code, out = self._run('--set-active=a')
        if code:
            raise PhoneError('e_other', why=out.strip()[-400:])
        self._run('reboot')
