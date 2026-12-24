"""One APFS volume of a disk image, read whole into tables in one pass of its trees: iOS has some 300000 files, and looking each
one up in the trees takes minutes. A file's contents are asked for by a Source, which other processes can read by themselves."""
import os, stat, struct, sys
sys.path.insert(0, os.environ.get('HAKIOS_APFS') or os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), 'hakios'))
import apfs

_open = {}


def _raw(path, off, length):
    if path not in _open:
        _open[path] = open(path, 'rb', buffering=0)
    f = _open[path]
    f.seek(off)
    data = f.read(length)
    while len(data) < length:
        more = f.read(length - len(data))
        if not more:
            raise EOFError(f'{path} is cut short')
        data += more
    return data


def forget():
    """Closes the images this process reads: Windows deletes no file that is open."""
    while _open:
        _open.popitem()[1].close()


def _stream(path, base, bs, size, extents):
    out = bytearray(size)
    for logical, length, phys in extents:
        n = min(length, size - logical)
        if n > 0 and (phys or bs == 1):         # (block 0: a hole, but not in a Kept's own file)
            out[logical:logical + n] = _raw(path, base + phys * bs, n)
    return bytes(out)


class Source:
    """Where a file's bytes are. read() needs nothing but the image."""
    __slots__ = ('image', 'base', 'bs', 'size', 'extents', 'kind', 'attr', 'fork')

    def __init__(self, image, base, bs, size, extents=(), kind=0, attr=b'', fork=0):
        self.image, self.base, self.bs, self.size, self.extents = image, base, bs, size, extents
        self.kind, self.attr, self.fork = kind, attr, fork      # decmpfs type, its bytes in the attribute, the fork's size

    def __reduce__(self):
        return Source, (self.image, self.base, self.bs, self.size, self.extents, self.kind, self.attr, self.fork)

    def read(self):
        if not self.kind:
            return _stream(self.image, self.base, self.bs, self.size, self.extents)
        if self.kind in (3, 9, 11, 13):
            return apfs.decmpfs_attr(self.kind, self.attr, self.size)
        return apfs.decmpfs_rsrc(self.kind, _stream(self.image, self.base, self.bs, self.fork, self.extents), self.size)


