"""What belongs to one phone: its SSH keys and the seed of its serial number and addresses. Made once, kept in the user's own folder."""
import base64, json, os, secrets, struct
NEW = os.O_WRONLY | os.O_CREAT | os.O_EXCL | getattr(os, 'O_BINARY', 0)


def of_phone(folder):
    from cryptography.hazmat.primitives import serialization
    from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey
    os.makedirs(folder, mode=0o700, exist_ok=True)
    raw = lambda k: k.public_key().public_bytes(serialization.Encoding.Raw, serialization.PublicFormat.Raw)
    def key(name):
        path = os.path.join(folder, name)
        if os.path.exists(path):
            with open(path, 'rb') as f:
                return serialization.load_ssh_private_key(f.read(), None)
        k = Ed25519PrivateKey.generate()
        with os.fdopen(os.open(path, NEW, 0o600), 'wb') as f:
            f.write(k.private_bytes(serialization.Encoding.PEM, serialization.PrivateFormat.OpenSSH, serialization.NoEncryption()))
        return k
    mine, host = key('id_phone'), key('ssh_host_ed25519_key')
    kind = b'ssh-ed25519'
    public = struct.pack('>I', len(kind)) + kind + struct.pack('>I', 32) + raw(mine)
    line = b'ssh-ed25519 ' + base64.b64encode(public) + b' phone\n'
    secret = host.private_bytes(serialization.Encoding.Raw, serialization.PrivateFormat.Raw, serialization.NoEncryption()) + raw(host)
    path = os.path.join(folder, 'phone.json')
    if os.path.exists(path):
        with open(path) as f:
            seed = int(json.load(f)['identity'], 16)
    else:
        seed = secrets.randbits(64)
        with os.fdopen(os.open(path, NEW, 0o600), 'w') as f:
            json.dump({'identity': f'{seed:016x}'}, f)
    return {'authorized_keys': line, 'dropbear_ed25519_host_key': struct.pack('>I', len(kind)) + kind + struct.pack('>I', 64) + secret}, seed
