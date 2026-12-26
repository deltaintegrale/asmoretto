# SPDX-License-Identifier: GPL-3.0-only
"""Turns the game's compiled story scripts into plain nested lists of commands."""
def short(cls):
    n = cls.split(".")[-1].split("/")[-1].split("#")[0]
    for a in ("BCS_ChobiCommand_", "CBS_Command_", "BP_ChobiCommand_", "BCS_ChobiCondition_", "CBS_Condition_"): n = n.replace(a, "")
    return n[:-2] if n.endswith("_C") else n

def leaf(p):
    """/Game/A/B.B -> B"""
    return p.split("/")[-1].split(".")[-1].split("#")[0] if p else None

def script(w, L, name):
    k = w.pkg(name)
    def obj(i): return dict({"c": short(k.obj(k.exports[i]["cls"]))}, **{a: val(b) for a, b in L.full(k, k.exports[i]).items() if a not in ("bIsEnabled",)})
    def val(v):
        if getattr(v, "idx", None) is not None: return obj(v.idx)
        if isinstance(v, str): return leaf(v) if v.startswith(("/Game/", "/Engine/", "/Script/")) else v
        if isinstance(v, list): return [x for x in map(val, v) if not (isinstance(x, dict) and x.get("c") in ("Comment", "Log"))]
        if isinstance(v, dict):
            if "_struct" in v:
                x = v["v"] or {}; return val(x.get("Path") or x.get("Tag") or x.get("Name") or x) if v["_struct"] else None
            if "table" in v: return "#" + v["key"]
            return {a: val(b) for a, b in v.items()}
        return v
    for i, e in enumerate(k.exports):
        if k.obj(e["cls"]).endswith("CBS_ScriptAsset"): return obj(i)["Commands"]
