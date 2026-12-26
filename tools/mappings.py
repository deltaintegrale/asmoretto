# SPDX-License-Identifier: GPL-3.0-only
"""Recovers Unreal reflection data (classes, structs, enums and their fields) from the game program,
reading its static tables only; nothing is run.   usage: mappings.py game.exe out.json"""
import os, struct, sys, json
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "pylib"))
import numpy as np
import capstone

TYPES = ["Byte", "Int8", "Int16", "Int", "Int64", "UInt16", "UInt32", "UInt64", "?8", "?9", "Float", "Double", "Bool",
         "SoftClass", "WeakObject", "LazyObject", "SoftObject", "Class", "Object", "Interface", "Name", "Str", "Array",
         "Map", "Set", "Struct", "Delegate", "MulticastInline", "MulticastSparse", "Text", "Enum", "FieldPath",
         "Double", "Optional", "VerseValue", "Utf8Str", "AnsiStr"]

class Exe:
    def __init__(self, path):
        f = self.f = open(path, "rb").read()
        pe, = struct.unpack_from("<I", f, 0x3C)
        ns, = struct.unpack_from("<H", f, pe + 6); oh, = struct.unpack_from("<H", f, pe + 20)
        self.base, = struct.unpack_from("<Q", f, pe + 24 + 24)
        self.secs = {}
        for i in range(ns):
            o = pe + 24 + oh + 40 * i
            vs, va, rs, ro = struct.unpack_from("<4I", f, o + 8)
            self.secs[f[o:o + 8].rstrip(b"\0").decode()] = (self.base + va, vs, ro, rs)
        self.cs = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_64)
        self.leas = {}

    def off(self, v):
        for a, vs, ro, rs in self.secs.values():
            if a <= v < a + rs: return ro + v - a
        return None

    def inside(self, sec, v):
        a, vs, _, _ = self.secs[sec]
        return a <= v < a + vs

    def q(self, v): return struct.unpack_from("<Q", self.f, self.off(v))[0]
    def u32(self, v): return struct.unpack_from("<I", self.f, self.off(v))[0]
    def u16(self, v): return struct.unpack_from("<H", self.f, self.off(v))[0]

    def s(self, v):
        o = self.off(v)
        if not v or o is None: return None
        return self.f[o:self.f.index(b"\0", o)].decode("utf-8", "replace")

    def ws(self, v):
        o = self.off(v)
        if not v or o is None: return None
        e = o
        while self.f[e:e + 2] != b"\0\0" and e - o < 400: e += 2
        return self.f[o:e].decode("utf-16le", "replace")

    def ro(self, v): return not v & 7 and (self.inside(".rdata", v) or self.inside(".data", v)) and self.off(v) is not None

    def refs(self, fn, depth=0):
        """Addresses a small function loads with lea (following jump thunks)."""
        if fn in self.leas: return self.leas[fn]
        out = []; o = self.off(fn)
        if o is None: return out
        for ins in self.cs.disasm(self.f[o:o + 460], fn):
            if ins.mnemonic == "jmp" and ins.op_str.startswith("0x") and not out and depth < 3:
                return self.refs(int(ins.op_str, 16), depth + 1)
            if ins.mnemonic == "lea" and "rip" in ins.op_str:
                out.append(ins.address + ins.size + int.from_bytes(ins.bytes[-4:], "little", signed=True))
            if ins.mnemonic == "int3": break
        self.leas[fn] = out
        return out

