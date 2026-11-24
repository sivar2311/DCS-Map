"""Show DCS surface5 road/rail mesh coverage over matching SAT preview tiles.

Orange and cyan show splatmap/road geometry; violet shows
SurfaceVaryHouseLod road/rail geometry. These are diagnostic colours. The input is
read-only. Pass the same zoom, tile origin and count as satellite_preview.
"""
import argparse
from collections import Counter
import mmap
from pathlib import Path
import re
import struct

import numpy as np
from PIL import Image, ImageDraw


CATEGORY = re.compile(rb"\x02\0\0\0([\x04-\x30])\0\0\0([A-Za-z]+[0-9]\.[0-9])([\x02-\x30])\0\0\0([A-Za-z_]+)")
FIELD = re.compile(rb"\x01\0\0\0([\x01-\x28])\0\0\0([A-Za-z][A-Za-z0-9]*)")
IDENTITY = struct.pack("<12f", 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0)
PBASE = b"\x01\x00\x00\x00\x05\x00\x00\x00Pbase"
TINT = {b"Road": (255, 155, 38, 180), b"Rail": (40, 225, 255, 210)}


def stream(data, base, field, stride, dtype, width):
    if field is None:
        return None
    size, off = field
    if not size or size % stride or base + off + size > len(data):
        return None
    return np.frombuffer(data, dtype=dtype, count=size//4, offset=base+off).copy().reshape(-1, width)


def render(data, image, zoom, tx, ty, draw_material=None):
    base = struct.unpack_from("<Q", data, 8)[0]
    mpp = 8192 / 2**zoom
    west, north = tx*256*mpp, -ty*256*mpp
    layer = Image.new("RGBA", image.size)
    draw = ImageDraw.Draw(layer)
    stats, rejected, observed = Counter(), Counter(), Counter()
    bindings_by_kind = {kind: Counter() for kind in TINT}
    seen = set()
    base_streams = {}
    prev = 0
    for cat in CATEGORY.finditer(data, 0, base):
        if len(cat[2]) != cat[1][0] or len(cat[4]) != cat[3][0]:
            continue
        start, prev = prev, cat.end()
        family, kind = cat[2], cat[4]
        if kind not in TINT:
            continue
        observed[family, kind] += 1
        if family not in (b"Splatmap5.1", b"Road5.1", b"SurfaceVaryHouseLod5.1"):
            continue
        q = cat.end()
        if q + 38 > base:
            continue
        mat = data.rfind(IDENTITY, 0, cat.start())
        while mat >= 0 and struct.unpack_from("<f", data, mat+60)[0] != 1:
            mat = data.rfind(IDENTITY, 0, mat)
        if mat < 0:
            continue
        wx, _, wz = struct.unpack_from("<3f", data, mat+48)
        x0, _, z0, x1, _, z1 = struct.unpack_from("<6f", data, q+14)
        if (wx+x0 >= north or wx+x1 <= north-image.height*mpp
                or wz+z0 >= west+image.width*mpp or wz+z1 <= west):
            continue
        fields = {}
        for f in FIELD.finditer(data, start, cat.start()):
            if len(f[2]) != f[1][0] or f.end()+22 > cat.start():
                continue
            fmt, stride, size = struct.unpack_from("<HH4xQ", data, f.end())
            if (f[2], fmt, stride) in ((b"baseIndex", 4, 4), (b"TRI", 6, 12), (b"parametricUVW", 2, 12),
                                       (b"materialParamsIndex", 4, 4)):
                off = int.from_bytes(data[f.end()+16:f.end()+22], "little")
                fields[f[2]] = size, off
        if mat not in base_streams:
            # Land Pbase follows the onlays in the checked exports. Only
            # accept a descriptor within this transform's record group.
            end = data.find(IDENTITY, mat+64, base)
            end = base if end < 0 else end
            pos = data.find(PBASE, mat+64, end)
            vertices = None
            if 0 <= pos and pos+len(PBASE)+22 <= end:
                at = pos+len(PBASE)
                fmt, stride, size = struct.unpack_from("<HH4xQ", data, at)
                if (fmt, stride) == (2, 12):
                    off = int.from_bytes(data[at+16:at+22], "little")
                    vertices = stream(data, base, (size, off), 12, "<f4", 3)
            base_streams[mat] = vertices
        vertices = base_streams[mat]
        indices = stream(data, base, fields.get(b"baseIndex"), 4, "<u4", 1)
        xyz = None if vertices is None or indices is None or indices.max() >= len(vertices) else vertices[indices[:, 0]]
        tris = stream(data, base, fields.get(b"TRI"), 12, "<u4", 3)
        ids = stream(data, base, fields.get(b"materialParamsIndex"), 4, "<u4", 1)
        if xyz is None or tris is None or not np.isfinite(xyz).all() or tris.max() >= len(xyz):
            rejected[family, kind] += 1
            continue
        # Only accept a pool whose indexed positions agree with the block box.
        pxz = xyz[:, [0, 2]]
        limit = np.array([x0, z0, x1, z1])
        bounds = np.r_[pxz.min(axis=0), pxz.max(axis=0)]
        # The authored box can be conservative after mesh clipping.
        if np.any(bounds[:2] < limit[:2]-1) or np.any(bounds[2:] > limit[2:]+1):
            rejected[family, kind] += 1
            continue
        key = family, kind, wx, wz, tuple(bounds), len(xyz), len(tris)
        if key in seen:
            continue
        seen.add(key)
        if ids is not None and len(ids) == len(xyz):
            bindings_by_kind[kind].update(ids[:, 0].tolist())
        points = np.column_stack(((pxz[:, 1]+wz-west)/mpp, (north-(pxz[:, 0]+wx))/mpp))
        tint = (201, 101, 255, 200) if family == b"SurfaceVaryHouseLod5.1" else TINT[kind]
        if draw_material is None:
            for tri in points[tris]:
                draw.polygon([tuple(p) for p in tri], fill=tint)
        elif family == b"Splatmap5.1" and ids is not None and len(ids) == len(xyz):
            uvw = stream(data, base, fields.get(b"parametricUVW"), 12, "<f4", 3)
            if uvw is not None and len(uvw) == len(xyz):
                material = struct.unpack_from("<I", data, q+4)[0]
                draw_material(material, points, tris, uvw, ids[:, 0])
        stats[family, kind] += 1
    return Image.alpha_composite(image, layer), observed, stats, rejected, bindings_by_kind


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("surface", type=Path)
    p.add_argument("background", type=Path)
    p.add_argument("output", type=Path)
    p.add_argument("zoom", type=int)
    p.add_argument("tx", type=int)
    p.add_argument("ty", type=int)
    args = p.parse_args()
    with Image.open(args.background) as bg, args.surface.open("rb") as f, \
            mmap.mmap(f.fileno(), 0, access=mmap.ACCESS_READ) as data:
        out, observed, stats, rejected, bindings = render(data, bg.convert("RGBA"), args.zoom, args.tx, args.ty)
    out.save(args.output)
    print("Observed record families:", dict(observed))
    print("Drawn blocks:", dict(stats), "Rejected in viewport:", dict(rejected))
    print("Most frequent binding IDs:", {kind: counts.most_common(8) for kind, counts in bindings.items()})


if __name__ == "__main__":
    main()
