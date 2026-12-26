# SPDX-License-Identifier: GPL-3.0-only
"""Asmoretto: turns the folder of the game you own (Windows) into one installable Android app (APK, arm64-v8a).

usage:  port_to_apk.py [game folder] [-o result.apk] [--home folder] [--keep]

--home: where signing.key is kept (and made when there is none); without it, next to this file.

The game folder is only read, never changed. Files locked with encryption are refused, not opened.

You must own the game. The finished app holds its files, so it is for you alone: do not share or publish it.
Tested with one version of the game only: Steam build 27430232."""
import hashlib, io, json, os, shutil, struct, sys, tempfile, threading, time, zipfile, _thread

HERE = os.path.dirname(os.path.abspath(__file__))
TOOLS, PHONE = os.path.join(HERE, "tools"), os.path.join(HERE, "runtime", "phone")
sys.dont_write_bytecode = True
sys.path[:0] = [TOOLS, os.path.join(TOOLS, "pylib")]
STORED = (".mp4", ".bka", ".tx", ".png", ".ttf")      # already compressed; videos must be stored uncompressed to be playable from inside the APK

HOME = HERE        # folder of signing.key and app-id.txt
WINDOW = False     # started by Asmoretto.exe: print the progress, and stop when stdin is closed

def say(*a): print(*a, flush=True)
def far(percent):
    if WINDOW: say("@", round(percent))
def packing(text):
    """Prints the packer's messages; its percentages become progress of the window."""
    if text.strip().endswith("%"):
        if WINDOW: far(12 + 0.38 * int(text.strip()[:-1])); return
    say(text)
def listen():
    """Stops the program when Asmoretto.exe closes stdin. Polls the pipe, because a blocking read would lock stdin and freeze libraries that check it while loading."""
    import ctypes, msvcrt
    pipe = ctypes.c_void_p(msvcrt.get_osfhandle(0)); peek = ctypes.WinDLL("kernel32").PeekNamedPipe
    while peek(pipe, None, 0, None, None, None): time.sleep(0.2)
    _thread.interrupt_main()
def stop(text): say("\nSTOPPED: " + text); raise SystemExit(1)

def icon(exe):
    """The icon of the game's .exe as a 192 x 192 PNG."""
    import pefile
    from PIL import Image
    pe = pefile.PE(exe, fast_load=True); pe.parse_data_directories([pefile.DIRECTORY_ENTRY["IMAGE_DIRECTORY_ENTRY_RESOURCE"]])
    got = {}
    for t in pe.DIRECTORY_ENTRY_RESOURCE.entries:
        if t.id not in (3, 14): continue
        for e in t.directory.entries:
            d = e.directory.entries[0].data.struct; got.setdefault(t.id, {})[e.id if e.id is not None else str(e.name)] = pe.get_data(d.OffsetToData, d.Size)
    for g in got.get(14, {}).values():
        n = struct.unpack_from("<H", g, 4)[0]; rows, body = [], b""
        for i in range(n):
            r = g[6 + 14 * i:20 + 14 * i]; b = got[3][struct.unpack_from("<H", r, 12)[0]]
            rows.append(r[:8] + struct.pack("<II", len(b), 6 + 16 * n + len(body))); body += b
        im = Image.open(io.BytesIO(struct.pack("<HHH", 0, 1, n) + b"".join(rows) + body)).convert("RGBA").resize((192, 192), Image.LANCZOS)
        o = io.BytesIO(); im.save(o, "PNG"); return o.getvalue()

def own_id(manifest):
    """Applies the optional app-id.txt: another Android package name, to update an app installed under that name.
    It must be as long as the default one, because it is replaced in place in the binary manifest."""
    usual, f = "local.asmoretto", os.path.join(HOME, "app-id.txt")
    if not os.path.exists(f): return manifest
    new = open(f).read().strip()
    if len(new) != len(usual) or not all(c.isascii() and (c.isalnum() or c in "._") for c in new): stop(f"the name in app-id.txt must have exactly {len(usual)} letters, digits or dots")
    for enc, size in (("utf-16-le", "<H"), ("utf-8", "<BB")):
        n = (len(usual),) * (len(size) - 1); a = struct.pack(size, *n) + usual.encode(enc) + "\0".encode(enc)
        if manifest.count(a) == 1: return manifest.replace(a, struct.pack(size, *n) + new.encode(enc) + "\0".encode(enc))
    stop("the name in app-id.txt could not be put into the app")

def checksum(path):
    """Writes the APK's SHA-256 next to it, in the format of sha256sum -c."""
    h = hashlib.sha256()
    with open(path, "rb") as f:
        while b := f.read(1 << 20): h.update(b)
    with open(path + ".sha256", "w", newline="\n") as f: f.write(f"{h.hexdigest()}  {os.path.basename(path)}\n")
    return h.hexdigest()

def check(path, names):
    """Checks the APK: all files present, videos uncompressed, libraries aligned to 16 KB pages."""
    with zipfile.ZipFile(path) as z:
        have = {i.filename: i for i in z.infolist()}
        lost = [n for n in names if n not in have]
        if lost: stop(f"the finished app misses {len(lost)} files, for example {lost[0]}")
        for i in have.values():
            if i.filename.endswith(".mp4") and i.compress_type: stop("a film was stored the wrong way")
            if i.filename.endswith((".so", "resources.arsc")):
                z.fp.seek(i.header_offset + 26); a, b = struct.unpack("<HH", z.fp.read(4)); at = i.header_offset + 30 + a + b
                if i.compress_type or at % (16384 if i.filename.endswith(".so") else 4): stop("the player was stored the wrong way")
        bad = z.testzip()
        if bad: stop("a file in the finished app is damaged: " + bad)

