# SPDX-License-Identifier: GPL-3.0-only
"""List the names inside an (unencrypted) Unreal IoStore .utoc.  usage: utoc_list.py in.utoc out.tsv"""
import struct, sys, collections

def main(src, out):
    d = open(src, "rb").read()
    assert d[:16] == b"-==--==--==--==-", "not a utoc"
    ver = d[16]
    (hdr, entries, blocks, block_size, nmeth, methlen, blksz, dirsize, parts) = struct.unpack_from("<9I", d, 20)
    container_id, = struct.unpack_from("<Q", d, 56)
    guid = d[64:80]
    flags = d[80]
    seeds, = struct.unpack_from("<I", d, 84)
    part_size, = struct.unpack_from("<Q", d, 88)
    nohash, = struct.unpack_from("<I", d, 96)
    print("ver", ver, "hdr", hdr, "entries", entries, "blocks", blocks, "blk", block_size, "blksz", blksz,
          "dir", dirsize, "flags", flags, "guid0", guid == bytes(16), "seeds", seeds, nohash)
    p = hdr
    ids = [d[p + i * 12:p + i * 12 + 12] for i in range(entries)]; p += entries * 12
    offs = []
    for i in range(entries):
        b = d[p + i * 10:p + i * 10 + 10]
        offs.append((int.from_bytes(b[:5], "big"), int.from_bytes(b[5:], "big")))
    p += entries * 10 + seeds * 4 + nohash * 4
    blk_at = p
    p += blocks * 12 + nmeth * methlen
    if flags & 4:
        raise SystemExit("signed container; not handled")
    q = p
    def fstr(q):
        n, = struct.unpack_from("<i", d, q); q += 4
        if n >= 0:
            return d[q:q + n].rstrip(b"\0").decode("utf-8"), q + n
        n = -n
        return d[q:q + 2 * n].decode("utf-16le").rstrip("\0"), q + 2 * n
    mount, q = fstr(q)
    nd, = struct.unpack_from("<I", d, q); q += 4
    dirs = [struct.unpack_from("<4I", d, q + 16 * i) for i in range(nd)]; q += 16 * nd
    nf, = struct.unpack_from("<I", d, q); q += 4
    files = [struct.unpack_from("<3I", d, q + 12 * i) for i in range(nf)]; q += 12 * nf
    ns, = struct.unpack_from("<I", d, q); q += 4
    strs = []
    for _ in range(ns):
        s, q = fstr(q); strs.append(s)
    N = 0xFFFFFFFF
    rows = []
    stack = [(0, "")]
    while stack:
        di, base = stack.pop()
        while di != N:
            name, child, sib, ff = dirs[di]
            path = base + (strs[name] + "/" if name != N else "")
            f = ff
            while f != N:
                fn, nx, toc = files[f]
                rows.append((path + strs[fn], offs[toc][1], toc, ids[toc].hex()))
                f = nx
            if child != N:
                stack.append((child, path))
            di = sib
    rows.sort()
    with open(out, "w", encoding="utf-8") as fh:
        for r in rows:
            fh.write("\t".join(map(str, r)) + "\n")
    cnt = collections.Counter(); sz = collections.Counter()
    for r in rows:
        k = "/".join(r[0].split("/")[:5]) if r[0].count("/") >= 5 else r[0].rsplit("/", 1)[0]
        cnt[k] += 1; sz[k] += r[1]
    for k in sorted(cnt):
        print(f"{cnt[k]:5} {sz[k] / 1e6:9.2f}MB  {k}")

main(sys.argv[1], sys.argv[2])
