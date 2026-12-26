# SPDX-License-Identifier: GPL-3.0-only
"""Reads unversioned Unreal properties (plus blueprint classes) into plain Python values."""
import json, struct
import uearc
from zen import Package, ScriptObjects

class Rd:
    def __init__(self, b, p=0): self.b = b; self.p = p
    def u(self, f, n):
        if self.p + n > len(self.b): raise EOFError(f"at {self.p} of {len(self.b)}")
        v, = struct.unpack_from("<" + f, self.b, self.p); self.p += n; return v
    def u8(self): return self.u("B", 1)
    def i8(self): return self.u("b", 1)
    def u16(self): return self.u("H", 2)
    def i16(self): return self.u("h", 2)
    def u32(self): return self.u("I", 4)
    def i32(self): return self.u("i", 4)
    def u64(self): return self.u("Q", 8)
    def i64(self): return self.u("q", 8)
    def f32(self): return round(self.u("f", 4), 7)
    def f64(self): return self.u("d", 8)
    def raw(self, n):
        if n < 0 or self.p + n > len(self.b): raise EOFError(f"raw {n} at {self.p} of {len(self.b)}")
        v = self.b[self.p:self.p + n]; self.p += n; return v
    def count(self):
        n = self.i32()
        if n < 0 or n > 5_000_000: raise ValueError(f"bad count {n} at {self.p}")
        return n
    def fstr(self):
        n = self.i32()
        if n >= 0: return self.raw(n).rstrip(b"\0").decode("utf-8", "replace")
        return self.raw(-2 * n).decode("utf-16le", "replace").rstrip("\0")

SCALAR = {"Int8": "i8", "Int16": "i16", "Int": "i32", "Int64": "i64", "UInt16": "u16", "UInt32": "u32", "UInt64": "u64",
          "Float": "f32", "Double": "f64", "Str": "fstr", "Utf8Str": "fstr", "AnsiStr": "fstr"}

def vec(fmt, *names):
    return lambda c, r: dict(zip(names, [getattr(r, fmt)() for _ in names]))

NATIVE = {
    "Vector": vec("f64", "X", "Y", "Z"), "Vector2D": vec("f64", "X", "Y"), "Vector4": vec("f64", "X", "Y", "Z", "W"),
    "Quat": vec("f64", "X", "Y", "Z", "W"), "Rotator": vec("f64", "Pitch", "Yaw", "Roll"), "LinearColor": vec("f32", "R", "G", "B", "A"),
    "Vector3f": vec("f32", "X", "Y", "Z"), "Vector2f": vec("f32", "X", "Y"), "Vector4f": vec("f32", "X", "Y", "Z", "W"), "DeprecateSlateVector2D": vec("f32", "X", "Y"),
    "Color": lambda c, r: dict(zip("BGRA", r.raw(4))), "Guid": lambda c, r: r.raw(16).hex(), "IntPoint": vec("i32", "X", "Y"),
    "IntVector": vec("i32", "X", "Y", "Z"), "FrameNumber": lambda c, r: r.i32(), "Timespan": lambda c, r: r.i64(), "DateTime": lambda c, r: r.i64(),
    "Box": lambda c, r: {"Min": NATIVE["Vector"](c, r), "Max": NATIVE["Vector"](c, r), "V": r.u8()},
    "Box2D": lambda c, r: {"Min": NATIVE["Vector2D"](c, r), "Max": NATIVE["Vector2D"](c, r), "V": r.u8()},
    "Plane": vec("f64", "X", "Y", "Z", "W"),
    "GameplayTagContainer": lambda c, r: [c.name(r) for _ in range(r.count())],
    "SoftObjectPath": lambda c, r: c.soft(r), "SoftClassPath": lambda c, r: c.soft(r),
    "RichCurveKey": lambda c, r: dict(interp=r.u8(), tan=r.u8(), w=r.u8(), t=r.f32(), v=r.f32(), at=r.f32(), aw=r.f32(), lt=r.f32(), lw=r.f32()),
    "SimpleCurveKey": vec("f32", "t", "v"),
    "PerPlatformFloat": lambda c, r: (r.u32(), r.f32())[1], "PerPlatformInt": lambda c, r: (r.u32(), r.i32())[1], "PerPlatformBool": lambda c, r: (r.u32(), bool(r.u32()))[1],
    "PerPlatformFrameRate": lambda c, r: (r.u32(), r.i32(), r.i32())[1:],
    "PerQualityLevelInt": lambda c, r: (r.u32(), r.i32(), [(r.i32(), r.i32()) for _ in range(r.count())])[1],
    "PerQualityLevelFloat": lambda c, r: (r.u32(), r.f32(), [(r.i32(), r.f32()) for _ in range(r.count())])[1],
    "MovieSceneFrameRange": lambda c, r: [(r.u8(), r.i32()), (r.u8(), r.i32())],
    "MovieSceneFloatValue": lambda c, r: dict(v=r.f32(), at=r.f32(), lt=r.f32(), aw=r.f32(), lw=r.f32(), wm=r.u8(), interp=r.u8(), tan=r.u8(), pad=r.u8()),
    "MovieSceneDoubleValue": lambda c, r: dict(v=r.f64(), at=r.f32(), lt=r.f32(), aw=r.f32(), lw=r.f32(), wm=r.u8(), interp=r.u8(), tan=r.u8(), pad=r.raw(5) and 0),
}

