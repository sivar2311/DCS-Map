"""Render placed VaryHouseLod5.1 or static Speedtree5.1 meshes in top view.

This verifies original mesh, diffuse UVs and topmost surfaces, not the Mission
Editor's LOD selection, lighting or full material shader.
"""
import argparse
from collections import defaultdict
from functools import cached_property
import io
from pathlib import Path
import re
import struct
import zipfile

import numpy as np
from PIL import Image

from render_eddh_materials import sample
from surface5_transport_preview import CATEGORY, FIELD, stream
from surface5_material_bindings import bindings, texture_arrays


MODEL = re.compile(rb"\x0b\0\0\0([\x01-\x7f])\0\0\0([ -~]+)\x00")
LOD = b"VaryHouseLod5.1"
LEGACY_LOD = b"VaryHouseLod4.1"
TREE = b"Speedtree5.1"


def word(data, p):
    return struct.unpack_from("<I", data, p)[0]


def text(data, p):
    n = word(data, p)
    if n > 2048 or p+4+n > len(data):
        raise ValueError("bad string")
    return data[p+4:p+4+n], p+4+n


def inline_properties(header, p, end):
    """Legacy 4.1 mesh material: named properties directly after category."""
    count = word(header, p)
    p += 4
    if not 1 <= count <= 64:
        raise ValueError("unsupported inline property count")
    props = {}
    for _ in range(count):
        key, p = text(header, p)
        if word(header, p) != 0 or word(header, p+4) != 1:
            raise ValueError("unsupported inline property")
        props[key], p = text(header, p+8)
        if p > end:
            raise ValueError("inline properties cross mesh boundary")
    return props, p


def material_table(header):
    """Find a counted, contiguous list of material records in the .ref header."""
    best = []
    start = None
    finish = None
    for m in CATEGORY.finditer(header):
        if m.start() < 4 or len(m[2]) != m[1][0] or len(m[4]) != m[3][0]:
            continue
        n = word(header, m.start()-4)
        if not 1 <= n <= 4096 or n <= len(best):
            continue
        p = m.start()
        try:
            records = []
            for _ in range(n):
                if word(header, p) != 2:
                    raise ValueError("bad material tag")
                category, p = text(header, p+4)
                _, p = text(header, p)
                count = word(header, p)
                p += 4
                if not 1 <= count <= 64:
                    raise ValueError("bad property count")
                props = {}
                for _ in range(count):
                    key, p = text(header, p)
                    if word(header, p) != 0 or word(header, p+4) != 1:
                        raise ValueError("bad property tag")
                    props[key], p = text(header, p+8)
                if word(header, p) != 0xffffffff:
                    raise ValueError("bad material terminator")
                p += 4
                records.append((category, props))
            if any(cat in (LOD, TREE) and b"diffuseTexture" in props for cat, props in records):
                best = records
                start = m.start()-4
                finish = p
        except (ValueError, struct.error):
            continue
    if not best:
        raise ValueError("no supported .ref material table")
    return best, start, finish


def materials(header):
    return material_table(header)[0]


class Reference:
    """Index tables once per reference archive, not once per scene model."""

    def __init__(self, data):
        self.payload = struct.unpack_from("<Q", data, 8)[0]
        if not 36 <= self.payload <= min(len(data), 64 * 1024 * 1024):
            raise ValueError("invalid .ref header size")
        self.header = data[:self.payload]

    @cached_property
    def table(self):
        try:
            return material_table(self.header)
        except ValueError:
            return None

    @cached_property
    def named_ranges(self):
        limit = self.table[1] if self.table else len(self.header)
        markers = [m for m in MODEL.finditer(self.header, 0, limit) if len(m[2]) == m[1][0]]
        index = defaultdict(list)
        for i, m in enumerate(markers):
            end = markers[i+1].start() if i+1 < len(markers) else limit
            index[m[2].lower()].append((m.end(), end))
        return index

    @cached_property
    def fabric(self):
        if not self.table:
            return None
        start = self.table[2]
        marker = b"\x01\0\0\0\x07\0\0\0!fabric"
        end = self.header.find(marker, start) - 4
        if end <= start:
            return None
        return list(bindings(self.header, start, end)), dict(texture_arrays(self.header, end)[0])

    @cached_property
    def folded(self):
        return self.header.lower()

    def ranges(self, model):
        return self.named_ranges.get(model.casefold().encode("ascii"), [])


