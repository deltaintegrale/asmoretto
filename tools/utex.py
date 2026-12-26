# SPDX-License-Identifier: GPL-3.0-only
"""Decodes the game's cooked textures to pictures."""
import os, struct, sys
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "pylib"))
import texture2ddecoder as t2d
from PIL import Image

BLK = {"PF_BC7": 16, "PF_DXT5": 16, "PF_BC5": 16, "PF_DXT1": 8, "PF_BC4": 8}
def mipsize(f, w, h):
    if f in BLK: return ((w + 3) // 4) * ((h + 3) // 4) * BLK[f]
    return w * h * {"PF_B8G8R8A8": 4, "PF_G8": 1}[f]

def raw(w, n):
    """(format, width, height, top mip bytes) of a Texture2D package."""
    k = w.pkg(n)
    for e in k.exports:
        if (k.obj(e["cls"]) or "").endswith(".Texture2D"): break
    else: return None
    d = k.data(e); p = d.find(b"PF_")
    if p < 0: return None
    end = d.index(b"\0", p); f = d[p:end].decode()
    W, H = struct.unpack_from("<ii", d, p - 16); n1 = mipsize(f, W, H)
    b = w.where[n].rsplit(".", 1)[0] + ".ubulk"
    if b in w.io.files:
        x = w.io.get(b)
        if len(x) >= n1: return f, W, H, x[:n1]
    q = end + 1 + 12
    return f, W, H, d[q:q + n1]

def image(f, W, H, x):
    if f == "PF_B8G8R8A8": return Image.frombuffer("RGBA", (W, H), x, "raw", "BGRA", 0, 1)
    if f == "PF_G8": return Image.frombuffer("L", (W, H), x)
    fn = {"PF_BC7": t2d.decode_bc7, "PF_DXT5": t2d.decode_bc3, "PF_DXT1": t2d.decode_bc1, "PF_BC5": t2d.decode_bc5, "PF_BC4": t2d.decode_bc4}[f]
    return Image.frombuffer("RGBA", (W, H), fn(x, W, H), "raw", "BGRA", 0, 1)