def main(argv):
    global HOME, WINDOW
    if "--home" in argv: i = argv.index("--home"); HOME = os.path.abspath(argv[i + 1]); del argv[i:i + 2]
    if "--window" in argv: argv.remove("--window"); WINDOW = True; threading.Thread(target=listen, daemon=True).start()
    out = None; keep = "--keep" in argv; argv = [a for a in argv if a != "--keep"]
    if "-o" in argv: i = argv.index("-o"); out = argv[i + 1] if i + 1 < len(argv) else None; del argv[i:i + 2]
    if argv and argv[0] in ("-h", "--help"): say(__doc__); return
    say("Asmoretto - Windows game folder to Android app\n")
    src = argv[0] if argv else input("Drag the game's folder into this window (or type where it is), then press Enter:\n> ")
    src = src.strip().strip(chr(34)).strip(chr(39)).strip()
    if not src: stop("no folder was given")
    src = os.path.abspath(src)
    if not os.path.isdir(src): stop(f"there is no folder at {src}")
    for f in ("AndroidManifest.xml", "resources.arsc", "classes.dex", "libplayer.so"):
        if not os.path.exists(os.path.join(PHONE, f)): stop("part of this tool is missing (runtime/phone/" + f + "). Take the full zip from the project's release page, or build it with android/build/build_phone_part.sh.")
    try: import numpy, texture2ddecoder, ooz, capstone  # noqa: F401
    except ImportError as e: stop(f"this Python cannot load the tool's helpers ({e}). Start it with \"Port to APK.bat\", which gets them, or run: pip install -r requirements.txt")
    import uearc, mappings, pack, apk, uprops
    t0 = time.time()
    say("1/5  Looking for the game")
    exe = uearc.locate(src)
    if not exe: stop("this folder does not hold the game Asmoretto works for. Choose the folder the game is installed in.")
    say("     found", exe)
    out = os.path.abspath(out or os.path.join(HERE, "out", "Asmoretto.apk"))
    if not out.lower().endswith(".apk"): out += ".apk"
    if os.path.normcase(out).startswith(os.path.normcase(src) + os.sep): stop("please choose a place outside the game's folder for the result")
    os.makedirs(os.path.dirname(out), exist_ok=True)
    if shutil.disk_usage(os.path.dirname(out)).free < 2_500_000_000: stop("about 2.5 GB of free space is needed on the drive of " + out)
    a = p = None; tmp = tempfile.mkdtemp(prefix="_asmoretto_", dir=os.path.dirname(out))
    try:
        say("2/5  Reading how the game stores its files")
        m = os.path.join(tmp, "map.json"); mappings.main(exe, m)
        say("3/5  Unpacking pictures, sounds, rooms, texts and story")
        far(11); data = os.path.join(tmp, "data"); p = pack.Packer(uprops.open_world(m), data, packing); p.run()
        far(52); say("     Copying films and letters"); p.media()
        far(55); say("4/5  Building the app")
        part = out + ".part"; a = apk.Apk(part); names = []
        def add(name, d, **k): a.add(name, d, **k); names.append(name)
        rt = lambda f: open(os.path.join(PHONE, f), "rb").read()
        add("AndroidManifest.xml", own_id(rt("AndroidManifest.xml")), compress=True)
        add("resources.arsc", rt("resources.arsc"))
        try: pic = icon(exe)
        except Exception: pic = None
        add("res/mipmap/icon.png", pic or rt("icon.png"))
        add("classes.dex", rt("classes.dex"), compress=True)
        add("lib/arm64-v8a/libplayer.so", rt("libplayer.so"), align=16384)
        total = sum(os.path.getsize(os.path.join(r, f)) for r, _, q in os.walk(data) for f in q) or 1; done = shown = 0
        for root, _, files in sorted(os.walk(data)):
            for f in sorted(files):
                q = os.path.join(root, f); n = "assets/" + os.path.relpath(q, data).replace(os.sep, "/")
                if f.endswith(STORED): add(n, q)
                else: add(n, open(q, "rb").read(), compress=True)
                done += os.path.getsize(q)
                if done * 100 // total > shown: shown = done * 100 // total; far(55 + 0.2 * shown)
        key = os.path.join(HOME, "signing.key")
        if not os.path.exists(key): say("     Making a new signing key:", key)
        say("     Signing"); a.finish(apk.load_key(key))
        far(86); say("5/5  Checking the result"); check(part, names); far(95)
        os.replace(part, out)
        if keep:
            shutil.copytree(data, os.path.join(HERE, "data"), dirs_exist_ok=True); json.dump(p.used, open(os.path.join(HERE, "data", "used.json"), "w"))
    finally:
        # when cancelled, worker threads may still be writing: wait for them before deleting the folder
        if p: p.pool.shutdown(cancel_futures=True)
        for _ in range(20):
            shutil.rmtree(tmp, ignore_errors=True)
            if not os.path.exists(tmp): break
            time.sleep(0.25)
        if a: a.f.close()
        if os.path.exists(out + ".part"): os.remove(out + ".part")
    say(f"\nDONE in {time.time() - t0:.0f} s:  {out}  ({os.path.getsize(out) / 1e6:.0f} MB)")
    say("SHA-256: " + checksum(out))
    say("Copy this file to an Android phone or tablet (Android 9 or newer, arm64-v8a) and open it there to install it.")
    say("Keep it for yourself: it holds files of the game. You must own the game, and must not share this app.")

if __name__ == "__main__":
    try: main(sys.argv[1:])
    except (KeyboardInterrupt, EOFError): say("\nStopped.")
    except SystemExit as e:
        if isinstance(e.code, str): say("\nSTOPPED: " + e.code); raise SystemExit(1)
        raise