def meshes(data, model, reference=None):
    ref = reference or Reference(data)
    table = ref.table[0] if ref.table else []
    payload, header = ref.payload, ref.header
    trunk = None
    for begin, end in ref.ranges(model):
        groups = []
        cats = [c for c in CATEGORY.finditer(header, begin, end)
                if len(c[2]) == c[1][0] and len(c[4]) == c[3][0]]
        for j, cat in enumerate(cats):
            family = cat[2]
            if family not in (LOD, LEGACY_LOD, TREE):
                continue
            limit = cats[j+1].start() if j+1 < len(cats) else end
            begin = cat.end()
            if family == LEGACY_LOD:
                try:
                    props, begin = inline_properties(header, begin, limit)
                except (ValueError, struct.error):
                    continue
            else:
                mat = word(header, begin+4)
                if mat >= len(table) or table[mat][0] != family:
                    continue
                props = table[mat][1]
            name = props.get(b"diffuseTexture")
            fields = {}
            stream_names = []
            for f in FIELD.finditer(header, begin, limit):
                if len(f[2]) != f[1][0] or f.end()+22 > limit:
                    continue
                fmt, stride, size = struct.unpack_from("<HH4xQ", header, f.end())
                if stride:
                    stream_names.append(f[2].decode("ascii"))
                if (f[2], fmt, stride) not in ((b"P", 2, 12), (b"diffuseTexCoord", 1, 8), (b"TRI", 6, 12),
                                                (b"geometryType", 0, 4), (b"options", 4, 4)):
                    continue
                off = int.from_bytes(header[f.end()+16:f.end()+22], "little")
                fields[f[2]] = size, off
                if f[2] == b"TRI":
                    pos = stream(data, payload, fields.get(b"P"), 12, "<f4", 3)
                    uv = stream(data, payload, fields.get(b"diffuseTexCoord"), 8, "<f4", 2)
                    tri = stream(data, payload, fields.get(b"TRI"), 12, "<u4", 3)
                    options = stream(data, payload, fields.get(b"options"), 4, "<u4", 1)
                    geometry = stream(data, payload, fields.get(b"geometryType"), 4, "<f4", 1)
                    fields.clear()
                    declared = stream_names
                    stream_names = []
                    if (name and pos is not None and uv is not None and tri is not None
                            and len(uv) == len(pos) and tri.max() < len(pos)
                            and np.isfinite(pos).all() and np.isfinite(uv).all()):
                        metadata = {
                            "category": family.decode("ascii"),
                            "properties": {k.decode("ascii"): v.decode("latin1") for k, v in props.items()},
                            "streams": declared,
                        }
                        mesh = (name.decode("ascii"), pos, uv, tri, metadata)
                        if family in (LOD, LEGACY_LOD):
                            groups.append(mesh)
                        elif (geometry is not None and options is not None and len(geometry) == len(pos)
                              and len(options) == len(pos) and not np.any(options)):
                            # Only tested mesh groups: static bark and foliage.
                            # Billboard records have different geometry types/options.
                            if np.all(geometry == 0):
                                trunk = mesh
                            elif np.all(geometry == 2):
                                # Shrubs can export a foliage-only LOD; a bark
                                # record is present for trees, not required.
                                if trunk is not None and (trunk[4]["properties"].get("bilboardData")
                                                          == metadata["properties"].get("bilboardData")):
                                    groups.append(trunk)
                                groups.append(mesh)
                                trunk = None
        if groups:
            yield groups


