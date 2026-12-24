"""The user's iOS, file by file: from the unpacked directories (Folder) or straight from the IPSW's disk images (Volumes)."""
import os, posixpath, stat


class Folder:
    """ios26/ as darwin/tools/unpack.sh leaves it: rootfs/, cryptex/os, cryptex/app, var.skel"""
    def __init__(self, top):
        self.top = top

    def _p(self, volume, path):
        return os.path.join(self.top, {'root': 'rootfs', 'os': 'cryptex/os', 'app': 'cryptex/app'}[volume], path)

    def read(self, volume, path):
        return open(self._p(volume, path), 'rb').read()

    def names(self, volume, path):
        p = self._p(volume, path)
        return sorted(os.listdir(p)) if os.path.isdir(p) else []

    def isfile(self, volume, path):
        return os.path.isfile(self._p(volume, path))


class Volumes:
    """The same questions to volume.Volume tables of the IPSW's own images."""
    def __init__(self, **volumes):
        self.v, self.dirs = volumes, {}

    def _entries(self, volume, oid):
        key = (volume, oid)
        if key not in self.dirs:
            self.dirs[key] = dict(self.v[volume].children.get(oid, ()))
        return self.dirs[key]

    def _find(self, volume, path, depth=0):
        v, oid, done = self.v[volume], 2, []
        parts = [p for p in path.split('/') if p]
        for n, part in enumerate(parts):
            oid = self._entries(volume, oid).get(part)
            if oid is None:
                return None
            if stat.S_ISLNK(v.mode(oid)):
                if depth > 20:
                    return None
                target = v.link(oid)
                new = target if target.startswith('/') else posixpath.normpath('/'.join(done + [target]))
                return self._find(volume, '/'.join([new] + parts[n + 1:]), depth + 1)
            done.append(part)
        return oid

    def read(self, volume, path):
        oid = self._find(volume, path)
        if oid is None:
            raise FileNotFoundError(f'{volume}: {path}')
        return self.v[volume].source(oid).read()

    def names(self, volume, path):
        oid = self._find(volume, path)
        return sorted(self._entries(volume, oid)) if oid is not None else []

    def isfile(self, volume, path):
        oid = self._find(volume, path)
        return oid is not None and stat.S_ISREG(self.v[volume].mode(oid))
