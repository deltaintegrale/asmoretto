# SPDX-License-Identifier: GPL-3.0-only
"""Readers for the game's plain (unencrypted) .utoc/.ucas and v12 .pak archives."""
import hashlib, os, struct, sys
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "pylib"))
import ooz

PAKS = ""  # folder of the archives, set by locate()
NAME = ""  # project name of the game, set by locate()
KNOWN = "49ca1870b75ee6aa5a81b5c81e603321611fa005ee2a0e6eebf9e926104bed10"  # SHA-256 of the supported game's project name
N = 0xFFFFFFFF

def oodle(b, n):
    return ooz.decompress(bytes(b), n)

class IoStore:
    def __init__(self, base):
        d = self.d = open(base + ".utoc", "rb").read()
        self.cas = open(base + ".ucas", "rb")
        hdr, ne, nb, _, nm, ml, self.bs, ds, _ = struct.unpack_from("<9I", d, 20)
        flags = d[80]
        if flags & 2: raise SystemExit("These game archives are locked with encryption, so they cannot be converted.")
        seeds, = struct.unpack_from("<I", d, 84)
        nohash, = struct.unpack_from("<I", d, 96)
        p = hdr
        self.ids = [d[p + i * 12:p + i * 12 + 12] for i in range(ne)]; p += 12 * ne
        self.off = [(int.from_bytes(d[p + i * 10:p + i * 10 + 5], "big"), int.from_bytes(d[p + i * 10 + 5:p + i * 10 + 10], "big")) for i in range(ne)]
        p += 10 * ne + 4 * seeds + 4 * nohash
        self.blk = p; p += nb * 12
        self.methods = ["none"] + [d[p + i * ml:p + (i + 1) * ml].split(b"\0")[0].decode() for i in range(nm)]; p += nm * ml
        self.byid = {c: i for i, c in enumerate(self.ids)}
        self.files = {}
        if not (flags & 8) or not ds:
            return
        q = p
        def fstr(q):
            n, = struct.unpack_from("<i", d, q); q += 4
            if n >= 0: return d[q:q + n].rstrip(b"\0").decode("utf-8"), q + n
            return d[q:q - 2 * n].decode("utf-16le").rstrip("\0"), q - 2 * n
        self.mount, q = fstr(q)
        n, = struct.unpack_from("<I", d, q); q += 4
        dirs = [struct.unpack_from("<4I", d, q + 16 * i) for i in range(n)]; q += 16 * n
        n, = struct.unpack_from("<I", d, q); q += 4
        files = [struct.unpack_from("<3I", d, q + 12 * i) for i in range(n)]; q += 12 * n
        n, = struct.unpack_from("<I", d, q); q += 4
        strs = []
        for _ in range(n):
            s, q = fstr(q); strs.append(s)
        stack = [(0, "")]
        while stack:
            di, base_ = stack.pop()
            while di != N:
                nm_, ch, sib, f = dirs[di]
                path = base_ + (strs[nm_] + "/" if nm_ != N else "")
                while f != N:
                    a, nx, toc = files[f]; self.files[path + strs[a]] = toc; f = nx
                if ch != N: stack.append((ch, path))
                di = sib

    def read(self, toc):
        off, ln = self.off[toc]
        out = bytearray(); first = off // self.bs
        last = (off + ln - 1) // self.bs if ln else first - 1
        for b in range(first, last + 1):
            r = self.d[self.blk + b * 12:self.blk + b * 12 + 12]
            o = int.from_bytes(r[:5], "little"); cs = int.from_bytes(r[5:8], "little")
            us = int.from_bytes(r[8:11], "little"); m = r[11]
            self.cas.seek(o); raw = self.cas.read(cs)
            out += raw[:us] if m == 0 else oodle(raw, us)
        s = off - first * self.bs
        return bytes(out[s:s + ln])

    def get(self, path):
        return self.read(self.files[path])

