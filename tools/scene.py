# SPDX-License-Identifier: GPL-3.0-only
"""Flattens the game's levels: every visible component with its world matrix and full settings (template values included)."""
import math
import sys, os
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "pylib"))
import numpy as np

def rot(r):
    if not r: return np.eye(3)
    p, y, l = (math.radians(r[k]) for k in ("Pitch", "Yaw", "Roll"))
    sp, cp, sy, cy, sr, cr = math.sin(p), math.cos(p), math.sin(y), math.cos(y), math.sin(l), math.cos(l)
    return np.array([[cp * cy, cp * sy, sp], [sr * sp * cy - cr * sy, sr * sp * sy + cr * cy, -sr * cp],
                     [-(cr * sp * cy + sr * sy), cy * sr - cr * sp * sy, cr * cp]])  # rows = X, Y, Z axes

def xform(p):
    s = p.get("RelativeScale3D") or dict(X=1, Y=1, Z=1); t = p.get("RelativeLocation") or dict(X=0, Y=0, Z=0)
    m = np.eye(4); m[:3, :3] = np.diag([s["X"], s["Y"], s["Z"]]) @ rot(p.get("RelativeRotation")); m[3, :3] = [t["X"], t["Y"], t["Z"]]
    return m  # row vectors: v' = v @ m

class Levels:
    def __init__(self, w): self.w = w; self.memo = {}

    def template(self, k, v):
        """(package, export) an FPackageObjectIndex points at."""
        if v == 0xFFFFFFFFFFFFFFFF: return None, None
        t = v >> 62
        if t == 0: return k, k.exports[v & 0xFFFFFFFF]
        if t == 1: return None, None
        q = self.w.pkg(k.packages[(v >> 32) & 0x3FFFFFFF]); h = k.hashes[v & 0xFFFFFFFF]
        for e in q.exports if q else []:
            if e["hash"] == h: return q, e
        return None, None

    def full(self, k, e):
        """An object's settings on top of those of the template it was made from."""
        key = (k.name, e["off"])
        if key not in self.memo:
            q, t = self.template(k, e["tpl"])
            base = dict(self.full(q, t)) if t else {}
            try: base.update(self.w.export(k, e)[0])
            except Exception as x: base["_err"] = str(x)
            self.memo[key] = base
        return self.memo[key]

    def world(self, k, i, depth=0):
        p = self.full(k, k.exports[i]); m = xform(p); a = p.get("AttachParent")
        if a is not None and getattr(a, "idx", None) is not None and depth < 20:
            own = self.w.export(k, k.exports[i])[0].get("AttachParent")
            if own is not None: m = m @ self.world(k, own.idx, depth + 1)
        return m

    def components(self, name):
        k = self.w.pkg(name)
        for i, e in enumerate(k.exports):
            c = k.obj(e["cls"]) or ""
            if not c.endswith(("Component", "Component_C")): continue
            p = self.full(k, e); o = e["outer"]
            oe = k.exports[o & 0xFFFFFFFF] if o >> 62 == 0 else None
            yield dict(i=i, name=e["name"], cls=c.split(".")[-1], actor=oe["name"] if oe else None, acls=(k.obj(oe["cls"]) or "").split("/")[-1].split("#")[0].split(".")[-1] if oe else None,
                       aprops=self.full(k, oe) if oe else {}, p=p, m=self.world(k, i))
