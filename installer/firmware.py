"""The Pixel 8's own firmware out of Google's factory image, for this phone's use alone (tools/firmware.sh, without its Linux tools).

phone(source, kit, work) fills work/firmware/fw (what goes into the small image) and work/firmware/gnss. source: the factory .zip
as Google has it, by path or by its https address: only the vendor partition is then fetched, some 450 MB of the 4 GB."""
import hashlib, io, os, shutil, struct, urllib.request, zipfile, zlib
import camtables, ext4
from small import script
from texts import Said
BUILD = 'cp3a.261005.005'
URL = 'https://dl.google.com/dl/android/aosp/shiba-cp3a.261005.005-factory-4657297d.zip'
VENDOR = ('mali_csffw-r54p3.bin', 'mfc_fw.bin', 'cs40l26.wmfw', 'cs40l26.bin', 'cs40l26-svc.bin', 'cs40l26-dvl.bin', 'brcm/BCM.hcd',
          'fw_bcmdhd.bin_4398_d0', 'bcmdhd.cal_ROW', 'bcmdhd_clm.blob_4398_d0', 'bcmdhd_txcap.blob_4398_d0', 'aoc.bin', 'cs35l41-dsp1-spk-prot.wmfw',
          'cs35l41-dsp1-spk-prot.bin', 'R-cs35l41-dsp1-spk-prot.bin')
NAMES = {'mali_csffw-r54p3.bin': 'mali_csffw.bin', 'bcmdhd.cal_ROW': 'bcmdhd.cal_4398'}


class Part(io.RawIOBase):
    """a stretch of a file, or of an https address, as a file"""
    def __init__(self, source, base=0, size=None):
        self.source, self.base, self.pos = source, base, 0
        self.web = isinstance(source, str) and source.startswith('https://')
        self.file = None if self.web else open(source, 'rb') if isinstance(source, str) else source
        if size is None:
            if self.web:
                with urllib.request.urlopen(urllib.request.Request(source, method='HEAD')) as r:
                    size = int(r.headers['Content-Length'])
            else:
                size = self.file.seek(0, 2)
        self.size = size

    def readable(self): return True
    def seekable(self): return True
    def tell(self): return self.pos

    def seek(self, off, whence=0):
        self.pos = off + (0, self.pos, self.size)[whence]
        return self.pos

    def readinto(self, b):
        n = min(len(b), self.size - self.pos)
        if n <= 0:
            return 0
        at = self.base + self.pos
        if self.web:
            with urllib.request.urlopen(urllib.request.Request(self.source, headers={'Range': f'bytes={at}-{at + n - 1}'})) as r:
                if r.status != 206:
                    raise OSError('this server gives no parts of a file')
                d = r.read()
        else:
            self.file.seek(at)
            d = self.file.read(n)
        b[:len(d)] = d
        self.pos += len(d)
        return len(d)

    def stream(self, at, n):
        """the bytes from at on, a piece at a time, over one connection"""
        if not self.web:
            self.file.seek(self.base + at)
            while n > 0 and (d := self.file.read(min(n, 1 << 20))):
                n -= len(d)
                yield d
            return
        with urllib.request.urlopen(urllib.request.Request(self.source, headers={'Range': f'bytes={self.base + at}-{self.base + at + n - 1}'})) as r:
            while d := r.read(1 << 20):
                yield d


def data_at(part, info):
    part.seek(info.header_offset)
    h = b''
    while len(h) < 30:
        h += part.read(30 - len(h))
    return info.header_offset + 30 + sum(struct.unpack_from('<HH', h, 26))


def partition(source, name, out, progress=None):
    """a partition's image out of the factory .zip (the .zip in it is stored, not compressed) or out of that inner .zip"""
    top = Part(source)
    z = zipfile.ZipFile(io.BufferedReader(top, 1 << 20))
    names = z.namelist()
    if name not in names:
        inner = [i for i in z.infolist() if i.filename.rpartition('/')[2].startswith('image-') and i.filename.endswith('.zip')]
        if not inner:
            raise Said('e_not_factory')
        if not inner[0].filename.lower().endswith(f'image-shiba-{BUILD}.zip'):
            raise Said('e_factory', need=BUILD, have=inner[0].filename.rpartition('/')[2])
        if inner[0].compress_type:
            raise ValueError('the inner .zip is compressed')
        top = Part(source, data_at(top, inner[0]), inner[0].file_size)
        z = zipfile.ZipFile(io.BufferedReader(top, 1 << 20))
    i = z.getinfo(name)
    if i.compress_type not in (0, 8):
        raise ValueError(f'{name}: packed in an unknown way')
    unpack = zlib.decompressobj(-15) if i.compress_type else None
    crc = done = 0
    with open(out, 'wb') as f:
        for piece in top.stream(data_at(top, i), i.compress_size):
            done += len(piece)
            d = unpack.decompress(piece) if unpack else piece
            crc = zlib.crc32(d, crc)
            f.write(d)
            if progress:
                progress(done, i.compress_size)
        if unpack:
            d = unpack.flush()
            crc = zlib.crc32(d, crc)
            f.write(d)
    if crc != i.CRC:
        raise ValueError(f'{name} did not arrive whole')


