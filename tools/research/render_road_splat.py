"""Test a GermanyColdWar road splat material using its shipped texture inputs.

This is an offline shader hypothesis, not a DCS shader implementation. It uses
the checked GermanyColdWar build's binding-table boundaries and params.npz.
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

from render_eddh_materials import sample
from surface5_material_bindings import bindings, texture_arrays
from surface5_transport_preview import render


def filtered_sample(mips, uv, positions, coords):
    """Trilinear colour sampling using a triangle's screen-to-texel derivatives."""
    if len(mips) == 1:
        return sample(mips[0], uv)
    h, w = mips[0].shape[:2]
    gradient = np.linalg.solve(positions[1:] - positions[0],
                               (coords[1:] - coords[0]) * [w, h])
    lod = np.clip(np.log2(max(1, np.linalg.norm(gradient, axis=1).max())), 0, len(mips)-1)
    low = int(lod)
    high = min(low+1, len(mips)-1)
    frac = lod-low
    return sample(mips[low], uv)*(1-frac) + sample(mips[high], uv)*frac


def material_properties(data):
    """Read the reference build's material list before the binding table."""
    pos = 240132444

    def word():
        nonlocal pos
        value = struct.unpack_from("<I", data, pos)[0]
        pos += 4
        return value

    def name():
        nonlocal pos
        n = word()
        value = data[pos:pos+n].decode("latin1")
        pos += n
        return value

    result = []
    for _ in range(word()):
        if word() != 2:
            raise ValueError("bad material tag")
        name()  # category
        name()  # block name
        props = {}
        for _ in range(word()):
            key = name()
            if word() != 0:
                raise ValueError("bad material property tag")
            props[key] = [name() for _ in range(word())]
        if word() != 0xffffffff:
            raise ValueError("bad material separator")
        result.append(props)
    if pos != 240237982:
        raise ValueError("material list did not end at the binding table")
    return result


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("terrain", type=Path)
    p.add_argument("params", type=Path)
    p.add_argument("ground", type=Path)
    p.add_argument("output", type=Path)
    p.add_argument("zoom", type=int)
    p.add_argument("tx", type=int)
    p.add_argument("ty", type=int)
    p.add_argument("--material", type=int, action="append", help="block material ID; default: 83, 179, 185")
    p.add_argument("--normalized", action="store_true", help="test normalized instead of ordered channel mixing")
    p.add_argument("--flip-v", action="store_true")
    p.add_argument("--unfiltered", action="store_true", help="use bilinear sampling of the finest texture only")
    p.add_argument("--missing-on-ground", action="store_true",
                   help="diagnostic: use the existing ground colour for absent diffuse inputs")
    p.add_argument("--base-color", action="store_true",
                   help="diagnostic: sample CloseupBaseColor colours instead of close-up detail textures")
    args = p.parse_args()
    with np.load(args.params) as params:
        matrices = params["M"].reshape(-1, 4, 4)
    with Image.open(args.ground) as bg:
        ground = bg.convert("RGBA")
    image = np.array(ground)
    textures = args.terrain / "vfsTextures"
    with (args.terrain / "Surface/GermanyColdWar.surface5").open("rb") as f, \
            mmap.mmap(f.fileno(), 0, access=mmap.ACCESS_READ) as data, \
            zipfile.ZipFile(textures / "VectorDataAssets.zip") as assets, \
            zipfile.ZipFile(textures / "CloseupTextures.zip") as closeup:
        arrays, _ = texture_arrays(data, 277011430)
        names = dict(arrays)["!closeuptextures"]
        records = [(b[5], b[6]) for b in bindings(data, 240237982, 277011430)]
        materials = material_properties(data)
        base_colors = {}
        if args.base_color:
            # The base-colour image follows the archive's Lua list, not the
            # differently ordered surface5 binding array.
            archive_names = re.findall(rb'"([^"]+)"', closeup.read("!closeuptextures.lua"))
            with zipfile.ZipFile(textures / "CloseupBaseColor.zip") as archive, \
                    Image.open(io.BytesIO(archive.read("closeup_base_color.tif"))) as palette:
                if palette.size != (len(archive_names), 1):
                    raise ValueError("close-up base colours do not match the texture list")
                base_colors = dict(zip((n.decode("ascii").lower() for n in archive_names),
                                       np.asarray(palette.convert("RGB"), dtype=float)[0]))

        @lru_cache(None)
        def load(archive, name):
            member = next((n for n in archive.namelist() if n.lower() == (name + ".dds").lower()), None)
            if member is None:
                return None
            with Image.open(io.BytesIO(archive.read(member))) as dds:
                tex = dds.convert("RGBA")
            mips = [np.asarray(tex)]
            while not args.unfiltered and max(tex.size) > 1:
                # These are shader data channels. Pillow's RGBA resize
                # premultiplies by alpha, which destroys RGB weights when A=0.
                size = tuple(max(1, s//2) for s in tex.size)
                tex = Image.merge("RGBA", tuple(c.resize(size, Image.Resampling.BOX) for c in tex.split()))
                mips.append(np.asarray(tex))
            return mips

        wanted = set(args.material or [83, 179, 185])
        count = 0
        names_drawn = set()
        missing = set()

        def draw(material, points, triangles, uvw, ids):
            nonlocal count
            if material not in wanted:
                return
            props = materials[material]
            if "UNIQUE_MASK_MAPPING" in props.get("shaderDefine", [""])[0]:
                return
            blend = load(assets, props["blendTexture"][0])
            mask = load(assets, props["maskTexture"][0])
            if blend is None or mask is None:
                raise ValueError(f"material {material} is missing its blend or mask texture")
            selected = [records[i] for i in ids]
            stages = [[t[2] for t in b[0] if t[:2] == (2, 4)] for b in selected]
            if any(len(b[1]) != 8 or len(s) != 5 for b, s in zip(selected, stages)):
                return
            slots = np.array([b[1] for b in selected])
            projected = np.einsum("vi,vsij->vsj", np.c_[uvw, np.ones(len(uvw))], matrices[slots])[:, :, :2]
            if args.flip_v:
                projected[:, :, 1] *= -1
            for tri in triangles:
                if any(stages[i] != stages[tri[0]] for i in tri):
                    continue
                q = points[tri]
                ix, iy = np.maximum(np.floor(q.min(axis=0)).astype(int), 0)
                ex, ey = np.minimum(np.ceil(q.max(axis=0)).astype(int), ground.size)
                if ix >= ex or iy >= ey:
                    continue
                a, b = q[1:] - q[0]
                det = a[0]*b[1] - a[1]*b[0]
                if abs(det) < 1e-10:
                    continue
                yy, xx = np.ogrid[iy:ey, ix:ex]
                x, y = xx + .5 - q[0, 0], yy + .5 - q[0, 1]
                u = (x*b[1] - y*b[0]) / det
                v = (a[0]*y - a[1]*x) / det
                hit = (u >= 0) & (v >= 0) & (u+v <= 1)
                if not hit.any():
                    continue
                t = projected[tri]
                uv = t[0] + u[hit, None, None]*(t[1]-t[0]) + v[hit, None, None]*(t[2]-t[0])
                def fetch(mips, slot):
                    return filtered_sample(mips, uv[:, slot], q, t[:, slot])

                rgba = fetch(blend, 0) / 255
                # The selected sample has no UNIQUE_MASK_MAPPING define.
                alpha = fetch(mask, 0)[:, 3:4] / 255
                tex = []
                dst = image[iy:ey, ix:ex, :3]
                for stage, index in enumerate(stages[tri[0]]):
                    name = names[index]
                    if args.base_color and name.lower() in base_colors:
                        tex.append(np.broadcast_to(base_colors[name.lower()], (int(hit.sum()), 3)))
                        names_drawn.add(name)
                        continue
                    texture = None if args.base_color else load(closeup, name)
                    if texture is None:
                        missing.add(name)
                        if not args.missing_on_ground:
                            raise ValueError(f"material {material} needs missing diffuse texture {name}")
                        tex.append(dst[hit].astype(float))
                    else:
                        names_drawn.add(name)
                        tex.append(fetch(texture, 3+stage)[:, :3])
                if args.normalized:
                    weights = np.c_[np.maximum(1-rgba.sum(axis=1), 0), rgba]
                    color = (np.stack(tex, 1) * weights[:, :, None]).sum(axis=1) / weights.sum(axis=1)[:, None]
                else:
                    color = tex[0]
                    for i in range(4):
                        w = rgba[:, i:i+1]
                        color = color*(1-w) + tex[i+1]*w
                dst[hit] = np.rint(dst[hit]*(1-alpha) + color*alpha).astype(np.uint8)
                count += 1

        render(data, ground, args.zoom, args.tx, args.ty, draw_material=draw)
    if count == 0:
        p.error("no selected material triangles drawn")
    Image.fromarray(image).save(args.output)
    print(f"{count} visible triangles; close-up inputs: {', '.join(sorted(names_drawn))}")
    if missing:
        print(f"Missing diffuse inputs shown using ground: {', '.join(sorted(missing))}")


if __name__ == "__main__":
    main()