class Volume:
    ROOT = 2

    def __init__(self, image):
        self.image = image
        c = apfs.Container(image)
        v = apfs.pick_volume(c, None)
        if not isinstance(c.image, apfs.RawImage):
            raise ValueError(f'{image}: a packed disk image')
        self.name, self.bs, self.base = v.volname, c.block_size, 0
        self.inodes, self.children, self.attrs, self.ext = {}, {}, {}, {}
        for k, x in v.tree.iter_all():
            head = struct.unpack_from('<Q', k)[0]
            oid, kind = head & apfs.OBJ_ID_MASK, head >> 60
            if kind == apfs.TYPE_INODE:
                self.inodes[oid] = x
            elif kind == apfs.TYPE_DIR_REC:
                n = struct.unpack_from('<I', k, 8)[0] & apfs.J_DREC_LEN_MASK
                self.children.setdefault(oid, []).append((k[12:12 + n].split(b'\0', 1)[0].decode('utf-8', 'surrogateescape'), struct.unpack_from('<Q', x)[0]))
            elif kind == apfs.TYPE_XATTR:
                n = struct.unpack_from('<H', k, 8)[0]
                name = k[10:10 + n].split(b'\0', 1)[0].decode('utf-8', 'replace')
                if name in (apfs.DECMPFS_XATTR_NAME, apfs.RSRC_FORK_XATTR_NAME, apfs.SYMLINK_EA_NAME):
                    flags, size = struct.unpack_from('<HH', x)
                    self.attrs.setdefault(oid, {})[name] = (flags, x[4:4 + size])
            elif kind == apfs.TYPE_FILE_EXTENT:
                size, phys = struct.unpack_from('<QQ', x)
                self.ext.setdefault(oid, []).append((struct.unpack_from('<Q', k, 8)[0], size & apfs.J_FILE_EXTENT_LEN_MASK, phys))
        if v.fext_tree_oid:
            for k, x in apfs.Btree(c.blocks, v.fext_tree_oid, name='fext').iter_all():
                sid, logical = struct.unpack_from('<QQ', k)
                size, phys = struct.unpack_from('<QQ', x)
                self.ext.setdefault(sid, []).append((logical, size & apfs.J_FILE_EXTENT_LEN_MASK, phys))
        c.close()

    def _attr(self, oid, name):
        """(value or None, its stream: (extents, size) or None)"""
        a = self.attrs.get(oid, {}).get(name)
        if a is None:
            return None, None
        flags, data = a
        if flags & apfs.XATTR_DATA_STREAM:
            sid, size = struct.unpack_from('<QQ', data)
            return None, (tuple(self.ext.get(sid, ())), size)
        return data, None

    def mode(self, oid):
        return struct.unpack_from('<H', self.inodes[oid], 80)[0]

    def link(self, oid):
        data, stream = self._attr(oid, apfs.SYMLINK_EA_NAME)
        if stream:
            data = _stream(self.image, self.base, self.bs, stream[1], stream[0])
        return data.split(b'\0', 1)[0].decode('utf-8', 'surrogateescape')

    def source(self, oid):
        head, stream = self._attr(oid, apfs.DECMPFS_XATTR_NAME)
        if stream:
            head = _stream(self.image, self.base, self.bs, stream[1], stream[0])
        if head and len(head) >= 16 and struct.unpack_from('<I', head)[0] == apfs.DECMPFS_MAGIC:
            _, kind, size = struct.unpack_from('<IIQ', head)
            if kind in (3, 9, 11, 13):
                return Source(self.image, self.base, self.bs, size, (), kind, head[16:])
            data, fork = self._attr(oid, apfs.RSRC_FORK_XATTR_NAME)
            if fork is None:
                raise ValueError(f'file {oid}: compressed ({kind}), and its data is not there')
            return Source(self.image, self.base, self.bs, size, fork[0], kind, b'', fork[1])
        i = apfs.Inode(None, oid, self.inodes[oid])
        if i._dstream is None:
            return Source(self.image, self.base, self.bs, 0)
        return Source(self.image, self.base, self.bs, i._dstream[0], tuple(self.ext.get(i.private_id, ())))

    def walk(self, oid=ROOT, path=''):
        """(path, id, mode), directories before what is in them"""
        for name, child in sorted(self.children.get(oid, ())):
            mode, p = self.mode(child), path + name
            yield p, child, mode
            if stat.S_ISDIR(mode):
                yield from self.walk(child, p + '/')


class Kept:
    """Some files of a Volume in one file of their own, for the rest to be deleted; asked as a Volume is."""
    ROOT = Volume.ROOT

    def __init__(self, volume, path, leave_out):
        self.children, self.modes, self.links, self.sources = {}, {}, {}, {}
        ids = {'': self.ROOT}
        with open(path, 'wb') as f:
            for p, oid, mode in volume.walk():
                ids[p] = oid
                if p.startswith(leave_out):
                    continue
                above, _, name = p.rpartition('/')
                self.children.setdefault(ids[above], []).append((name, oid))
                self.modes[oid] = mode
                if stat.S_ISLNK(mode):
                    self.links[oid] = volume.link(oid)
                elif stat.S_ISREG(mode):
                    data, at = volume.source(oid).read(), f.tell()
                    f.write(data)
                    self.sources[oid] = Source(path, at, 1, len(data), ((0, len(data), 0),))

    walk = Volume.walk

    def mode(self, oid):
        return self.modes[oid]

    def link(self, oid):
        return self.links[oid]

    def source(self, oid):
        return self.sources[oid]
