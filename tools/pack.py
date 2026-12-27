# SPDX-License-Identifier: GPL-3.0-only
"""Turns the game's archives into the plain data folder the player reads.  usage: pack.py game_folder map.json out_folder"""
import collections, sys, os, json, re, struct, zlib
from concurrent.futures import ThreadPoolExecutor
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__))); sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "pylib"))
import numpy as np
import uearc, chobi, umesh, utex, umg
from scene import Levels

FMT = {"PF_DXT1": 1, "PF_DXT5": 3, "PF_BC5": 5, "PF_BC7": 7, "PF_B8G8R8A8": 8, "PF_G8": 9, "PF_BC4": 4}
UNUSED = re.compile(r"(_N|_n|_ORM|_Normal|_normal|_Normal_DirectX|_Normal_OpenGL|_AO|_Mixed_AO|_Roughness|_Metallic|_OcclusionRoughnessMetallic)$")
DATA = {"BCS_FamAnimationDataAsset", "BCS_SoulDataAsset", "BCS_SkillItemDataAsset", "BCS_FamSkillItemDataAsset", "BCS_InteractPointDataAsset", "BCS_DrinkDataAsset",
        "BCS_GameLevelDataAsset", "BCS_DrinkDeckTemplateDataAsset", "BCS_KeyItemDataAsset", "BCS_LevelLookDataAsset", "BCS_StaffRollDataAsset", "BCS_MainGameRuleDataAsset",
        "BCS_TipsDataAsset", "BCS_NegaPulseDataAsset", "BCS_SkillItemDeckDataAsset", "BCS_FamMouthDataAsset", "CurveFloat", "CurveVector"}
LANGS = ["ja", "en", "zh-hans", "zh-hant", "ko", "fr", "de", "pl", "ru", "pt-br", "es", "es-419", "it", "tr", "th"]

def clean(v):
    if isinstance(v, str): return chobi.leaf(v) if v.startswith(("/Game/", "/Engine/", "/Script/")) else v
    if isinstance(v, (list, tuple)): return [clean(x) for x in v]
    if isinstance(v, dict):
        if "_struct" in v:
            x = v["v"] or {}; x = clean(x)
            if isinstance(x, dict): x["_t"] = (v["_struct"] or "").split(".")[-1]
            return x
        if "table" in v: return "#" + v["key"]
        return {k: clean(x) for k, x in v.items()}
    if isinstance(v, bytes): return None
    return v

class Names:
    """Replaces the game's own words in file and script names with the neutral ones used by the player.
    Displayed texts are not changed."""
    NEW = ("Sotto", "Aurea", "Dram", "Knack")
    def __init__(self, where, home):
        self.to = {}
        for a, b in zip(uearc.NAME.split("_"), self.NEW): self.to[a.upper()] = b.upper(); self.to[a.title()] = b
        a = home.strip("/"); self.to[a.upper()] = "TAVERN"; self.to[a.title()] = "Tavern"
        host = {m[1] for m in (re.fullmatch(r"Seal([A-Z][a-z]+)", n.split("/")[-1]) for n in where) if m}
        if len(host) != 1: raise SystemExit("this version of the game is not known")
        a = host.pop(); self.to[a] = "Hostess"; self.to[a.upper()] = "HOSTESS"
        self.re = re.compile("|".join(sorted(self.to, key=len, reverse=True)))
    def sub(self, s): return self.re.sub(lambda m: self.to[m[0]], s)
    def json(self, s, keys_only=False):
        def one(m): return self.sub(m[0]) if m[2] or not keys_only and not re.search(r"[\s\\]", m[1]) else m[0]
        return re.sub(r'"((?:[^"\\]|\\.)*)"(\s*:)?', one, s)

