"""Render an EDDH SAT reference candidate with exported DCS diffuse bindings.

Use the ground-only satellite_preview at zoom 13, tiles -2711 244, count 6.
Requires params.npz from surface5_param_global.py for the same GermanyColdWar
build as the offsets below. This probe does not emulate the DCS shader.
"""
import argparse
from functools import lru_cache
import io
import mmap
from pathlib import Path
import re
import struct
import zipfile

import numpy as np
from PIL import Image

from surface5_material_bindings import bindings, texture_arrays


PAVEMENT = (185410638, 185410986, 185411334, 185411720)
MARKS = (185446694, 185446974)
MARKINGS = (185445285, 185445661, 185446037, 185446413, 185447349)
DESCRIPTOR = re.compile(rb"\x01\x00\x00\x00([\x01-\x28])\x00\x00\x00([A-Za-z][A-Za-z0-9]*)")


def block(data, payload, end):
    start = max(data.rfind(k, 0, end - 4) for k in (b"Runway", b"Land", b"NODEFINITIONS"))
    desc = {}
    for m in DESCRIPTOR.finditer(data, start, end):
        if len(m[2]) != m[1][0]:
            continue
        q = m.end()
        stride, size = struct.unpack_from("<H4xQ", data, q + 2)
        off = int.from_bytes(data[q + 16:q + 22], "little")
        desc[m[2]] = (stride, size, off)

    def stream(name, dtype, width):
        stride, size, off = desc[name]
        if stride != width * 4 or size % stride:
            raise ValueError(f"unexpected {name!r} layout")
        return np.frombuffer(data, dtype=dtype, count=size // 4, offset=payload + off).copy().reshape(-1, width)

    uvw = stream(b"parametricUVW", "<f4", 3)
    pos = uvw if end in PAVEMENT else stream(b"P", "<f4", 3)
    ids = stream(b"materialParamsIndex", "<u4", 1)[:, 0]
    return pos, uvw, ids, stream(b"TRI", "<u4", 3)


def draw(image, points, uv, pyramid, opaque, nearest):
    x, y = points.T
    left, top = np.maximum(np.floor(points.min(axis=0)).astype(int), 0)
    right, bottom = np.minimum(np.ceil(points.max(axis=0)).astype(int), image.shape[1::-1])
    if left >= right or top >= bottom:
        return
    denom = (x[1] - x[0]) * (y[2] - y[0]) - (y[1] - y[0]) * (x[2] - x[0])
    if abs(denom) < 1e-10:
        return
    yy, xx = np.ogrid[top:bottom, left:right]
    a = ((xx + .5 - x[0]) * (y[2] - y[0]) - (yy + .5 - y[0]) * (x[2] - x[0])) / denom
    b = ((x[1] - x[0]) * (yy + .5 - y[0]) - (y[1] - y[0]) * (xx + .5 - x[0])) / denom
    inside = (a >= 0) & (b >= 0) & (a + b <= 1)
    if not inside.any():
        return
    texcoords = uv[0] + a[inside, None] * (uv[1] - uv[0]) + b[inside, None] * (uv[2] - uv[0])
    h, w = pyramid[0].shape[:2]
    if nearest:
        u, v = (np.mod(texcoords, 1) * [w, h]).astype(int).T
        color = pyramid[0][v, u]
    else:
        # Derivatives of the interpolated UVs in texels per screen pixel.
        jac = np.linalg.solve(points[1:] - points[0], (uv[1:] - uv[0]) * [w, h])
        lod = np.clip(np.log2(max(1, np.linalg.norm(jac, axis=1).max())), 0, len(pyramid)-1)
        lo = int(lod)
        hi = min(lo + 1, len(pyramid)-1)
        color = sample(pyramid[lo], texcoords) * (1 - (lod-lo))
        color += sample(pyramid[hi], texcoords) * (lod-lo)
    alpha = 1 if opaque else color[:, 3:] / 255
    dst = image[top:bottom, left:right]
    dst[inside] = np.rint(dst[inside] * (1 - alpha) + color[:, :3] * alpha)


def sample(tex, uv):
    h, w = tex.shape[:2]
    xy = np.mod(uv, 1) * [w, h] - .5
    x, y = np.floor(xy).astype(int).T
    fx, fy = (xy - np.floor(xy)).T[:, :, None]
    a = tex[y % h, x % w] * (1-fx) + tex[y % h, (x+1) % w] * fx
    b = tex[(y+1) % h, x % w] * (1-fx) + tex[(y+1) % h, (x+1) % w] * fx
    return a * (1-fy) + b * fy


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("terrain", type=Path)
    p.add_argument("params", type=Path)
    p.add_argument("ground", type=Path)
    p.add_argument("output", type=Path)
    p.add_argument("--flip-v", action="store_true", help="test the opposite V convention")
    p.add_argument("--nearest", action="store_true", help="diagnostic: sample finest DDS without filtering")
    p.add_argument("--zoom", default=13, type=int)
    p.add_argument("--tx", default=-2711, type=int)
    p.add_argument("--ty", default=244, type=int)
    args = p.parse_args()
    with Image.open(args.ground) as ground:
        image = np.array(ground.convert("RGB"))
    with np.load(args.params) as params:
        matrices = params["M"].reshape(-1, 4, 4)
    with (args.terrain / "Surface/GermanyColdWar.surface5").open("rb") as f, \
            mmap.mmap(f.fileno(), 0, access=mmap.ACCESS_READ) as data:
        base = struct.unpack_from("<Q", data, 8)[0]
        blocks = {s: block(data, base, s) for s in PAVEMENT + MARKS + MARKINGS}
        used = set(np.concatenate([b[2] for b in blocks.values()]))
        material = {b[0]: b for b in bindings(data, 240237982, 277011430) if b[0] in used}
        arrays, _ = texture_arrays(data, 277011430)
    assert arrays[0][0] == "!fabric"
    fabric = arrays[0][1]
    names_drawn = set()
    mpp = 8192 / 2**args.zoom
    with zipfile.ZipFile(args.terrain / "vfsTextures/Fabric.zip") as archive:
        members = {n.lower(): n for n in archive.namelist()}

        @lru_cache(None)
        def load(name):
            n = members.get((name + ".dds").lower())
            if n is None:
                return None
            tex = Image.open(io.BytesIO(archive.read(n))).convert("RGBA")
            pyramid = [np.asarray(tex)]
            while max(tex.size) > 1 and not args.nearest:
                tex = tex.resize(tuple(max(1, s//2) for s in tex.size), Image.Resampling.BOX)
                pyramid.append(np.asarray(tex))
            return pyramid

        for s, (pos, uvw, ids, triangles) in blocks.items():
            screen = np.column_stack(((pos[:, 2] - 692224) / mpp - args.tx * 256,
                                      -(pos[:, 0] - 61440) / mpp - args.ty * 256))
            records = [material[i] for i in ids]
            # Diffuse channel: first !fabric binding, first texture manifold.
            diffuse = [next((t[2] for t in r[5] if t[:2] == (2, 0)), -1) for r in records]
            manifold = [r[6][0] if r[6] else 0 for r in records]
            uv = np.einsum("ni,nij->nj", np.column_stack((uvw, np.ones(len(uvw)))), matrices[manifold])[:, :2]
            if args.flip_v:
                uv[:, 1] *= -1
            for tri in triangles:
                if any(diffuse[i] != diffuse[tri[0]] for i in tri):
                    continue
                tex_id = diffuse[tri[0]]
                if not 0 <= tex_id < len(fabric):
                    continue
                name = fabric[tex_id]
                tex = load(name)
                if tex is not None:
                    names_drawn.add(name)
                    draw(image, screen[tri], uv[tri], tex, s in PAVEMENT, args.nearest)
    Image.fromarray(image).save(args.output)
    print("DDS candidates:", ", ".join(sorted(names_drawn)))


if __name__ == "__main__":
    main()