def phone(vendor, kit, work):
    """vendor: the vendor partition's image. Gives the directory of the firmware for the small image."""
    F = os.path.join(work, 'firmware')
    shutil.rmtree(F, ignore_errors=True)
    V, C, G, T = (os.path.join(F, d) for d in ('vendor', 'camera', 'gnss', 'fw'))
    for d in (V, C, G, T):
        os.makedirs(d)
    def save(folder, name, data):
        with open(os.path.join(folder, name), 'wb') as f:
            f.write(data)
    with open(vendor, 'rb') as f:
        return _phone(ext4.Ext4(f), save, kit, work, V, C, G, T)


def _phone(v, save, kit, work, V, C, G, T):
    for path in VENDOR:
        name, data = path.rpartition('/')[2], v.read('/firmware/' + path)
        save(V, name, data)
        if name == 'aoc.bin':
            save(T, 'aoc.bin.z', zlib.compress(data, 9))
        elif 'cs35l41' not in name:
            save(T, NAMES.get(name, name), data)
    # the scripts find their sources beside themselves
    shutil.copytree(os.path.join(kit, 'scripts', 'cam'), os.path.join(work, 'tools', 'cam'), dirs_exist_ok=True)
    shutil.copy(os.path.join(kit, 'scripts', 'ampfw.py'), os.path.join(work, 'tools'))
    script(os.path.join(work, 'tools', 'ampfw.py'), [os.path.join(T, 'ampfw.bin')], {})
    # the sensor hub's registry; the phone's own calibration of its sensors is read by the driver, on the phone
    R = os.path.join(V, 'registry')
    os.makedirs(os.path.join(R, 'append'))
    for f in ('shiba_common', 'shiba_proto_1_1', 'shiba_proto_1_0', 'shiba_evt', 'shiba_evt_win', 'shiba_dvt', 'append/motion_state', 'append/power'):
        save(R, f + '.reg', v.read(f'/etc/sensors/registry/{f}.reg'))
    script(os.path.join(kit, 'scripts', 'usfgen.py'), [R, os.path.join(T, 'usf.bin')], {})
    apex = zipfile.ZipFile(io.BytesIO(v.read('/apex/com.google.pixel.camera.hal.apex')))
    cam = ext4.Ext4(io.BytesIO(apex.read('apex_payload.img')))
    library = cam.read('/lib64/liblyric_hwl.so')
    if hashlib.sha256(library).hexdigest() != camtables.SHA256:
        raise ValueError('another build of the camera library: ' + BUILD + "'s is needed")
    save(C, 'liblyric_hwl.so', library)
    save(C, 'libg3a.so', cam.read('/lib64/libg3a.so'))
    for f in ('rear', 'front_normal', 'rear_wide'):
        save(C, f'ghawb_para_lut_{f}.binarypb', cam.read(f'/etc/camera/ghawb_para_lut_{f}.binarypb'))
    img, slots = camtables.lay_out(library)
    for function, name, revision in camtables.TABLES:
        save(C, name + '.bin', camtables.run(img, slots, function, revision))
    script(os.path.join(work, 'tools', 'cam', 'mkcam.py'), [os.path.join(T, 'cam.bin')], {})
    script(os.path.join(work, 'tools', 'cam', 'mktune.py'), [T], {})
    for path in ('/bin/hw/lhd', '/bin/hw/gpsd', '/lib64/hw/gps.default.so', '/etc/gnss/lhd.conf', '/firmware/SensorHub.patch'):
        save(G, path.rpartition('/')[2], v.read(path))
    save(G, 'libc++.so', cam.read('/lib64/libc++.so'))          # (the system partition's own, byte for byte)
    xml = v.read('/etc/gnss/gps.xml')
    for a, b in ((b'SuplSslMethod="TLSv1_2"', b'SuplSslMethod="SSLv23"'), (b'IgnoreInjectedSystemTime="true"', b'IgnoreInjectedSystemTime="false"'),
                 (b'SensorsMask="0x244"', b'SensorsMask="0x0"')):
        xml = xml.replace(a, b)
    save(G, 'gps.xml', xml)
    return T