def inspect_fabric(data, model, preview=None, reference=None):
    """Inventory explicit VaryHouse5.1 bindings without emulating its shader."""
    ref = reference or Reference(data)
    if not ref.fabric:
        return []
    records, arrays = ref.fabric
    table = ref.table[0]
    payload, header = ref.payload, ref.header
    array_names = ("!fabric", "!fabric.nm", "!fabric.mr", "!fabric.si")
    result = []
    for begin, end in ref.ranges(model):
        categories = [c for c in CATEGORY.finditer(header, begin, end)
                      if len(c[2]) == c[1][0] and len(c[4]) == c[3][0]]
        for j, cat in enumerate(categories):
            if cat[2] != b"VaryHouse5.1":
                continue
            mat = word(header, cat.end()+4)
            if mat >= len(table) or table[mat][0] != cat[2]:
                continue
            bound = categories[j+1].start() if j+1 < len(categories) else end
            streams = []
            ids = set()
            geometry = {}
            for f in FIELD.finditer(header, cat.end(), bound):
                if len(f[2]) != f[1][0] or f.end()+22 > bound:
                    continue
                fmt, stride, size = struct.unpack_from("<HH4xQ", header, f.end())
                if stride:
                    streams.append(f[2].decode("ascii"))
                if preview is not None and (f[2], fmt, stride) in (
                    (b"P", 2, 12), (b"UV1", 1, 8), (b"TRI", 6, 12), (b"materialParamsIndex", 4, 4),
                ):
                    off = int.from_bytes(header[f.end()+16:f.end()+22], "little")
                    geometry.setdefault(f[2], (size, off))
                if (f[2], fmt, stride) == (b"materialParamsIndex", 4, 4):
                    off = int.from_bytes(header[f.end()+16:f.end()+22], "little")
                    values = stream(data, payload, (size, off), 4, "<u4", 1)
                    if values is not None:
                        ids.update(int(v) for v in np.unique(values))
            layers = []
            for index in sorted(ids):
                if index >= len(records):
                    continue
                resolved = []
                for kind, slot, tex, *raw in records[index][5]:
                    if kind != 2 or not 0 <= slot < len(array_names):
                        continue
                    arr = array_names[slot]
                    names = arrays.get(arr, [])
                    resolved.append({"array": arr, "index": tex, "descriptor_tail": raw,
                                     "name": names[tex] if 0 <= tex < len(names) else None})
                layers.append({"binding": index, "textures": resolved})
            info = {"category": "VaryHouse5.1", "streams": sorted(set(streams)),
                    "properties": {k.decode("ascii"): v.decode("latin1") for k, v in table[mat][1].items()},
                    "bindings": layers}
            result.append(info)
            if preview is not None and len(geometry) == 4:
                defines = info["properties"].get("shaderDefine", "").split("|")
                if "USE_CUBEMAP_OPACITY" in defines or "USE_COLOR" in defines:
                    continue
                pos = stream(data, payload, geometry[b"P"], 12, "<f4", 3)
                uv = stream(data, payload, geometry[b"UV1"], 8, "<f4", 2)
                tri = stream(data, payload, geometry[b"TRI"], 12, "<u4", 3)
                vid = stream(data, payload, geometry[b"materialParamsIndex"], 4, "<u4", 1)
                if (pos is None or uv is None or tri is None or vid is None or len(pos) != len(uv)
                        or len(pos) != len(vid) or tri.max() >= len(pos)
                        or not np.isfinite(pos).all() or not np.isfinite(uv).all()):
                    continue
                # UV1 is the first fabric diffuse layer for the explicit
                # layout. Integer/manifold UV1 layouts are not accepted here.
                tri_ids = vid[:, 0][tri]
                groups = []
                for layer in layers:
                    diffuse = next((t["name"] for t in layer["textures"] if t["array"] == "!fabric"), None)
                    face = tri[np.all(tri_ids == layer["binding"], axis=1)]
                    if diffuse and len(face):
                        groups.append((diffuse, pos, uv, face, info))
                if groups:
                    preview.extend(groups)
                    return result
    return result


def identity_detail(data, model, reference=None):
    """Recognize an identity `detail:` attachment in the first attachment slot.

    Other attachment types and transforms remain unsupported. Match the full
    length-prefixed owner name, tag and transform, not a model-name suffix.
    """
    ref = reference or Reference(data)
    header = ref.header
    name = model.casefold().encode("ascii")
    head = ref.folded
    token = struct.pack("<I", len(name)) + name
    identity = struct.pack("<16f", *np.eye(4).ravel())
    targets = set()
    start = 0
    while (pos := head.find(token, start)) >= 0:
        start = pos + len(token)
        try:
            count, tag = struct.unpack_from("<II", header, start)
            if tag != 1 or not 1 <= count <= 256:
                continue
            label, end = text(header, start+8)
        except (ValueError, struct.error):
            continue
        if not label.lower().startswith(b"detail:") or header[end:end+64] != identity:
            continue
        target = label[7:].strip().decode("ascii", errors="ignore").casefold()
        if target and target != model.casefold():
            targets.add(target)
    return next(iter(targets)) if len(targets) == 1 else None