def _channel(fmt, key):
    def f(c, r):
        pre, post = r.u8(), r.u8()
        r.i32(); t = [r.i32() for _ in range(r.count())]
        r.i32(); v = [NATIVE[key](c, r) for _ in range(r.count())]
        d = getattr(r, fmt)(); has = r.u32(); tr = (r.i32(), r.i32())
        return dict(pre=pre, post=post, times=t, values=v, default=d if has else None, tick=tr)
    return f
NATIVE["MovieSceneFloatChannel"] = _channel("f32", "MovieSceneFloatValue")
NATIVE["MovieSceneDoubleChannel"] = _channel("f64", "MovieSceneDoubleValue")

class Ctx:
    """Property reading for one package."""
    def __init__(self, world, pkg): self.w = world; self.k = pkg

    def name(self, r):
        i, n = r.u32(), r.u32(); i &= 0x3FFFFFFF
        if i >= len(self.k.names): raise ValueError(f"bad name {i} at {r.p}")
        s = self.k.names[i]; return s if not n else f"{s}_{n - 1}"

    def soft(self, r):
        a, b = self.name(r), self.name(r); s = r.fstr()
        return None if a == "None" else f"{a}.{b}" + (":" + s if s else "")

    def text(self, r):
        r.u32(); t = r.i8()
        if t == -1: return r.fstr() if r.u32() else ""
        if t == 0: r.fstr(); r.fstr(); return r.fstr()
        if t == 11: tb = self.name(r); return {"table": tb, "key": r.fstr()}
        if t == 3:  # argument format
            f = self.text(r); a = {}
            for _ in range(r.count()): k = r.fstr(); a[k] = self.targ(r)
            return {"fmt": f, "args": a}
        if t == 4:
            v = self.targ(r);
            if r.u32(): r.raw(4 * 4 + 1 + 4)
            r.fstr(); return {"num": v}
        raise ValueError(f"text history {t}")

    def targ(self, r):
        t = r.i8()
        return [r.i64, r.u64, r.f32, r.f64][t]() if t < 4 else self.text(r)

    def value(self, p, r):
        t = p["type"]
        if t in SCALAR: return getattr(r, SCALAR[t])()
        if t == "Bool": return bool(r.u8())
        if t == "Byte":
            v = r.u8(); return self.w.enum(p.get("enum"), v)
        if t == "Enum": return self.w.enum(p.get("enum"), getattr(r, SCALAR.get(p["inner"]["type"], "u8"))())
        if t == "Name": return self.name(r)
        if t in ("Object", "Class", "WeakObject", "LazyObject", "Interface"): return self.k.ref(r.i32())
        if t in ("SoftObject", "SoftClass"): return self.soft(r)
        if t == "Text": return self.text(r)
        if t == "Struct": return self.struct(p["struct"], r)
        if t == "Array":
            item = self.enumkey if p["inner"]["type"] == "Enum" else self.value
            return [item(p["inner"], r) for _ in range(r.count())]
        if t == "Set":
            for _ in range(r.count()): self.value(p["inner"], r)
            return [self.value(p["inner"], r) for _ in range(r.count())]
        if t == "Map":
            key = self.enumkey if p["key"]["type"] == "Enum" else self.value  # enum keys are stored by name
            for _ in range(r.count()): key(p["key"], r)
            return [[key(p["key"], r), self.value(p["value"], r)] for _ in range(r.count())]
        if t == "Delegate": return [self.k.ref(r.i32()), self.name(r)]
        if t.startswith("Multicast"): return [[self.k.ref(r.i32()), self.name(r)] for _ in range(r.count())]
        if t == "Optional": return self.value(p["inner"], r) if r.u8() else None
        if t == "FieldPath": return [[self.name(r) for _ in range(r.count())], r.i32()]
        raise ValueError("type " + t)

    def enumkey(self, p, r): return self.name(r).split("::")[-1]

    def struct(self, s, r):
        if s in NATIVE: return NATIVE[s](self, r)
        if s in ("InstancedStruct",):
            idx = r.i32(); n = r.i32(); e = r.p + n
            st = self.k.ref(idx)
            try: v = self.struct(st.split(".")[-1] if st and st.startswith("/Script") else st, r) if st else None
            except Exception as x: v = {"_err": str(x)}
            r.p = e; return {"_struct": st, "v": v}
        return self.props(s, r)

    def zero(self, p):
        t = p["type"]
        if t in ("Str", "Utf8Str", "AnsiStr", "Text"): return ""
        if t == "Bool": return False
        if t in ("Array", "Set", "Map"): return []
        if t in ("Byte", "Enum"): return self.w.enum(p.get("enum"), 0)
        if t in SCALAR: return 0
        return None

    def props(self, s, r):
        sc = self.w.schema(s, self.k); frags = []; zn = 0
        while True:
            f = r.u16(); frags.append((f & 0x7F, bool(f & 0x80), f >> 9))
            if f & 0x80: zn += f >> 9
            if f & 0x100: break
        mask = 0
        if zn: mask = int.from_bytes(r.raw(1 if zn <= 8 else 2 if zn <= 16 else (zn + 31) // 32 * 4), "little")
        out = {}; i = 0
        for skip, hz, num in frags:
            i += skip
            for _ in range(num):
                if i >= len(sc): raise ValueError(f"{s}: field {i} of {len(sc)}")
                p, idx = sc[i]; i += 1
                z = False
                if hz: z = mask & 1; mask >>= 1
                try: v = self.zero(p) if z else self.value(p, r)
                except Exception as e: raise type(e)(f"{p['name']}<{e}") if not isinstance(e, EOFError) else ValueError(f"{p['name']}<{e}")
                if p.get("dim", 1) > 1: out.setdefault(p["name"], {})[idx] = v
                else: out[p["name"]] = v
        return out

class World:
    def __init__(self, io, glob, mapfile):
        self.io = io; self.so = ScriptObjects(glob.read(0)); self.m = json.load(open(mapfile))
        self.pk = {}; self.sc = {}; self.bp = {}
        self.where = {}
        for f in io.files:
            if f.endswith((".uasset", ".umap")):
                b = f.rsplit(".", 1)[0]
                if "/Content/" in b:
                    a, c = b.split("/Content/", 1); a = a.split("/")[-1]
                    self.where["/" + ("Engine" if a == "Engine" else "Game" if a == uearc.NAME else a) + "/" + c] = f

    def pkg(self, name):
        if name not in self.pk:
            f = self.where.get(name)
            self.pk[name] = Package(self.io.get(f), self.so) if f else None
        return self.pk[name]

    def enum(self, e, v):
        if not e: return v
        d = self.m["enums"].get(e)
        return d.get(str(v), v) if d else v

    def find(self, ref, k):
        """(package, export) for a reference string made by Package.ref/obj."""
        if ref.startswith("export:"):
            for e in k.exports:
                if e["name"] == ref[7:]: return k, e
        elif "#" in ref:
            n, h = ref.split("#"); q = self.pkg(n)
            if q:
                for e in q.exports:
                    if e["hash"] == int(h, 16): return q, e
        return None, None

    def schema(self, s, k):
        key = s if s and not s.startswith("export:") else (k.name, s)
        if key in self.sc: return self.sc[key]
        out = []
        if s is None: raise ValueError("no struct")
        if s.startswith("/Script/"): s = s.rsplit(".", 1)[-1]
        if s.startswith("export:") or "#" in s:
            q, e = self.find(s, k)
            if not e: raise ValueError("no schema " + s)
            d = self.bpstruct(q, e); own = d["props"]; sup = d["super"]
            rest = self.schema(sup, q) if sup else []
        else:
            v = self.m["classes"].get(s) or self.m["structs"].get(s)
            if v is None: raise ValueError("no schema " + s)
            own = v["props"]; sup = v["super"]
            rest = self.schema(sup, k) if sup and sup != "ObjectChooser" else []
        for p in own:
            for i in range(p.get("dim", 1)): out.append((p, i))
        self.sc[key] = out + rest
        return self.sc[key]

    # blueprint-made classes, functions and structs -------------------------------------------------
    def field(self, c, r):
        t = c.name(r)
        if t == "None": return None
        p = {"type": t.replace("Property", ""), "name": c.name(r)}
        dim = r.i32(); r.i32(); p["flags"] = r.u64(); r.u16(); c.name(r); r.u8()
        if dim != 1: p["dim"] = dim
        t = p["type"] = {"MulticastInlineDelegate": "MulticastInline", "MulticastSparseDelegate": "MulticastSparse"}.get(p["type"], p["type"])
        if t in ("Object", "WeakObject", "LazyObject", "SoftObject", "Interface"): p["cls"] = c.k.ref(r.i32())
        elif t in ("Class", "SoftClass"): p["cls"] = c.k.ref(r.i32()); p["meta"] = c.k.ref(r.i32())
        elif t == "Struct":
            s = c.k.ref(r.i32()); p["struct"] = s.rsplit(".", 1)[-1] if s and s.startswith("/Script") else s
        elif t == "Byte": s = c.k.ref(r.i32()); p["enum"] = s and s.rsplit(".", 1)[-1]
        elif t == "Enum": s = c.k.ref(r.i32()); p["enum"] = s and s.rsplit(".", 1)[-1]; p["inner"] = self.field(c, r)
        elif t in ("Array", "Set", "Optional"): p["inner"] = self.field(c, r)
        elif t == "Map": p["key"] = self.field(c, r); p["value"] = self.field(c, r)
        elif t == "Bool": r.raw(6)
        elif t == "Delegate" or t.startswith("Multicast"): r.i32()
        return p

    def bpstruct(self, k, e):
        key = (k.name, e["name"], e["outer"])
        if key in self.bp: return self.bp[key]
        c = Ctx(self, k); r = Rd(k.data(e)); cls = k.obj(e["cls"])
        d = {"obj": c.props(cls, r)}
        if r.u32(): r.raw(16)
        d["super"] = k.ref(r.i32()); d["children"] = [k.ref(r.i32()) for _ in range(r.count())]
        d["props"] = [self.field(c, r) for _ in range(r.count())]
        d["codesize"] = r.i32(); d["code"] = r.raw(r.i32())
        if cls.endswith(".Function"): d["fflags"] = r.u32()
        self.bp[key] = d
        return d

    def export(self, k, e):
        """Properties of one export, and where its class's own binary data starts."""
        c = Ctx(self, k); r = Rd(k.data(e)); cls = k.obj(e["cls"])
        v = c.props(cls, r)
        if not e["flags"] & 0x10 and r.p + 4 <= len(r.b) and r.u32(): r.raw(16)
        return v, r

def open_world(mapfile):
    from uearc import main_io, global_io
    return World(main_io(), global_io(), mapfile)
