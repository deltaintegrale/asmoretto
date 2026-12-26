# SPDX-License-Identifier: GPL-3.0-only
"""Parses Unreal 5.x cooked ("zen") package headers and the global script-object table."""
import struct

def name_batch(d, p):
    n, = struct.unpack_from("<I", d, p); p += 4
    if not n: return [], p
    p += 4 + 8 + 8 * n  # string bytes, hash version, hashes
    hd = d[p:p + 2 * n]; p += 2 * n
    base = p; out = []
    for i in range(n):
        v = hd[2 * i] << 8 | hd[2 * i + 1]
        ln = v & 0x7FFF
        if v & 0x8000:
            out.append(d[p:p + 2 * ln].decode("utf-16le")); p += 2 * ln
        else:
            out.append(d[p:p + ln].decode("latin1")); p += ln
    return out, p

def fname(names, i, num):
    s = names[i & 0x3FFFFFFF]
    return s if not num else f"{s}_{num - 1}"

class Ref(str):
    """An object reference that keeps its package and export index."""
    idx = None

class ScriptObjects:
    def __init__(self, data):
        names, p = name_batch(data, 0)
        n, = struct.unpack_from("<I", data, p); p += 4
        self.by = {}
        for i in range(n):
            a, b, g, o, c = struct.unpack_from("<IIQQQ", data, p + 32 * i)
            self.by[g] = (fname(names, a, b), o, c)

    def path(self, g):
        r = self.by.get(g)
        if not r: return f"?{g:x}"
        return r[0] if r[1] == 0xFFFFFFFFFFFFFFFF else self.path(r[1]) + "." + r[0]

    def name(self, g):
        r = self.by.get(g)
        return r[0] if r else f"?{g:x}"

class Package:
    def __init__(self, d, so):
        self.d = d; self.so = so
        ver, self.hsize, ni, nn, self.flags, self.cooked = struct.unpack_from("<IIIIII", d, 0)
        assert not ver, "versioned header"
        (hsh, imp, exp, beb, dbh, dbe, ipn) = struct.unpack_from("<7I", d, 24)
        self.names, _ = name_batch(d, 60)
        self.name = fname(self.names, ni, nn)
        self.hashes = [struct.unpack_from("<Q", d, hsh + 8 * i)[0] for i in range((imp - hsh) // 8)]
        raw = [struct.unpack_from("<Q", d, imp + 8 * i)[0] for i in range((exp - imp) // 8)]
        pk, p = name_batch(d, ipn)
        self.packages = []
        for s in pk:
            num, = struct.unpack_from("<i", d, p); p += 4
            self.packages.append(s if not num else f"{s}_{num - 1}")
        self.imports = []
        for v in raw:
            t = v >> 62
            if v == 0xFFFFFFFFFFFFFFFF: self.imports.append(("null",))
            elif t == 1: self.imports.append(("script", v))
            elif t == 2:
                self.imports.append(("pkg", self.packages[(v >> 32) & 0x3FFFFFFF], self.hashes[v & 0xFFFFFFFF]))
            else: self.imports.append(("?", v))
        self.exports = []
        for i in range((beb - exp) // 72):
            so_, ss, a, b, outer, cls, sup, tpl, h, fl, ff = struct.unpack_from("<QQIIQQQQQIB", d, exp + 72 * i)
            self.exports.append(dict(off=self.hsize + so_, size=ss, name=fname(self.names, a, b), outer=outer, cls=cls,
                                     sup=sup, tpl=tpl, hash=h, flags=fl))

    def obj(self, v):
        """Describe an FPackageObjectIndex."""
        if v == 0xFFFFFFFFFFFFFFFF: return None
        t = v >> 62
        if t == 0: return "export:" + self.exports[v & 0xFFFFFFFF]["name"]
        if t == 1: return self.so.path(v)
        return self.packages[(v >> 32) & 0x3FFFFFFF] + f"#{self.hashes[v & 0xFFFFFFFF]:016x}"

    def ref(self, i):
        """Describe an FPackageIndex (as stored inside export data)."""
        if i == 0: return None
        if i > 0:
            if i > len(self.exports): return f"badexp{i}"
            r = Ref("export:" + self.exports[i - 1]["name"]); r.idx = i - 1; return r
        if -i - 1 >= len(self.imports): return f"badimp{i}"
        m = self.imports[-i - 1]
        if m[0] == "script": return self.so.path(m[1])
        if m[0] == "pkg": return f"{m[1]}#{m[2]:016x}"
        return None

    def data(self, e): return self.d[e["off"]:e["off"] + e["size"]]
