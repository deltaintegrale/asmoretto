# SPDX-License-Identifier: GPL-3.0-only
import sys, os
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
"""Extracts the plain files (videos, fonts) from the game's .pak.  usage: pak_out.py game_folder out_folder"""
import uearc
if not uearc.locate(sys.argv[1]): raise SystemExit("game not found")
p = uearc.main_pak(); out = sys.argv[2]
for k in p.files:
    if not k.startswith(uearc.NAME): continue
    if not k.lower().endswith((".mp4", ".ufont", ".ini", ".png", ".uproject")): continue
    d = os.path.join(out, k.split("/", 1)[1]); os.makedirs(os.path.dirname(d), exist_ok=True)
    open(d, "wb").write(p.get(k))
