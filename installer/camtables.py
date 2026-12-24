"""The camera sensors' start-up registers and modes: Google's liblyric_hwl.so builds them in memory, so its own table builders are run
here, in an emulated arm64 processor (Unicorn). What tools/cam/prep.py and h.c do with qemu-user, on any computer."""
import re, struct
B, SZ, AR, STUBS, STACK = 0x4000000000, 0x17a8000, 0x5000000000, 0x6000000000, 0x7000000000
SHA256 = 'bd3722fe21c9d021faf2fff99a40f17c9999978b48a41867e417a9d55af5da81'      # the one build whose addresses these are (CP3A.261005.005)
TABLES = ((0xd0ffa0, 'sand4', 4), (0xd0e9a0, 'd0e9a0', 0), (0xd15480, 'd15480', 0), (0xd09810, 'd09810', 0))


def lay_out(d):
    """the library relocated for base B, and [(slot, name)] of what it takes from other libraries"""
    img = bytearray(SZ)
    for off, va, size in ((0, 0, 0x3f08f4), (0x3f4000, 0x3f4000, 0x1115090), (0x150c000, 0x150c000, 0x22e710), (0x173c000, 0x173c000, 0x5b044)):
        img[va:va + size] = d[off:off + size]
    def add(a):
        struct.pack_into('<Q', img, a, struct.unpack_from('<Q', img, a)[0] + B)
    where = 0
    for i in range(0x25bc0, 0x25bc0 + 0xa088, 8):               # RELR
        e, = struct.unpack_from('<Q', d, i)
        if not e & 1:
            add(e)
            where = e + 8
        else:
            for j in range(63):
                if e >> (j + 1) & 1:
                    add(where + 8 * j)
            where += 63 * 8
    # the dynamic symbols, from the section headers
    shoff, = struct.unpack_from('<Q', d, 0x28)
    size, count = struct.unpack_from('<HH', d, 0x3a)
    heads = [struct.unpack_from('<IIQQQQIIQQ', d, shoff + i * size) for i in range(count)]
    dyn = next(h for h in heads if h[1] == 11)
    strings = heads[dyn[6]][4]
    def symbol(n):
        name, _, _, ndx, value, _ = struct.unpack_from('<IBBHQQ', d, dyn[4] + 24 * n)
        return ndx, value, d[strings + name:d.index(b'\0', strings + name)].decode()
    slots = []
    def bind(off, n, addend):
        ndx, value, name = symbol(n)
        if ndx:
            struct.pack_into('<Q', img, off, B + value + addend)
        else:
            slots.append((off, name))
    pos = 0x1f828                                               # APS2
    if d[pos:pos + 4] != b'APS2':
        raise ValueError('not the camera library these addresses are for')
    pos += 4
    def number():
        nonlocal pos
        r = s = 0
        while True:
            b = d[pos]
            pos += 1
            r |= (b & 0x7f) << s
            s += 7
            if not b & 0x80:
                return r - (1 << s) if b & 0x40 else r
    count, off, addend, k = number(), number(), 0, 0
    while k < count:
        n, flags = number(), number()
        delta = number() if flags & 2 else None
        info = number() if flags & 1 else None
        if flags & 12 == 12:
            addend += number()
        if not flags & 8:
            addend = 0
        for _ in range(n):
            off += number() if delta is None else delta
            i = number() if info is None else info
            if flags & 12 == 8:
                addend += number()
            if i & 0xffffffff == 1027:
                struct.pack_into('<Q', img, off, B + addend)
            else:
                bind(off, i >> 32, addend)
            k += 1
    for i in range(0x2fc48, 0x2fc48 + 0x7aa0, 24):              # PLT
        o, inf, a = struct.unpack_from('<QQq', d, i)
        bind(o, inf >> 32, a)
    return img, slots


