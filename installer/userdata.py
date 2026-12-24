"""The userdata image for fastboot (Android's sparse format): a partition table and our partitions, as tools/mkdarwin.py makes it.
The system volume is written straight into its place, so the disk never holds a second copy of it."""
import os, struct, uuid, zlib
BS = 4096
ENTRY_BLOCKS = 4
PIECE = 64 << 20                    # one sparse chunk
APFS = uuid.UUID('7c3457ef-0000-11aa-aa11-00306543ecac')


def partitions(blocks, specs):
    """[(name, first, last)] of [(name, MiB or 'rest')]"""
    out, first, usable = [], 256, blocks - 2 - ENTRY_BLOCKS
    for name, size in specs:
        n = usable - first + 1 if size == 'rest' else (size * 256 + 16383) // 16384 * 16384
        out.append((name, first, first + n - 1))
        first += n
    if out[-1][2] > usable or out[-1][2] < out[-1][1]:
        raise ValueError('the partitions do not fit: userdata is too small')
    return out


def tables(blocks, parts):
    """(what goes before the first partition, what goes at the very end)"""
    ident = lambda name: uuid.uuid5(uuid.NAMESPACE_URL, 'hakios-shiba-' + name).bytes_le
    entries = b''.join(struct.pack('<16s16sQQQ72s', APFS.bytes_le, ident(name), f, l, 0, name.encode('utf-16-le')) for name, f, l in parts)
    entries += b'\0' * (128 * 128 - len(entries))
    def header(mine, other, at):
        h = struct.pack('<8sIIIIQQQQ16sQIII', b'EFI PART', 0x10000, 92, 0, 0, mine, other, 2 + ENTRY_BLOCKS, blocks - 2 - ENTRY_BLOCKS,
                        ident('userdata'), at, 128, 128, zlib.crc32(entries))
        return (h[:16] + struct.pack('<I', zlib.crc32(h)) + h[20:]).ljust(BS, b'\0')
    mbr = bytearray(BS)
    mbr[446:462] = struct.pack('<BBBBBBBBII', 0, 0, 2, 0, 0xee, 0xff, 0xff, 0xff, 1, min(blocks - 1, 0xffffffff))
    mbr[510:512] = b'\x55\xaa'
    head = (bytes(mbr) + header(1, blocks - 1, 2) + entries).ljust(parts[0][1] * BS, b'\0')
    return head, entries + header(blocks - 1, 1, blocks - 1 - ENTRY_BLOCKS)


class Sparse:
    def __init__(self, path, blocks):
        self.f, self.blocks, self.at, self.chunks = open(path, 'w+b'), blocks, 0, 0
        self.f.write(b'\0' * 28)

    def raw(self, data):
        self.f.write(struct.pack('<HHII', 0xcac1, 0, len(data) // BS, 12 + len(data)) + data)
        self.at += len(data) // BS
        self.chunks += 1

    def upto(self, block):
        if block > self.at:
            self.f.write(struct.pack('<HHII', 0xcac3, 0, block - self.at, 12))
            self.at = block
            self.chunks += 1

    def close(self):
        if self.at != self.blocks:
            raise ValueError('the image is not whole')
        self.f.seek(0)
        self.f.write(struct.pack('<IHHHHIIII', 0xed26ff3a, 1, 0, 28, 12, BS, self.blocks, self.chunks, 0))
        self.f.close()


class Region:
    """A file inside the sparse image, of a size known only at the end: what mkapfs.py writes the volume to. Its chunk headers come
    every PIECE bytes, and are written by end()."""
    def __init__(self, sparse):
        self.s, self.f = sparse, sparse.f
        self.base, self.pos, self.size = self.f.tell(), 0, 0

    def seek(self, pos):
        self.pos = pos

    def truncate(self, size):
        self.size = size

    def write(self, data):
        data = memoryview(data)
        while len(data):
            n = min(len(data), PIECE - self.pos % PIECE)
            self.f.seek(self.base + self.pos + 12 * (self.pos // PIECE + 1))
            self.f.write(data[:n])
            self.pos += n
            data = data[n:]

    def end(self):
        assert self.size and self.size % BS == 0
        for at in range(0, self.size, PIECE):
            n = min(PIECE, self.size - at)
            self.f.seek(self.base + at // PIECE * (PIECE + 12))
            self.f.write(struct.pack('<HHII', 0xcac1, 0, n // BS, 12 + n))
            self.s.chunks += 1
        end = self.base + self.size + 12 * ((self.size + PIECE - 1) // PIECE)
        self.f.truncate(end)
        self.f.seek(end)
        self.s.at += self.size // BS


def build(out, blocks, flashboot, system, keep_var=False):
    """flashboot: the first partition's image, bytes; system(region): writes the system volume; keep_var: the phone's /private/var stays"""
    parts = partitions(blocks, [('darwin', 64), ('darwinfull', 11264), ('darwinvar', 'rest')])
    head, tail = tables(blocks, parts)
    s = Sparse(out, blocks)
    try:
        s.raw(head)
        s.raw(flashboot.ljust(-(-len(flashboot) // BS) * BS, b'\0'))
        s.upto(parts[1][1])
        r = Region(s)
        system(r)
        r.end()
        if s.at > parts[1][2] + 1:
            raise ValueError('the system volume is bigger than its partition')
        s.upto(parts[2][1])
        if not keep_var:
            s.raw(b'\0' * (256 * BS))
        s.upto(blocks - 1 - ENTRY_BLOCKS)
        s.raw(tail)
        s.close()
    except BaseException:
        s.f.close()
        os.unlink(out)
        raise


def empty_var(archive, room):
    """The biggest empty data volume of the kit that fits ROOM blocks (mkkit.py makes them with apfsprogs)."""
    import zipfile
    with zipfile.ZipFile(archive) as z:
        sizes = [int(n) for n in z.namelist() if int(n) <= room]
        if not sizes:
            raise ValueError('userdata is too small')
        return z.read(str(max(sizes)))
