"""Files out of an ext4 image (Google's vendor and system partitions), read only."""
import io, stat, struct


class Ext4:
    def __init__(self, f):
        self.f = open(f, 'rb') if isinstance(f, str) else f
        sb = self._at(1024, 1024)
        if sb[0x38:0x3a] != b'\x53\xef':
            raise ValueError('not an ext4 image')
        self.bs = 1024 << struct.unpack_from('<I', sb, 0x18)[0]
        self.per_group, = struct.unpack_from('<I', sb, 0x28)
        self.isize, = struct.unpack_from('<H', sb, 0x58)
        incompat, = struct.unpack_from('<I', sb, 0x60)
        self.dsize = struct.unpack_from('<H', sb, 0xfe)[0] if incompat & 0x80 else 32
        self.gdt = (struct.unpack_from('<I', sb, 0x14)[0] + 1) * self.bs

    def _at(self, off, n):
        self.f.seek(off)
        d = self.f.read(n)
        if len(d) != n:
            raise EOFError('the ext4 image is cut short')
        return d

    def inode(self, n):
        g, i = divmod(n - 1, self.per_group)
        d = self._at(self.gdt + g * self.dsize, self.dsize)
        table = struct.unpack_from('<I', d, 8)[0] | (struct.unpack_from('<I', d, 0x28)[0] << 32 if self.dsize >= 64 else 0)
        return self._at(table * self.bs + i * self.isize, self.isize)

    def data(self, ino):
        size = struct.unpack_from('<I', ino, 4)[0] | struct.unpack_from('<I', ino, 0x6c)[0] << 32
        mode, flags = struct.unpack_from('<H', ino)[0], struct.unpack_from('<I', ino, 0x20)[0]
        if stat.S_ISLNK(mode) and size < 60 and not flags & 0x80000:
            return ino[40:40 + size]
        if flags & 0x10000000:                      # inline data: only what fits the inode is met here
            if size > 60:
                raise ValueError('ext4: inline data beyond the inode')
            return ino[40:40 + size]
        if not flags & 0x80000:
            raise ValueError('ext4: a file without extents')
        out = bytearray(size)
        def walk(node):
            magic, count, _, depth = struct.unpack_from('<HHHH', node)
            if magic != 0xf30a:
                raise ValueError('ext4: a bad extent tree')
            for k in range(count):
                e = node[12 + 12 * k:24 + 12 * k]
                if depth:
                    _, lo, hi = struct.unpack_from('<IIH', e)
                    walk(self._at((lo | hi << 32) * self.bs, self.bs))
                    continue
                first, n, hi, lo = struct.unpack('<IHHI', e)
                if n > 32768:                       # allocated and never written: zeros
                    continue
                at, want = first * self.bs, min(n * self.bs, size - first * self.bs)
                if want > 0:
                    out[at:at + want] = self._at((lo | hi << 32) * self.bs, want)
        walk(ino[40:100])
        return bytes(out)

    def list(self, ino):
        d, out = self.data(ino), {}
        for b in range(0, len(d), self.bs):
            p, end = b, min(b + self.bs, len(d))
            while p + 8 <= end:
                n, length, nl = struct.unpack_from('<IHB', d, p)
                if length < 8:
                    break
                if n and nl:
                    out[d[p + 8:p + 8 + nl].decode('utf-8', 'surrogateescape')] = n
                p += length
        return out

    def read(self, path, links=8):
        ino, here = self.inode(2), []
        parts = [p for p in path.split('/') if p]
        while parts:
            p = parts.pop(0)
            n = self.list(ino).get(p)
            if n is None:
                raise FileNotFoundError(path)
            ino = self.inode(n)
            here.append(p)
            if stat.S_ISLNK(struct.unpack_from('<H', ino)[0]):
                if not links:
                    raise OSError(f'{path}: too many links')
                t = self.data(ino).decode('utf-8', 'surrogateescape')
                return self.read('/'.join(([] if t.startswith('/') else here[:-1]) + [t] + parts), links - 1)
        return self.data(ino)