class Pak:
    def __init__(self, path):
        self.f = f = open(path, "rb")
        f.seek(0, 2); end = f.tell()
        f.seek(end - 221); ft = f.read(221)
        enc = ft[16]; magic, self.ver = struct.unpack_from("<II", ft, 17)
        assert magic == 0x5A6F12E1 and not enc, "locked or unknown pak"
        io, isz = struct.unpack_from("<QQ", ft, 25)
        self.methods = ["none"] + [ft[61 + 32 * i:93 + 32 * i].split(b"\0")[0].decode() for i in range(5)]
        f.seek(io); ix = f.read(isz)
        def fstr(d, q):
            n, = struct.unpack_from("<i", d, q); q += 4
            if n >= 0: return d[q:q + n].rstrip(b"\0").decode("utf-8"), q + n
            return d[q:q - 2 * n].decode("utf-16le").rstrip("\0"), q - 2 * n
        self.mount, q = fstr(ix, 0)
        self.count, seed, has = struct.unpack_from("<IQI", ix, q); q += 16
        if has: q += 36
        has, = struct.unpack_from("<I", ix, q); q += 4
        do, ds = struct.unpack_from("<QQ", ix, q); q += 36
        n, = struct.unpack_from("<I", ix, q); q += 4
        self.enc = ix[q:q + n]
        f.seek(do); dd = f.read(ds)
        nd, = struct.unpack_from("<I", dd, 0); q = 4
        self.files = {}
        for _ in range(nd):
            dn, q = fstr(dd, q); nf, = struct.unpack_from("<I", dd, q); q += 4
            for _ in range(nf):
                fn, q = fstr(dd, q); o, = struct.unpack_from("<i", dd, q); q += 4
                self.files[(dn if dn != "/" else "") + fn] = o

    def entry(self, path):
        e = self.enc; q = self.files[path]
        v, = struct.unpack_from("<I", e, q); q += 4
        bs = v & 0x3F
        if bs == 0x3F: bs, = struct.unpack_from("<I", e, q); q += 4
        else: bs <<= 11
        nb = (v >> 6) & 0xFFFF; encd = (v >> 22) & 1; m = (v >> 23) & 0x3F
        def num(bit):
            nonlocal q
            if v >> bit & 1: r, = struct.unpack_from("<I", e, q); q += 4
            else: r, = struct.unpack_from("<Q", e, q); q += 8
            return r
        off = num(31); us = num(30); cs = num(29) if m else us
        assert not encd, "encrypted entry " + path
        hs = 53 + (4 + 16 * nb if m else 0)
        blocks = []
        if nb == 1 and m: blocks = [(off + hs, cs)]
        elif nb:
            p = off + hs
            for _ in range(nb):
                c, = struct.unpack_from("<I", e, q); q += 4
                blocks.append((p, c)); p += c
        return off, us, cs, m, bs, blocks, hs

    def get(self, path):
        off, us, cs, m, bs, blocks, hs = self.entry(path)
        if not m:
            self.f.seek(off + hs); return self.f.read(us)
        out = bytearray()
        bs = bs or us  # single-block files smaller than a block store no block size
        for o, c in blocks:
            self.f.seek(o); out += oodle(self.f.read(c), min(bs, us - len(out)))
        return bytes(out)

def copies(folder):
    """Searches the whole folder. Returns the project name, the archive folders and the programs of every copy of the game."""
    name, paks, exes = "", [], []
    known = lambda f, end: f.lower().endswith(end) and hashlib.sha256(f[:-len(end)].lower().encode()).hexdigest() == KNOWN
    for root, _, files in os.walk(folder):
        for f in files:
            if known(f, "-windows.utoc"): name = f[:-len("-windows.utoc")].upper(); paks.append(root)
            elif known(f, "-win64-shipping.exe"): exes.append(os.path.join(root, f))
    return name, paks, exes

def locate(folder):
    """Finds the game's archives and program inside any folder; returns the program's path or None. Stops if there are several copies."""
    global PAKS, NAME
    name, paks, exes = copies(folder)
    if not paks: return None
    if len(paks) > 1 or len(exes) > 1:
        # <copy>/Content/Paks and <copy>/Binaries/Win64 belong to the same copy
        base = lambda d, *end: os.path.dirname(os.path.dirname(d)) if d.lower().split(os.sep)[-2:] == list(end) else d
        found = {base(d, "content", "paks") for d in paks} | {base(os.path.dirname(e), "binaries", "win64") for e in exes}
        raise SystemExit("\n".join(["Several copies of the game were found. Choose the folder of only one:", *sorted(found)]))
    PAKS, NAME = paks[0], name
    return exes[0] if exes else None

def main_io(): return IoStore(os.path.join(PAKS, NAME + "-Windows"))
def global_io(): return IoStore(os.path.join(PAKS, "global"))
def main_pak(): return Pak(os.path.join(PAKS, NAME + "-Windows.pak"))

if __name__ == "__main__":
    p = main_pak(); print("pak", p.ver, p.mount, p.count, p.methods)
    for k in sorted(p.files):
        if "Engine/" in k and "Slate" in k: continue
        _, us, cs, m, *_ = p.entry(k); print(us, p.methods[m], k)
