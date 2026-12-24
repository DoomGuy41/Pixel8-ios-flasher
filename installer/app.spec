# pyinstaller app.spec: the installer as a program (KIT= the kit, NATIVE= native/build.py's output). For the computer it runs on:
# Windows' is made on Windows, the Mac's on a Mac (.github/workflows/build.yml does the three).
import os, sys
here, top = SPECPATH, os.path.dirname(SPECPATH)
native = {'win32': ['windows-x86_64'], 'darwin': ['macos-arm64', 'macos-x86_64']}.get(sys.platform, ['linux-x86_64'])
NATIVE = os.environ['NATIVE']
data = [(os.path.join(NATIVE, n), 'native/' + n) for n in native]
if os.environ.get('KIT'):
    data.append((os.environ['KIT'], 'kit'))
# (what only the kit's scripts import, which are data here)
hidden = ['glob', 'plistlib', 'mmap', 'ctypes.util', 'importlib.util', 'aea', 'apfs', 'mkapfs', 'dmg', 'bootimg', 'camtables', 'dyld', 'engine', 'ext4', 'firmware', 'keys', 'languages', 'phone',
          'small', 'sysimage', 'system', 'texts', 'userdata', 'varskel', 'volume']
a = Analysis([os.path.join(here, 'window.py')], pathex=[here, top + '/hakios'], datas=data, hiddenimports=hidden,
             excludes=['tkinter', 'numpy', 'PIL', 'PySide6.QtNetwork', 'PySide6.QtQml', 'PySide6.QtQuick'])
pyz = PYZ(a.pure)
opts = [('X utf8_mode=1', None, 'OPTION')]
NAME = 'iOS-Pixel8-Installer'
gui = EXE(pyz, a.scripts, opts, exclude_binaries=True, name=NAME, console=False, contents_directory='lib')
child = EXE(pyz, a.scripts, opts, exclude_binaries=True, name='engine', console=True, contents_directory='lib')
out = COLLECT(gui, child, a.binaries, a.datas, name=NAME)
if sys.platform == 'darwin':
    BUNDLE(out, name=NAME + '.app', bundle_identifier='io.github.doomguy41.hakios-pixel8-installer')