class Packer:
    def __init__(self, w, out, say=print):
        # the main content folder is the one with the most files
        tops = collections.Counter(n.split("/")[2] for n in w.where if n.startswith("/Game/") and n.count("/") > 2)
        self.home = "/" + tops.most_common(1)[0][0] + "/"; self.names = Names(w.where, self.home)
        self.w = w; self.L = Levels(w); self.out = out; self.say = say; self.used = []; self.meshes = {}; self.mats = {}; self.bin = bytearray(); self.pool = ThreadPoolExecutor(max(2, (os.cpu_count() or 4) - 2)); self.jobs = []

    def write(self, name, b):
        name = self.names.sub(name)
        if name.endswith(".json"): b = self.names.json(b.decode(), keys_only=name.startswith("text/")).encode()
        p = os.path.join(self.out, name); os.makedirs(os.path.dirname(p), exist_ok=True)
        with open(p, "wb") as f: f.write(b)

    def cls(self, n):
        k = self.w.pkg(n); b = n.split("/")[-1]
        for e in k.exports if k else []:
            if e["name"] in (b, b + "_C"): return k.obj(e["cls"]).split(".")[-1], k, e
        return None, k, None

    def run(self):
        w = self.w; names = [n for n in w.where if self.home in n]; db = dict(assets={}, flips={}, sprites={}, scripts={}, fonts={}, sounds={}, tables={}, cues={})
        screens = {}; ui = umg.UI(w, self.L, lambda ref, k: (self.material(ref, k), list(self.mats.values())[self.mats[ref]["i"]])[1]); texts = [dict() for _ in LANGS]; maps = []; nt = ns = 0
        for i, n in enumerate(names):
            c, k, e = self.cls(n); b = n.split("/")[-1]
            if "/Maps/" in n and "/LV_" in n and "BuiltData" not in n:
                maps.append(n); continue
            if i % 400 == 0: self.say(f"   {i * 100 // len(names)}%")
            if c in ("Texture2D", "Texture2DArray"):
                if not UNUSED.search(b) or "/UI/" in n: nt += self.texture(n, b, c)
            elif c == "SoundWave": ns += self.sound(n, b, k, e, db)
            elif c == "SoundCue":
                db["cues"][b] = [chobi.leaf(self.L.full(k, x).get("SoundWaveAssetPtr") or "") for x in sorted(k.exports, key=lambda x: (len(x["name"]), x["name"])) if k.obj(x["cls"]).endswith("SoundNodeWavePlayer")]
            elif c == "Font": db["fonts"][b] = clean(self.L.full(k, e).get("CompositeFont"))
            elif b.startswith("WB_"):
                t = ui.widget(n)
                if t: screens[b] = t
            elif c == "PaperSprite":
                p = self.L.full(k, e); v = p.get("BakedRenderData") or []
                if not v or not p.get("BakedSourceTexture"): continue
                if isinstance(v[0], dict): v = [[q["X"], q["Y"], q["Z"], q["W"]] for q in v]
                a = np.array(v, "f8"); lo, hi = a[:, :2].min(0), a[:, :2].max(0); i0 = (a[:, 0] - a[:, 1]).argmin(); i1 = (a[:, 0] - a[:, 1]).argmax()  # top-left, bottom-right
                db["sprites"][b] = [chobi.leaf(p["BakedSourceTexture"])] + [round(float(x), 5) for x in (lo[0], hi[1], hi[0], lo[1], a[i0, 2], a[i0, 3], a[i1, 2], a[i1, 3])]
            elif c == "PaperFlipbook":
                p = self.L.full(k, e); db["flips"][b] = dict(fps=p.get("FramesPerSecond", 15), frames=[[chobi.leaf(f.get("Sprite")), f.get("FrameRun", 1)] for f in p.get("KeyFrames", [])])
            elif c == "CBS_ScriptAsset": db["scripts"][b] = chobi.script(w, self.L, n)
            elif c == "LocalizeTextData":
                for r in self.L.full(k, e)["LocalizeTexts"]:
                    for j, s in enumerate(r["Texts"][:len(LANGS)]): texts[j][r["Key"]] = s
            elif c == "DataTable": db["tables"][b] = clean(self.table(k, e))
            elif c in DATA or c and c.endswith("CutInDataAsset"):
                a = clean(self.L.full(k, e))
                objs = {x["name"]: dict(clean(self.L.full(k, x)), _t=chobi.short(k.obj(x["cls"]))) for x in k.exports if x is not e}
                if objs: a["_objs"] = objs
                db["assets"][b] = a
            elif c == "ChooserTable" and b == "CT_MovieSource_Fam_V3": db["anims"] = self.chooser(k)
        for j in self.jobs: j.result()
        self.say(f"   {nt} pictures, {ns} sounds"); self.write("db.json", json.dumps(db, ensure_ascii=False, separators=(",", ":")).encode())
        self.write("ui.json", json.dumps(screens, ensure_ascii=False, separators=(",", ":"), default=str).encode())
        for l, t in zip(LANGS, texts): self.write(f"text/{l}.json", json.dumps(t, ensure_ascii=False, separators=(",", ":")).encode())
        self.room(maps)

    def table(self, k, e):
        v, r = self.w.export(k, e); out = {}; from uprops import Ctx
        c = Ctx(self.w, k); st = v.get("RowStruct"); n = r.i32()
        for _ in range(n): key = c.name(r); out[key] = c.props(st.split(".")[-1] if st.startswith("/Script") else st, r)
        return out

    def chooser(self, k):
        out = {}
        for e in k.exports:
            p = self.L.full(k, e)
            if "CookedResults" not in p: continue
            res = [clean(x) for x in p["CookedResults"]]; rows = [dict(r=(x.get("Asset") or x.get("Chooser") or "").replace("export:", "")) for x in res]
            for q in p.get("ColumnsStructs", []):
                v = q["v"] or {}; bind = re.findall(r"'PropertyBindingChain': \['(\w+)'", str(v.get("InputValue"))); key = bind[0] if bind else "tag"
                if "OutputFloat" in q["_struct"]: key = "phase"
                for a, x in zip(rows, v.get("RowValues") or v.get("RowValuesWithAny") or []): a[key] = clean(x)
            out[e["name"]] = rows
        return out

    # pictures and sounds ------------------------------------------------------------------------
    def texture(self, n, b, c):
        w = self.w; layers = 1
        if c == "Texture2DArray":
            k = w.pkg(n); e = [e for e in k.exports if k.obj(e["cls"]).endswith("Texture2DArray")][0]; d = k.data(e); p = d.find(b"PF_")
            if p < 0: return 0
            end = d.index(b"\0", p); f = d[p:end].decode()
            if f not in FMT: return 0
            W, H, layers = struct.unpack_from("<iii", d, p - 16); layers &= 0xFFFF
            sz = utex.mipsize(f, W, H) * layers; x = d[end + 13:end + 13 + sz]
            m = [self.L.full(k, q) for q in k.exports if k.obj(q["cls"]).endswith("FrameMap")]
            if m: self.write(f"tex/{b}.frames.json", json.dumps(clean(m[0])).encode())
        else:
            t = utex.raw(w, n)
            if not t: return 0
            f, W, H, x = t
        if f not in FMT or W < 2: return 0
        self.jobs.append(self.pool.submit(lambda: self.write(f"tex/{b}.tx", struct.pack("<2sBBHHI", b"TZ", FMT[f], layers, W, H, len(x)) + zlib.compress(x, 6))))
        while len(self.jobs) > 40: self.jobs.pop(0).result()
        self.used.append((n, "picture")); return 1

    def sound(self, n, b, k, e, db):
        d = k.data(e); p = d.find(b"ABEU"); u = self.w.where[n].rsplit(".", 1)[0] + ".ubulk"
        if p < 0: return 0
        ch, rate, samples = struct.unpack_from("<BxxII", d, p + 5)
        x = self.w.io.get(u) if u in self.w.io.files else d[d.find(b"SEEK"):]
        v = self.L.full(k, e); g = chobi.leaf(v.get("SoundClassObject") or "") or ""
        db["sounds"][b] = [{"SC_Voice": 1, "SC_BGM": 2}.get(g, 0), round(samples / rate, 3), int(bool(v.get("bLooping")))]
        self.write(f"snd/{b}.bka", struct.pack("<4sBBHII", b"BKA1", ch, int(bool(v.get("bLooping"))), 0, rate, samples) + x); self.used.append((n, "sound")); return 1

    # the 3D room -----------------------------------------------------------------------------------
    def mesh(self, ref):
        if ref in self.meshes: return self.meshes[ref]
        k, e = self.w.find(ref, None); m = umesh.lod0(k.data(e)) if e else None
        if not m: self.meshes[ref] = None; return None
        v = np.concatenate([m["pos"], m["nrm"], m["uv"]], 1).astype("<f4"); o = len(self.bin); self.bin += v.tobytes(); q = len(self.bin); self.bin += m["idx"].astype("<u4").tobytes()
        self.meshes[ref] = r = dict(i=sum(1 for x in self.meshes.values() if x), name=chobi.leaf(k.name), vo=o, vn=len(v), io=q, parts=[list(map(int, s)) for s in m["sections"]],
                                    mats=[x.get("MaterialInterface") for x in self.w.export(k, e)[0].get("StaticMaterials", [])]); self.used.append((k.name, "3D object")); return r

    def material(self, ref, k0):
        if not ref: return -1
        key = ref if getattr(ref, "idx", None) is None else (k0.name, ref.idx)
        if key in self.mats: return self.mats[key]["i"]
        P = {}; chain = []; r, k = ref, k0; blend = shade = None; two = False
        while r and len(chain) < 8:
            q, e = (k, k.exports[r.idx]) if getattr(r, "idx", None) is not None else self.w.find(r, k)
            if not e: break
            p = self.L.w.export(q, e)[0]; chain.append(e["name"])
            for g in ("ScalarParameterValues", "VectorParameterValues", "TextureParameterValues"):
                for x in p.get(g, []): P.setdefault(x["ParameterInfo"]["Name"], x["ParameterValue"])
            o = p.get("BasePropertyOverrides") or {}; blend = blend or o.get("BlendMode"); shade = shade or o.get("ShadingModel"); two = two or bool(o.get("TwoSided"))
            if not p.get("Parent"):
                blend = blend or p.get("BlendMode"); shade = shade or p.get("ShadingModel"); two = two or bool(p.get("TwoSided"))
                ts = list(q.packages)
                if not any(isinstance(x, str) for x in P.values()):
                    ts = [t for t in ts if not UNUSED.search(chobi.leaf(t) or "")]; ts.sort(key=lambda t: "olor" not in t)
                    ts = [t for t in ts if self.cls(t)[0] == "Texture2D"]
                    if ts: P["Color Map"] = ts[0]
            r, k = p.get("Parent"), q
        tex = next((P[x] for x in ("Base Texture", "Color Map", "BaseColor", "Texture", "Texture00", "MainTexture", "Base_Color") if isinstance(P.get(x), str)), None) or next((v for x, v in P.items() if isinstance(v, str) and self.home in v and not UNUSED.search(chobi.leaf(v) or "")), None)
        tint = next((P[x] for x in ("Base Color Tint", "Color Map Tint", "Color", "Base Color", "Param") if isinstance(P.get(x), dict)), None)
        if tex is None and "Color" in P and isinstance(P["Color"], dict): tint = P["Color"]
        self.mats[key] = m = dict(i=len(self.mats), name=chain[0] if chain else None, base=chain[-1] if chain else None, tex=chobi.leaf(tex), tint=[tint[c] for c in "RGBA"] if tint else [1, 1, 1, 1],
                                  blend=(blend or "").replace("BLEND_", ""), unlit="Unlit" in (shade or ""), two=two, p={a: clean(b) for a, b in P.items() if isinstance(b, (int, float, dict))})
        return m["i"]

    def room(self, maps):
        lv = {}
        for n in maps:
            k = self.w.pkg(n); items = []; lights = []; actors = {}
            for x in self.L.components(n):
                p = x["p"]; M = [round(float(v), 4) for v in x["m"][:, :3].reshape(-1)]; c = x["cls"]; base = dict(n=x["name"], a=x["actor"], c=x["acls"], m=M)
                if x["actor"] and x["actor"] not in actors:
                    actors[x["actor"]] = dict(c=x["acls"], p={a: b for a, b in clean(x["aprops"]).items() if a not in ("RootComponent", "BlueprintCreatedComponents", "InstanceComponents", "ActorGuid", "OwnedComponents") and len(json.dumps(b, default=str)) < 4000})
                rc = x["aprops"].get("RootComponent")
                if rc is not None and getattr(rc, "idx", None) == x["i"]: actors[x["actor"]]["m"] = M
                if p.get("bHiddenInGame") or p.get("bVisible") is False: base["hide"] = 1
                if p.get("CastShadow") is False or p.get("bCastDynamicShadow") is False: base["ns"] = 1
                if c == "StaticMeshComponent" and p.get("StaticMesh"):
                    if p.get("bRenderInMainPass") is False: continue
                    ms = self.mesh(p["StaticMesh"])
                    if not ms: continue
                    ov = p.get("OverrideMaterials") or []; mats = [self.material(ov[i] if i < len(ov) and ov[i] else m, k) for i, m in enumerate(ms["mats"])]; items.append(dict(base, mesh=ms["i"], mats=mats))
                elif c == "PaperFlipbookComponent": items.append(dict(base, flip=chobi.leaf(p.get("SourceFlipbook")), tint=clean(p.get("SpriteColor"))))
                elif c == "PaperSpriteComponent": items.append(dict(base, sprite=chobi.leaf(p.get("SourceSprite")), tint=clean(p.get("SpriteColor"))))
                elif c in ("SpotLightComponent", "PointLightComponent", "DirectionalLightComponent", "SkyLightComponent"):
                    lights.append(dict(base, k=c[:4], p={a: clean(p[a]) for a in ("Intensity", "LightColor", "InnerConeAngle", "OuterConeAngle", "AttenuationRadius", "bUseInverseSquaredFalloff", "IntensityUnits", "bVisible", "CastShadows", "Temperature", "bUseTemperature") if a in p}))
                elif c == "CameraComponent": items.append(dict(base, cam=p.get("FieldOfView", 90)))
                elif c in ("BoxComponent", "ArrowComponent", "SceneComponent", "CapsuleComponent"): items.append(dict(base, box=clean(p.get("BoxExtent")), k=c[:-9]))
            lv[n.split("/")[-1]] = dict(items=items, lights=lights, actors=actors)
        ms = sorted((x for x in self.meshes.values() if x), key=lambda x: x["i"])
        for m in ms: m["mats"] = None
        self.write("room.json", json.dumps(dict(levels=lv, meshes=ms, mats=list(self.mats.values())), ensure_ascii=False, separators=(",", ":"), default=str).encode()); self.write("room.bin", bytes(self.bin))
        self.say(f"   {len(ms)} 3D objects, {sum(len(x['items']) for x in lv.values())} things placed in {len(lv)} parts of the bar")

    def media(self):
        pak = uearc.main_pak(); nm = 0; films = {}; other = {}
        # some films are referred to by a name that differs from the name of their file
        for n in self.w.where:
            if "/Movie/" not in n: continue
            c, k, e = self.cls(n); b = n.split("/")[-1]
            if c != "FileMediaSource" or b.endswith("_"): continue
            f = os.path.splitext(str(self.w.export(k, e)[0].get("FilePath") or "").split("/")[-1])[0]
            if f and f != b: other[f] = b
        for f in pak.files:
            if not f.startswith(uearc.NAME): continue
            b, x = os.path.splitext(f.split("/")[-1])
            if x == ".mp4": b = other.get(b, b); z = pak.get(f); films[b] = film_seconds(z); self.write(f"mov/{b}.mp4", z); self.used.append((f, "film")); nm += 1
            elif x == ".ufont": z = pak.get(f); self.write(f"font/{b}.ttf", z[4:4 + int.from_bytes(z[:4], "little")] if z[4:8] in (b"\0\1\0\0", b"OTTO", b"true") else z); self.used.append((f, "font"))
        with open(os.path.join(self.out, "names.json"), "w") as f: json.dump(self.names.to, f)
        self.write("films.json", json.dumps(films).encode()); self.say(f"   {nm} films")

def film_seconds(z):
    """Length of an MP4 film from its movie header."""
    i = z.find(b"mvhd") + 4
    if i < 4: return 3.0
    v = z[i]; a = i + 4 + (16 if v else 8); t = int.from_bytes(z[a:a + 4], "big"); n = int.from_bytes(z[a + 4:a + 4 + (8 if v else 4)], "big")
    return round(n / t, 3) if t else 3.0

if __name__ == "__main__":
    import time; t = time.time()
    if not uearc.locate(sys.argv[1]): raise SystemExit("game not found")
    from uprops import open_world
    p = Packer(open_world(sys.argv[2]), sys.argv[3]); p.run(); print(round(time.time() - t, 1), "s"); p.media(); print(round(time.time() - t, 1), "s")
    json.dump(p.used, open(os.path.join(sys.argv[3], "used.json"), "w"))