def run(img, slots, function, revision):
    """h.c's output: header, allocations, the memory they are in, the library's own writable data"""
    from unicorn import Uc, UcError, UC_ARCH_ARM64, UC_MODE_ARM, UC_HOOK_CODE
    from unicorn import arm64_const as A
    uc = Uc(UC_ARCH_ARM64, UC_MODE_ARM)
    uc.ctl_set_cpu_model(A.UC_CPU_ARM64_MAX)
    uc.mem_map(B, SZ)
    uc.mem_write(B, bytes(img))
    room = 16 << 20
    uc.mem_map(AR, room)
    uc.mem_map(STACK, 8 << 20)
    uc.mem_map(STUBS, 1 << 20)
    uc.mem_write(STUBS, struct.pack('<I', 0xd65f03c0) * (1 << 18))      # every stub is a RET; the hook does its work
    allocated, top = [], AR
    def new(n):
        nonlocal top
        a = top
        top += (n + 31) & ~15
        if top > AR + room:
            raise MemoryError
        allocated.append((a, n))
        return a
    names = []
    for off, name in slots:
        if name == '_ZN5lyric13kChipRevisionE':
            at = STUBS + 0xff000                                # a pointer to a pointer to the number
            uc.mem_write(at, struct.pack('<QI', at + 8, revision))
            uc.mem_write(B + off, struct.pack('<Q', at))
        else:
            uc.mem_write(B + off, struct.pack('<Q', STUBS + 16 * len(names)))
        names.append(name)
    stop = STUBS + 0xfe000
    missing = []
    def called(uc, address, size, _):
        if address >= stop or address & 15:
            return
        name = names[(address - STUBS) >> 4]
        x0, x1, x2 = (uc.reg_read(r) for r in (A.UC_ARM64_REG_X0, A.UC_ARM64_REG_X1, A.UC_ARM64_REG_X2))
        r = x0
        if name in ('_Znwm', '_Znam', 'malloc'):
            r = new(x0)
        elif name.startswith(('_ZdlPv', '_ZdaPv')) or name == 'free':
            pass
        elif name == '__cxa_guard_acquire':
            r = int(uc.mem_read(x0, 1)[0] == 0)
        elif name == '__cxa_guard_release':
            uc.mem_write(x0, b'\1')
        elif name in ('memcpy', 'memmove'):
            if x2:
                uc.mem_write(x0, bytes(uc.mem_read(x1, x2)))
        elif name == 'memset':
            if x2:
                uc.mem_write(x0, bytes([x1 & 0xff]) * x2)
        elif name == 'strlen':
            r = 0
            while uc.mem_read(x0 + r, 1)[0]:
                r += 1
        elif name == 'memcmp':
            a, b = (bytes(uc.mem_read(p, x2)) if x2 else b'' for p in (x0, x1))
            r = 0 if a == b else 1 if a > b else 0xffffffff
        else:
            missing.append(name)
            uc.emu_stop()
            return
        uc.reg_write(A.UC_ARM64_REG_X0, r)
    uc.hook_add(UC_HOOK_CODE, called, begin=STUBS, end=STUBS + (1 << 20) - 1)
    # the scalable vectors on (CPACR_EL1, CPTR_EL3), 128 bits wide as the library was built for (ZCR_EL1, ZCR_EL3 = 0): wider ones
    # give wrong values and no error
    for register, value in (((1, 0, 3, 0, 2), 3 << 20 | 3 << 16), ((1, 1, 3, 6, 2), 1 << 8), ((1, 2, 3, 0, 0), 0), ((1, 2, 3, 6, 0), 0)):
        uc.reg_write(A.UC_ARM64_REG_CP_REG, (*register, value))
    uc.reg_write(A.UC_ARM64_REG_TPIDR_EL0, STACK)               # (the thread's own block: the stack protector's word is read there)
    this, sret = new(0x4000), new(0x4000)
    for r, v in ((A.UC_ARM64_REG_X0, this), (A.UC_ARM64_REG_X1, 0), (A.UC_ARM64_REG_X2, 0), (A.UC_ARM64_REG_X8, sret),
                 (A.UC_ARM64_REG_X30, stop), (A.UC_ARM64_REG_SP, STACK + (8 << 20) - 0x1000)):
        uc.reg_write(r, v)
    try:
        uc.emu_start(B + function, stop)
    except UcError as e:
        raise RuntimeError(f'the camera library stopped at {uc.reg_read(A.UC_ARM64_REG_PC) - B:#x}: {e}') from None
    if missing:
        raise RuntimeError(f'the camera library called {missing[0]}')
    used = top - AR
    return struct.pack('<4Q', uc.reg_read(A.UC_ARM64_REG_X0), uc.reg_read(A.UC_ARM64_REG_X1), used, len(allocated)) + \
        b''.join(struct.pack('<QQ', *a) for a in allocated) + bytes(uc.mem_read(AR, used)) + bytes(uc.mem_read(B + 0x1797000, 0x10800))