def main(src, dst):
    x = Exe(src)
    ra, rv, ro, rs = x.secs[".rdata"]; ta, tv, _, _ = x.secs[".text"]; da, dv, _, _ = x.secs[".data"]
    q = np.frombuffer(x.f, "<u8", rs // 8, ro)
    T = (q >= ta) & (q < ta + tv); R = (q >= ra) & (q < ra + rv); D = (q >= da) & (q < da + dv)
    n = len(q)
    classes, structs, enums = {}, {}, {}
    # class: {outer fn, inner fn, wide name, info*}; struct: {outer fn, ops fn|0, wide name, info*}; enum: {outer fn, wide name, info*}
    def struct_params(fn):
        for r in x.refs(fn):
            if not x.ro(r): continue
            try:
                a = [x.q(r + 8 * i) for i in range(6)]
                nm = x.s(a[3])
            except Exception: continue
            if x.inside(".text", a[0]) and (not a[1] or x.inside(".text", a[1])) and x.off(a[3]) and nm and nm.replace("_", "").isalnum() and (not a[4] or x.ro(a[4])):
                return nm, a[1], a[4], a[5] & 0xFFFF
        return None

    def class_params(fn):
        for r in x.refs(fn):
            if not x.ro(r): continue
            try: a = [x.q(r + 8 * i) for i in range(8)]
            except Exception: continue
            if x.inside(".text", a[0]) and x.ro(a[3]) and x.inside(".text", x.q(a[3])) and (a[7] & 15) and (not a[5] or x.ro(a[5])):
                return a
        return None

    def good(nm): return bool(nm) and len(nm) > 2 and nm.isascii() and nm.replace("_", "").replace(":", "").isalnum()
    Z = q == 0
    for i in np.nonzero(T[:n - 3] & R[1:n - 2] & D[2:n - 1] & Z[3:n])[0]:
        nm = x.ws(int(q[i + 1])); fn = int(q[i])
        if not good(nm): continue
        if nm[0] in "UAI" and nm[1].isupper() and class_params(fn): structs[fn] = nm
        else: enums[fn] = nm
    for i in np.nonzero(T[:n - 4] & (T[1:n - 3] | Z[1:n - 3]) & R[2:n - 2] & D[3:n - 1] & Z[4:n])[0]:
        nm = x.ws(int(q[i + 2])); fn = int(q[i])
        if good(nm) and fn not in structs: structs[fn] = nm

    def parse_props(arr, num):
        ptrs = [x.q(arr + 8 * i) for i in range(num)]
        def take():
            a = ptrs.pop(); g = x.u32(a + 24); t = g & 0x3F
            p = {"name": x.s(x.q(a)), "type": TYPES[t] if t < len(TYPES) else f"?{t:x}"}
            dim = x.u16(a + 48) if TYPES[t] != "Bool" else x.u16(a + 48)
            if dim != 1: p["dim"] = dim
            ty = p["type"]
            if ty == "Struct":
                fn = x.q(a + 56); p["struct"] = fn; need.add(fn)
            elif ty in ("Byte", "Enum"):
                fn = x.q(a + 56)
                if fn: p["enum"] = fn; nenum.add(fn)
            if ty in ("Enum", "Array", "Set", "Optional"): p["inner"] = take()
            elif ty == "Map": p["key"] = take(); p["value"] = take()
            return p
        out = []
        while ptrs: out.append(take())
        return out[::-1]

    need, nenum = set(), set()
    res = {"classes": {}, "structs": {}, "enums": {}}
    sname, ename = {}, {}

    todo = list(structs.items()); bad = 0
    for fn, nm in todo:
        c = class_params(fn) if nm[0] in "UAI" and nm[1].isupper() else None
        if c:
            cnt = c[7] & 0xFFFFFFFF
            ndep, nfun, nprop = cnt & 15, cnt >> 4 & 2047, cnt >> 15 & 2047
            deps = [x.q(c[3] + 8 * i) for i in range(ndep)]
            classes[fn] = nm
            try: props = parse_props(c[5], nprop) if nprop else []
            except Exception: bad += 1; continue
            res["classes"][nm[1:]] = {"super": deps[0] if ndep > 1 else None, "props": props, "ctor": fn}
        else:
            need.add(fn)
    done = set()
    while need - done:
        for fn in list(need - done):
            done.add(fn); p = struct_params(fn)
            if not p: bad += 1; continue
            nm, sup, arr, num = p; sname[fn] = nm
            if sup: need.add(sup)
            try: props = parse_props(arr, num) if num else []
            except Exception: bad += 1; continue
            res["structs"][nm] = {"super": sup or None, "props": props}
    for fn in nenum | set(enums):
        for r in x.refs(fn):
            if not x.ro(r): continue
            try:
                a = [x.q(r + 8 * i) for i in range(5)]; nm = x.s(a[2])
                if not (x.inside(".text", a[0]) and nm and x.ro(a[4])): continue
                num = x.u32(r + 44)
                if num > 4000: num &= 0xFFFF
                vals = {}
                for i in range(num):
                    s = x.s(x.q(a[4] + 16 * i))
                    if not s: break
                    vals[str(x.q(a[4] + 16 * i + 8))] = s.split("::")[-1]
            except Exception: continue
            ename[fn] = nm; res["enums"][nm] = vals; break
    def fix(p):
        if "struct" in p: p["struct"] = sname.get(p["struct"])
        if "enum" in p: p["enum"] = ename.get(p["enum"])
        for k in ("inner", "key", "value"):
            if k in p: fix(p[k])
    for g, names in (("classes", classes), ("structs", sname)):
        for k, v in res[g].items():
            s = names.get(v["super"]); v["super"] = (s[1:] if s and g == "classes" else s)
            for p in v["props"]: fix(p)
    json.dump(res, open(dst, "w"))
    if __name__ == "__main__": print({k: len(v) for k, v in res.items()}, "unparsed", bad)

if __name__ == "__main__": main(sys.argv[1], sys.argv[2])
