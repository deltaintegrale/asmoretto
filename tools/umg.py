# SPDX-License-Identifier: GPL-3.0-only
"""Converts the game's screen layouts (widget trees) to compact nested nodes."""
from chobi import leaf
SKIP = {"Slot", "Slots", "Navigation", "PersistentGuid", "UberGraphFrame", "bHasScriptImplementedTick", "bHasScriptImplementedPaint", "bIsVariable", "Clipping", "bOverride_Cursor", "Brush", "Font",
        "WidgetStyle", "RenderTransform", "RenderTransformPivot", "ColorAndOpacity", "Background", "Visibility", "Text", "bIsEnabled", "ForegroundColor", "ToolTipText", "Count Timer", "ShadowOffset", "StrikeBrush"}

def r(x): return round(float(x or 0), 4)

class UI:
    def __init__(self, w, L, mat): self.w = w; self.L = L; self.mat = mat; self.kinds = {}

    def color(self, c):
        if not isinstance(c, dict): return None
        c = c.get("SpecifiedColor", c)
        return [r(c.get(q)) for q in "RGBA"] if isinstance(c, dict) and "R" in c else None

    def brush(self, b, k):
        if not isinstance(b, dict): return None
        o = {}; s = b.get("ImageSize") or {}; img = b.get("ResourceObject")
        if s: o["w"], o["h"] = r(s.get("X")), r(s.get("Y"))
        if img:
            c = self.kind(img); o["img"] = leaf(img)
            if c.startswith("Material"): m = self.mat(img, k); o["mat"] = o["img"]; o["img"] = m["tex"]; o["p"] = {a: v for a, v in m["p"].items()}
        if b.get("DrawAs"): o["as"] = b["DrawAs"].replace("ESlateBrushDrawType::", "")
        m = b.get("Margin")
        if m: o["m"] = [r(m.get(q)) for q in ("Left", "Top", "Right", "Bottom")]
        t = self.color(b.get("TintColor"))
        if t and t != [1, 1, 1, 1]: o["tint"] = t
        q = b.get("OutlineSettings")
        if isinstance(q, dict) and b.get("DrawAs") == "RoundedBox": o["round"] = {"r": r((q.get("CornerRadii") or {}).get("X")), "w": r(q.get("Width")), "c": self.color(q.get("Color"))}
        return o

    def kind(self, ref):
        if ref not in self.kinds:
            k, e = self.w.find(ref, None); self.kinds[ref] = k.obj(e["cls"]).split(".")[-1] if e else ""
        return self.kinds[ref]

    def text(self, t): return "#" + t["key"] if isinstance(t, dict) and "key" in t else t if isinstance(t, str) else ""

    def small(self, v):
        if isinstance(v, dict):
            if "key" in v: return "#" + v["key"]
            return {a: self.small(b) for a, b in v.items()}
        if isinstance(v, list): return [self.small(x) for x in v]
        return leaf(v) if isinstance(v, str) and v.startswith(("/Game/", "/Engine/", "/Script/")) else v

    def slot(self, p):
        o = {}
        if "LayoutData" in p:
            d = p["LayoutData"]; f = d.get("Offsets") or {}; a = d.get("Anchors") or {}; al = d.get("Alignment") or {}
            o["c"] = [r(f.get(q)) for q in ("Left", "Top", "Right", "Bottom")]; o["an"] = [r((a.get(q) or {}).get(z)) for q in ("Minimum", "Maximum") for z in "XY"]; o["al"] = [r(al.get("X")), r(al.get("Y"))]
        elif "bAutoSize" in p: o["c"] = [0, 0, 100, 30]; o["an"] = [0, 0, 0, 0]; o["al"] = [0, 0]
        if p.get("bAutoSize"): o["auto"] = 1
        if p.get("ZOrder"): o["z"] = p["ZOrder"]
        if p.get("Padding"): o["pad"] = [r(p["Padding"].get(q)) for q in ("Left", "Top", "Right", "Bottom")]
        for a, b in (("HorizontalAlignment", "ha"), ("VerticalAlignment", "va")):
            if p.get(a): o[b] = p[a].split("_")[-1][0]
        s = p.get("Size")
        if isinstance(s, dict) and s.get("SizeRule"): o["fill"] = r(s.get("Value", 1)) if s["SizeRule"].endswith("Fill") else 0
        for q in ("Row", "Column"):
            if p.get(q): o[q] = p[q]
        return o

    def node(self, k, i, slot):
        e = k.exports[i]; p = self.L.full(k, e); t = k.obj(e["cls"]).split(".")[-1].split("/")[-1].split("#")[0]; n = dict(n=e["name"], t=t)
        s = self.slot(slot) if slot else {}
        if s: n["s"] = s
        if p.get("Brush"): n["b"] = self.brush(p["Brush"], k)
        if p.get("Background"): n["b"] = self.brush(p["Background"], k)
        st = p.get("WidgetStyle")
        if isinstance(st, dict):
            for a, b in (("Normal", "b"), ("Hovered", "bh"), ("Pressed", "bp")):
                if st.get(a): n[b] = self.brush(st[a], k)
        if "Text" in p: n["x"] = self.text(p["Text"])
        f = p.get("Font")
        if f:
            n["f"] = leaf(f.get("FontObject")); n["fs"] = r(f.get("Size", 24)); n["ff"] = f.get("TypefaceFontName"); o = f.get("OutlineSettings") or {}
            if o.get("OutlineSize"): n["ol"] = [o["OutlineSize"], self.color(o.get("OutlineColor"))]
            if f.get("LetterSpacing"): n["ls"] = f["LetterSpacing"]
        for a, b in (("ColorAndOpacity", "col"), ("BrushColor", "bc"), ("BackgroundColor", "bc"), ("ContentColorAndOpacity", "cc")):
            c = self.color(p.get(a))
            if c: n[b] = c
        if p.get("Visibility"): n["v"] = p["Visibility"].split("::")[-1]
        x = p.get("RenderTransform")
        if isinstance(x, dict):
            a, b, h = x.get("Translation") or {}, x.get("Scale") or {"X": 1, "Y": 1}, x.get("Shear") or {}; n["rt"] = [r(a.get("X")), r(a.get("Y")), r(b.get("X")), r(b.get("Y")), r(x.get("Angle")), r(h.get("X")), r(h.get("Y"))]
        if "RenderTransformPivot" in p: a = p["RenderTransformPivot"] or {}; n["pv"] = [r(a.get("X")), r(a.get("Y"))]
        st = p.get("Button Style")
        if isinstance(st, dict):
            for a, b in (("Normal", "sb"), ("Hovered", "sbh"), ("Pressed", "sbp")):
                if st.get(a) and st[a].get("ResourceObject"): n[b] = self.brush(st[a], k)
        q = {a: self.small(b) for a, b in p.items() if a not in SKIP and a != "Button Style" and not (isinstance(b, list) and not b) and len(str(b)) < 900}
        if q: n["p"] = q
        ch = []
        for z in p.get("Slots") or []:
            if getattr(z, "idx", None) is None: continue
            sp = self.L.full(k, k.exports[z.idx]); c = sp.get("Content")
            if c is not None and getattr(c, "idx", None) is not None: ch.append(self.node(k, c.idx, sp))
        if ch: n["ch"] = ch
        return n

    def widget(self, name):
        k = self.w.pkg(name)
        for i, e in enumerate(k.exports):
            if e["name"] == "WidgetTree" and k.obj(e["cls"]).endswith(".WidgetTree"):
                r_ = self.L.full(k, e).get("RootWidget")
                if r_ is None or r_.idx is None: return None
                n = self.node(k, r_.idx, None)
                cdo = [x for x in k.exports if x["name"].startswith("Default__")]
                st = self.L.full(k, cdo[0]).get("Button Style") if cdo else None
                if isinstance(st, dict):
                    for a, b in (("Normal", "sb"), ("Hovered", "sbh"), ("Pressed", "sbp")):
                        if st.get(a) and st[a].get("ResourceObject"): n[b] = self.brush(st[a], k)
                if cdo: n["cdo"] = {a: self.small(b) for a, b in self.L.full(k, cdo[0]).items() if a not in SKIP and len(str(b)) < 900 and b not in ([], None)}
                return n
