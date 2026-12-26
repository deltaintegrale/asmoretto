# SPDX-License-Identifier: GPL-3.0-only
"""Writes installable, signed APK files (signature scheme v2) using only Python."""
import hashlib, json, os, secrets, struct, zlib

# --- RSA key and self-signed certificate, reused so that later builds can update the app -----------------
def _prime(bits):
    small = [p for p in range(3, 2000, 2) if all(p % q for q in range(3, int(p ** .5) + 1, 2))]
    while True:
        n = secrets.randbits(bits) | 3 << (bits - 2) | 1
        if any(n % p == 0 for p in small): continue
        d = n - 1; s = (d & -d).bit_length() - 1; d >>= s
        for _ in range(24):
            x = pow(secrets.randbelow(n - 3) + 2, d, n)
            if x in (1, n - 1): continue
            for _ in range(s - 1):
                x = x * x % n
                if x == n - 1: break
            else: break
        else: return n

def load_key(path):
    if not os.path.exists(path):
        while True:
            p, q = _prime(1024), _prime(1024); e = 65537; phi = (p - 1) * (q - 1)
            if p != q and phi % e: break
        os.makedirs(os.path.dirname(path) or ".", exist_ok=True)
        json.dump({"n": hex(p * q), "e": e, "d": hex(pow(e, -1, phi)), "serial": secrets.randbits(63)}, open(path, "w"))
    k = json.load(open(path)); k["n"] = int(k["n"], 16); k["d"] = int(k["d"], 16); return k

def _der(tag, *parts):
    b = b"".join(parts); n = len(b)
    return bytes([tag]) + (bytes([n]) if n < 128 else bytes([0x80 | (n.bit_length() + 7) // 8]) + n.to_bytes((n.bit_length() + 7) // 8, "big")) + b
def _int(v): return _der(2, v.to_bytes(v.bit_length() // 8 + 1, "big"))
_SHA = bytes.fromhex("300d06092a864886f70d01010b0500")  # sha256WithRSAEncryption
_RSA = bytes.fromhex("300d06092a864886f70d0101010500")
def _sign(k, data):
    t = bytes.fromhex("3031300d060960864801650304020105000420") + hashlib.sha256(data).digest(); n = (k["n"].bit_length() + 7) // 8
    return pow(int.from_bytes(b"\0\1" + b"\xff" * (n - 3 - len(t)) + b"\0" + t, "big"), k["d"], k["n"]).to_bytes(n, "big")
def _spki(k): return _der(0x30, _RSA, _der(3, b"\0", _der(0x30, _int(k["n"]), _int(k["e"]))))
def _cert(k):
    name = _der(0x30, _der(0x31, _der(0x30, bytes.fromhex("0603550403"), _der(12, b"Local game port"))))
    tbs = _der(0x30, _der(0xA0, _int(2)), _int(k["serial"]), _SHA, name, _der(0x30, _der(23, b"240101000000Z"), _der(23, b"490101000000Z")), name, _spki(k))
    return _der(0x30, tbs, _SHA, _der(3, b"\0", _sign(k, tbs)))

# --- zip -------------------------------------------------------------------------------------------------
class Apk:
    def __init__(self, path): self.f = open(path, "w+b"); self.cd = []

    def add(self, name, data, compress=False, align=4):
        """data: bytes, or the path of a file to store."""
        nm = name.encode(); f = self.f; off = f.tell()
        big = isinstance(data, str)
        if big:
            size = os.path.getsize(data); crc = 0
            with open(data, "rb") as s:
                while b := s.read(1 << 20): crc = zlib.crc32(b, crc)
            method, csize = 0, size
        else:
            size = len(data); crc = zlib.crc32(data); method = 0
            if compress:
                c = zlib.compressobj(9, zlib.DEFLATED, -15); z = c.compress(data) + c.flush()
                if len(z) < size: data, method = z, 8
            csize = len(data)
        pad = 0 if method else -(off + 30 + len(nm)) % align
        if 0 < pad < 4: pad += align if align >= 4 else 4
        extra = struct.pack("<HH", 0xD935, pad - 4) + bytes(pad - 4) if pad else b""
        h = struct.pack("<HHHHHIIIH", 20, 0x800, method, 0, 0x5821, crc, csize, size, len(nm))
        f.write(b"PK\3\4" + h + struct.pack("<H", len(extra)) + nm + extra)
        if big:
            with open(data, "rb") as s:
                while b := s.read(1 << 20): f.write(b)
        else: f.write(data)
        self.cd.append(b"PK\1\2" + struct.pack("<H", 20) + h + struct.pack("<HHHHII", 0, 0, 0, 0, 0, off) + nm)

    def finish(self, key):
        f = self.f; at = f.tell(); cd = b"".join(self.cd)
        if at + len(cd) > 0xFFFFFFFE: raise SystemExit("The game is too large for a single APK (4 GB).")
        eocd = lambda o: b"PK\5\6" + struct.pack("<HHHHIIH", 0, 0, len(self.cd), len(self.cd), len(cd), o, 0)
        dg = []
        def chunk(b): dg.append(hashlib.sha256(b"\xa5" + struct.pack("<I", len(b)) + b).digest())
        f.seek(0); left = at
        while left: b = f.read(min(left, 1 << 20)); left -= len(b); chunk(b)
        for part in (cd, eocd(at)):
            for i in range(0, len(part), 1 << 20): chunk(part[i:i + (1 << 20)])
        top = hashlib.sha256(b"\x5a" + struct.pack("<I", len(dg)) + b"".join(dg)).digest()
        L = lambda *p: struct.pack("<I", sum(map(len, p))) + b"".join(p)
        A = 0x0103
        signed = L(L(struct.pack("<I", A) + L(top))) + L(L(_cert(key))) + L()
        signer = L(signed) + L(L(struct.pack("<I", A) + L(_sign(key, signed)))) + L(_spki(key))
        v2 = L(L(signer)); pair = struct.pack("<QI", len(v2) + 4, 0x7109871A) + v2
        n = len(pair) + 24
        blk = struct.pack("<Q", n) + pair + struct.pack("<Q", n) + b"APK Sig Block 42"
        f.seek(at); f.write(blk + cd + eocd(at + len(blk))); f.close()
