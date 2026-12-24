#!/usr/bin/env python3
"""build.py LZFSE_SOURCE OUT: the installer's two native pieces for Linux, Windows and macOS, all from one computer (pip install ziglang):
  pacstrip              rewrites iOS' programs for a processor without pointer authentication
  imgcodec.{so,dll,dylib}  Apple's LZFSE (github.com/lzfse/lzfse, BSD) and Corellium's libzbitmap (MIT): how IPSWs are compressed
OUT/linux-x86_64, OUT/windows-x86_64, OUT/macos-arm64, OUT/macos-x86_64"""
import os, subprocess, sys
from concurrent.futures import ThreadPoolExecutor
HERE = os.path.dirname(os.path.abspath(__file__))
ZBM = os.path.dirname(HERE) + '/hakios'
TARGETS = {'linux-x86_64': ('x86_64-linux-gnu.2.28', '', '.so'), 'windows-x86_64': ('x86_64-windows-gnu', '.exe', '.dll'),
           'macos-arm64': ('aarch64-macos.11.0', '', '.dylib'), 'macos-x86_64': ('x86_64-macos.11.0', '', '.dylib')}


def main():
    lzfse, out = os.path.abspath(sys.argv[1]) + '/src/', os.path.abspath(sys.argv[2])
    cc = [sys.executable, '-m', 'ziglang', 'cc', '-O2', '-w', '-s']
    jobs = []
    for name, (target, exe, lib) in TARGETS.items():
        d = f'{out}/{name}'
        os.makedirs(d, exist_ok=True)
        jobs.append(cc + ['-target', target, '-DHAKIOS_PORTABLE', '-I' + HERE, '-o', f'{d}/pacstrip{exe}', ZBM + '/pacstrip.c'])
        jobs.append(cc + ['-target', target, '-shared', '-fPIC', '-I' + lzfse, '-I' + ZBM, '-o', f'{d}/imgcodec{lib}', HERE + '/imgcodec.c'] +
                    [lzfse + f for f in ('lzfse_decode.c', 'lzfse_decode_base.c', 'lzfse_fse.c', 'lzvn_decode_base.c')] + [ZBM + '/libzbitmap.c'])
    with ThreadPoolExecutor(4) as pool:
        for job, r in zip(jobs, pool.map(lambda j: subprocess.run(j, capture_output=True, text=True), jobs)):
            if r.returncode:
                sys.exit(f'{job[job.index("-o") + 1]}:\n{r.stderr[:3000]}')
    for base, _, files in sorted(os.walk(out)):
        for f in sorted(files):
            if f.endswith(('.lib', '.pdb')):
                os.unlink(f'{base}/{f}')
            else:
                print(f'{os.path.relpath(base, out)}/{f}: {os.path.getsize(f"{base}/{f}")} bytes')


main()