def draw(dst, depth, points, heights, uv, texture, *, alpha_cutout=True):
    x, y = points.T
    left, top = np.maximum(np.floor(points.min(axis=0)).astype(int), 0)
    right, bottom = np.minimum(np.ceil(points.max(axis=0)).astype(int), dst.shape[1::-1])
    det = (x[1]-x[0])*(y[2]-y[0]) - (y[1]-y[0])*(x[2]-x[0])
    if left >= right or top >= bottom or abs(det) < 1e-10:
        return
    yy, xx = np.ogrid[top:bottom, left:right]
    a = ((xx+.5-x[0])*(y[2]-y[0]) - (yy+.5-y[0])*(x[2]-x[0])) / det
    b = ((x[1]-x[0])*(yy+.5-y[0]) - (y[1]-y[0])*(xx+.5-x[0])) / det
    d = depth[top:bottom, left:right]
    height = heights[0] + a*(heights[1]-heights[0]) + b*(heights[2]-heights[0])
    inside = (a >= 0) & (b >= 0) & (a+b <= 1) & (height > d)
    if not inside.any():
        return
    coords = uv[0] + a[inside, None]*(uv[1]-uv[0]) + b[inside, None]*(uv[2]-uv[0])
    pixels = sample(texture, coords)
    # Probe uses a cutout for the LOD atlas. Full material blending is not implemented.
    visible = pixels[:, 3] >= 128 if alpha_cutout else np.ones(len(pixels), dtype=bool)
    coords = np.where(inside)
    visible_coords = tuple(c[visible] for c in coords)
    patch = dst[top:bottom, left:right]
    patch[visible_coords] = pixels[visible].round().astype(np.uint8)
    patch[:, :, 3][visible_coords] = 255
    d[visible_coords] = height[visible_coords]


def draw_mesh(image, depth, pos, uv, tris, texture, view, placements, *, alpha_cutout=True):
    mpp, tx, ty = view
    x, y, z = pos.astype(float).T
    for scene_x, scene_y, scene_z, heading in placements:
        c, s = np.cos(np.radians(heading)), np.sin(np.radians(heading))
        wx, wz = scene_x + c*x - s*z, scene_z + s*x + c*z
        pts = np.column_stack((wz/mpp - tx*256, -wx/mpp - ty*256))
        for tri in tris:
            draw(image, depth, pts[tri], y[tri] + scene_y, uv[tri], texture, alpha_cutout=alpha_cutout)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("ref", type=Path)
    p.add_argument("textures", type=Path)
    p.add_argument("model")
    p.add_argument("background")
    p.add_argument("output")
    p.add_argument("zoom", type=int)
    p.add_argument("tx", type=int)
    p.add_argument("ty", type=int)
    p.add_argument("x", type=float)
    p.add_argument("z", type=float)
    p.add_argument("heading", type=float)
    p.add_argument("--lod", type=int, default=1, help="one-based textured LOD record")
    p.add_argument("--flip-v", action="store_true")
    p.add_argument("--instance", nargs=3, type=float, action="append", default=[],
                   metavar=("X", "Z", "HEADING"), help="add another scene placement")
    args = p.parse_args()
    lods = list(meshes(args.ref.read_bytes(), args.model))
    if not 1 <= args.lod <= len(lods):
        p.error(f"found {len(lods)} supported textured LOD records")
    with Image.open(args.background) as bg:
        image = np.array(bg.convert("RGBA"))
    depth = np.full(image.shape[:2], -np.inf)
    mpp = 8192 / 2**args.zoom
    placements = [(x, 0., z, hd) for x, z, hd in [(args.x, args.z, args.heading), *args.instance]]
    with zipfile.ZipFile(args.textures) as archive:
        names = {n.lower(): n for n in archive.namelist()}
        for name, pos, uv, tris, _ in lods[args.lod-1]:
            suffix = (name + ".dds").lower()
            with Image.open(io.BytesIO(archive.read(names[suffix]))) as im:
                texture = np.array(im.convert("RGBA"))
            if args.flip_v:
                uv[:, 1] *= -1
            draw_mesh(image, depth, pos, uv, tris, texture, (mpp, args.tx, args.ty), placements)
            print(f"{name}: {len(pos)} vertices, {len(tris)} triangles")
    print(f"{np.isfinite(depth).sum()} covered pixels, {len(placements)} placements, "
          f"selected textured record {args.lod}/{len(lods)}")
    Image.fromarray(image).save(args.output)


if __name__ == "__main__":
    main()
