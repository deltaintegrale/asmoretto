# SPDX-License-Identifier: GPL-3.0-only
"""Writes the readable form of the game's data assets.  usage: dump.py game_folder map.json outdir [path filter]"""
import sys, os, json, collections, traceback
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import uearc
from uprops import open_world
if not uearc.locate(sys.argv[1]): raise SystemExit("game not found")
w = open_world(sys.argv[2]); out = sys.argv[3]; flt = sys.argv[4] if len(sys.argv) > 4 else "/Game/"
err = collections.Counter(); ex = {}; ok = 0
SKIP = {"BlueprintGeneratedClass", "WidgetBlueprintGeneratedClass", "Function", "UserDefinedEnum", "UserDefinedStruct", "GameplayCamerasBlueprintGeneratedClass"}
for n in w.where:
    if flt not in n or n.startswith("/Engine"): continue
    k = w.pkg(n); res = []
    for e in k.exports:
        cls = k.obj(e["cls"]) or "?"; sc = cls.split(".")[-1]
        if sc in SKIP: continue
        rec = {"name": e["name"], "class": cls, "outer": k.obj(e["outer"])}
        try:
            v, r = w.export(k, e); rec["props"] = v; rest = len(r.b) - r.p
            if rest: rec["native"] = rest
            ok += 1
        except Exception as x:
            rec["error"] = str(x)[:300]; key = (sc, str(x)[:110]); err[key] += 1; ex.setdefault(key, n + ":" + e["name"])
        res.append(rec)
    p = os.path.join(out, n.strip("/") + ".json"); os.makedirs(os.path.dirname(p), exist_ok=True)
    json.dump(res, open(p, "w", encoding="utf-8"), ensure_ascii=False, indent=1)
print("ok", ok, "failed", sum(err.values()))
for k, c in err.most_common(45): print(c, k, ex[k])
