"""boot.img in plain Python: HakiOS' payload, the boot shim and UEFI before it, Android's header (version 4), and the
verified-boot footer as `avbtool add_hash_footer --salt 00` leaves it."""
import hashlib, struct
SIZE = 64 << 20                 # boot_a


def payload(items, cmdline, rdpart):
    """items: [(name, bytes)], as mkpayload.py; rdpart: the size of the first root in the partition darwin"""
    body = b''
    for name, data in items + [('cmdline', cmdline.encode() + b'\0'), ('rdpart', b'%x\0' % rdpart)]:
        body += struct.pack('<16sII', name.encode(), len(data), 0) + data + b'\0' * (-len(data) % 16)
    body += b'\0' * 24
    return struct.pack('<II', 0x50554E58, len(body)) + body


def boot_image(shim, uefi, pay):
    if len(shim) != 4096 or len(uefi) != 0x700000:
        raise ValueError('not our shim and UEFI')
    image = bytearray(shim + uefi + b'P8FW' + struct.pack('<III', 8, len(pay), 0) + pay)
    image += b'\0' * (-len(image) % 4096)
    struct.pack_into('<Q', image, 16, (len(image) + 0x1FFFFF) & ~0x1FFFFF)      # image_size: ABL puts nothing over it
    version = 17 << 25 | (2026 - 2000) << 4 | 5
    head = struct.pack('<8s9I1536sI', b'ANDROID!', len(image), 0, version, 1584, 0, 0, 0, 0, 4, b'', 0)
    return footer(head + b'\0' * (4096 - len(head)) + bytes(image))


def footer(image, name=b'boot', salt=b'\0', size=SIZE):
    digest = hashlib.sha256(salt + image).digest()
    names = name + salt + digest
    fixed = struct.pack('>Q32sIIII60s', len(image), b'sha256', len(name), len(salt), len(digest), 0, b'')
    body = fixed + names + b'\0' * (-(len(fixed) + len(names)) % 8)
    descriptor = struct.pack('>QQ', 2, len(body)) + body
    aux = descriptor + b'\0' * (-len(descriptor) % 64)
    head = struct.pack('>4sIIQQI', b'AVB0', 1, 0, 0, len(aux), 0)
    # hash, signature, public key, its metadata: (offset, size) each, none; then the descriptors, rollback index, flags, its location
    head += struct.pack('>QQQQQQQQ', 0, 0, 0, 0, len(descriptor), 0, len(descriptor), 0) + struct.pack('>QQQII', 0, len(descriptor), 0, 0, 0)
    head += struct.pack('>48s80s', b'avbtool 1.3.0', b'')
    vbmeta = head + aux
    at = len(image) + -len(image) % 4096
    out = image + b'\0' * (at - len(image)) + vbmeta
    if len(out) > size - 4096:
        raise ValueError(f'boot.img is {len(out)} bytes, too long')
    foot = struct.pack('>4sIIQQQ28s', b'AVBf', 1, 0, len(image), at, len(vbmeta), b'')
    return out + b'\0' * (size - len(out) - len(foot)) + foot
