"""The template of /private/var with its owners and modes, from the system volume itself (the kit's mkvarskel.py)."""
import re, stat, struct
import apfs


def skeleton(root, source):
    """root: the system Volume; source: mkvarskel.py's text, for the directories it adds"""
    extra = eval('[' + re.search(r'^EXTRA = \[(.*?)^\]', source, re.S | re.M).group(1) + ']', {})
    dirs, links = {}, []
    for path, oid, mode in root.walk():
        if not path.startswith('private/var') or path.startswith(('private/var/staged_system_apps', 'private/var/MobileAsset/')):
            continue
        if stat.S_ISDIR(mode):
            uid, gid = struct.unpack_from('<II', root.inodes[oid], 72)
            dirs['/' + path] = (mode & 0o7777, uid, gid)
        elif stat.S_ISLNK(mode):
            links.append((root.link(oid), '/' + path))
    for path, mode, uid, gid in extra:
        dirs.setdefault(path, (mode, uid, gid))
    dirs.pop('/private/var', None)
    return ''.join([f'd\t{dirs[p][0]:o}\t{dirs[p][1]}\t{dirs[p][2]}\t{p}\n' for p in sorted(dirs)] + [f'l\t{t}\t{p}\n' for t, p in links] +
                   ['l\t/usr/share/zoneinfo\t/private/var/db/timezone/zoneinfo\n'])
