# SPDX-License-Identifier: GPL-3.0-only
"""Reads the visible geometry (LOD 0) of the game's cooked static meshes."""
import os, struct, sys
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "pylib"))
import numpy as np

def _sections(d, end):
    """The section list ends right before: bounds (7 doubles), max deviation f32, 3 x u32, strip flags 2 bytes."""
    for n in range(1, 17):
        s = end - 74 - 40 * n
        if s < 4: break
        if struct.unpack_from("<i", d, s - 4)[0] != n: continue
        out = []; ok = True; nxt = 0
        for i in range(n):
            m, first, tris, lo, hi = struct.unpack_from("<iiIII", d, s + 40 * i)
            flags = struct.unpack_from("<5I", d, s + 40 * i + 20)
            if not (0 <= m < 64 and first == nxt and max(flags) <= 1 and lo <= hi): ok = False; break
            nxt = first + tris * 3; out.append((m, first, tris))
        if ok: return out
    return None

def lod0(d):
    """dict(pos, nrm, uv, idx, sections) from the native bytes of a StaticMesh export."""
    p = 0
    while True:
        p = d.find(b"\x0c\0\0\0", p)
        if p < 0 or p + 16 > len(d): return None
        st, n, es, c = struct.unpack_from("<IIII", d, p)
        if es == 12 and n == c and n > 2 and p + 16 + 12 * n < len(d):
            sec = _sections(d, p)
            if sec: break
        p += 1
    q = p + 16; pos = np.frombuffer(d, "<f4", 3 * n, q).reshape(-1, 3); q += 12 * n
    q += 2; ntc, nv, full, hi = struct.unpack_from("<IIII", d, q); q += 16
    assert nv == n and ntc <= 8, (nv, n, ntc)
    es, c = struct.unpack_from("<II", d, q); q += 8
    if hi: nrm = np.frombuffer(d, "<i2", 8 * n, q).reshape(-1, 8)[:, 4:7] / 32767.0
    else: nrm = np.frombuffer(d, "i1", 8 * n, q).reshape(-1, 8)[:, 4:7] / 127.0
    q += es * c; es, c = struct.unpack_from("<II", d, q); q += 8
    uv = np.frombuffer(d, "<f4" if full else "<f2", 2 * ntc * n, q).reshape(n, ntc, 2)[:, 0].astype("f4"); q += es * c
    q += 2; st, cn = struct.unpack_from("<II", d, q); q += 8; col = None
    if cn:
        es, c = struct.unpack_from("<II", d, q); q += 8; col = np.frombuffer(d, "u1", es * c, q).reshape(-1, 4); q += es * c
    b32, es, c = struct.unpack_from("<III", d, q); q += 12
    idx = np.frombuffer(d, "<u4" if b32 else "<u2", c // (4 if b32 else 2), q).astype("u4")
    assert idx.max() < n, "index out of range"
    return dict(pos=pos, nrm=nrm.astype("f4"), uv=uv, col=col, idx=idx, sections=sec)
