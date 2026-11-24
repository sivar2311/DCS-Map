"""Render supported scene objects by discovering model and texture files in a terrain.

No preset or map-specific model list. Uses the Rust scnbox example for scene
placements and reports unsupported layouts, missing data and ambiguous assets.
This is an offline diffuse pass, not the Mission Editor's LOD/shader selection.
"""
import argparse
from collections import Counter, defaultdict
from contextlib import ExitStack
from functools import lru_cache
import io
import json
import mmap
from pathlib import Path
import struct
import subprocess
import zipfile

import numpy as np
from PIL import Image

from render_ref_model import MODEL, draw_mesh, identity_detail, inspect_fabric, meshes


def child(root, name):
    return next((p for p in root.iterdir() if p.name.casefold() == name.casefold()), None)


def asset_files(root, names, suffix):
    for name in names:
        folder = child(root, name)
        if folder and folder.is_dir():
            yield from sorted(p for p in folder.rglob("*") if p.is_file() and p.suffix.lower() == suffix)


def model_index(paths, wanted):
    result = defaultdict(list)
    for path in paths:
        with path.open("rb") as f:
            prefix = f.read(36)
            if len(prefix) != 36:
                continue
            stop = struct.unpack_from("<Q", prefix, 8)[0]
            size = f.seek(0, 2)
            if not 36 <= stop <= min(size, 64 * 1024 * 1024):
                continue
            f.seek(0)
            head = f.read(stop)
        if b"landscape4::lReferenceFile" not in head[:128]:
            continue
        names = {m[2].decode("ascii").casefold() for m in MODEL.finditer(head) if len(m[2]) == m[1][0]}
        for name in names & wanted:
            result[name].append(path)
    return result


def texture_resolver(root, stack):
    archives = tuple(asset_files(root, ("Models", "SurfaceDetails", "vfsTextures"), ".zip"))

    @lru_cache(None)
    def members(path):
        try:
            archive = zipfile.ZipFile(path)
            with archive:
                return {n.casefold(): n for n in archive.namelist()}
        except (OSError, zipfile.BadZipFile):
            return {}

    @lru_cache(None)
    def opened(path):
        return stack.enter_context(zipfile.ZipFile(path))

    @lru_cache(None)
    def locate(model_path, asset):
        stem = model_path.stem.casefold()
        asset = asset.casefold()
        spellings = (asset,) if asset.endswith(".dds") else (asset + ".dds", asset)
        # Reference groups ship a companion model atlas or a same-stem
        # texture ZIP (e.g. a plant species). Prefer that package over others.
        local = [p for p in archives if (p.parent == model_path.parent and p.name.casefold() == stem + ".texture.zip")
                 or (p.parent.name.casefold() == "vfstextures" and p.name.casefold() == stem + ".zip")]
        def candidates_in(paths):
            return [(p, next(n for n in spellings if n in members(p)))
                    for p in paths if any(n in members(p) for n in spellings)]

        candidates = candidates_in(local)
        if not candidates:
            candidates = candidates_in(p for p in archives if ".min." not in p.name.casefold())
        if not candidates:
            raise ValueError(f"missing asset {asset}")
        if len(candidates) > 1:
            keys = {(opened(p).getinfo(members(p)[name]).file_size,
                     opened(p).getinfo(members(p)[name]).CRC) for p, name in candidates}
            if len(keys) != 1:
                raise ValueError(f"ambiguous asset {asset}")
        archive, name = candidates[0]
        return archive, members(archive)[name]

    @lru_cache(None)
    def resolve(model_path, diffuse):
        archive, member = locate(model_path, diffuse)
        with Image.open(io.BytesIO(opened(archive).read(member))) as im:
            return np.array(im.convert("RGBA"))

    return locate, resolve


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("terrain", type=Path)
    p.add_argument("scnbox", type=Path, help="compiled Rust scnbox example")
    p.add_argument("background")
    p.add_argument("output")
    p.add_argument("zoom", type=int)
    p.add_argument("tx", type=int)
    p.add_argument("ty", type=int)
    p.add_argument("--manifest", type=Path, help="record material inputs, UV streams and resolution status")
    p.add_argument("--fabric-diffuse", action="store_true",
                   help="preview explicit-UV1 models with the first fabric layer only")
    args = p.parse_args()
    scenes = list(asset_files(args.terrain, ("Scenes",), ".scn5"))
    if len(scenes) != 1:
        p.error(f"expected one scene archive, found {len(scenes)}")
    with Image.open(args.background) as bg:
        image = np.array(bg.convert("RGBA"))
    mpp = 8192 / 2**args.zoom
    h, w = image.shape[:2]
    north, west = -args.ty*256*mpp, args.tx*256*mpp
    query = [north-h*mpp, west, north, west+w*mpp]
    placements = json.loads(subprocess.check_output(
        [str(args.scnbox.resolve()), str(scenes[0]), *map(str, query), "--placements"], text=True, encoding="utf-8"))
    groups = defaultdict(list)
    for item in placements:
        groups[item["model"].casefold()].append((item["x"], item["y"], item["z"], item["heading"] or 0.))
    sources = model_index(asset_files(args.terrain, ("Models", "SurfaceDetails"), ".ref"), set(groups))
    depth = np.full(image.shape[:2], -np.inf)
    reasons, counts = Counter(), Counter()
    manifest = {}
    with ExitStack() as stack:
        locate, texture = texture_resolver(args.terrain, stack)
        for model, instances in sorted(groups.items()):
            paths = sources[model]
            if len(paths) != 1:
                reason = "missing model" if not paths else "ambiguous model"
                reasons[reason] += len(instances)
                manifest[model] = {"placements": len(instances), "status": reason}
                continue
            entry = manifest[model] = {"placements": len(instances),
                                       "reference": paths[0].relative_to(args.terrain).as_posix()}
            try:
                fabric_preview = [] if args.fabric_diffuse else None
                details = []
                with paths[0].open("rb") as f, mmap.mmap(f.fileno(), 0, access=mmap.ACCESS_READ) as data:
                    selected = next(meshes(data, model), [])
                    if (args.manifest or args.fabric_diffuse) and not selected:
                        try:
                            alternate = inspect_fabric(data, model, fabric_preview)
                        except (UnicodeError, ValueError, struct.error):
                            alternate = []
                        if alternate and args.manifest:
                            for material in alternate:
                                for binding in material["bindings"]:
                                    for layer in binding["textures"]:
                                        if layer["name"] is None:
                                            continue
                                        try:
                                            arch, member = locate(paths[0], layer["name"])
                                            layer["asset"] = {"archive": arch.relative_to(args.terrain).as_posix(),
                                                              "member": member}
                                        except ValueError as err:
                                            layer["unresolved"] = str(err)
                            entry["fabric_materials"] = alternate
                    if args.fabric_diffuse:
                        visited = {model}
                        target = identity_detail(data, model)
                        while target and target not in visited and len(visited) < 8:
                            visited.add(target)
                            attached = next(meshes(data, target), [])
                            if not attached:
                                inspect_fabric(data, target, attached)
                            if attached:
                                details.insert(0, (target, attached))
                            target = identity_detail(data, target)
                if fabric_preview:
                    selected = fabric_preview
                if details:
                    entry["detail_models"] = [target for target, _ in details]
                    selected = [mesh for _, group in details for mesh in group] + selected
                if not selected:
                    reasons["unsupported model layout"] += len(instances)
                    entry["status"] = "unsupported model layout"
                    continue
                if args.manifest:
                    entry["materials"] = []
                    for _, _, _, _, metadata in selected:
                        inputs = {}
                        for key, value in metadata["properties"].items():
                            if not (key.lower().endswith("texture") or key.lower() == "bilboarddata"):
                                continue
                            try:
                                archive, member = locate(paths[0], value)
                                inputs[key] = {"archive": archive.relative_to(args.terrain).as_posix(),
                                               "member": member}
                            except ValueError as err:
                                inputs[key] = {"unresolved": str(err)}
                        entry["materials"].append({**metadata, "inputs": inputs})
                ready = [(pos, uv, tri, texture(paths[0], name), metadata["category"] != "VaryHouse5.1")
                         for name, pos, uv, tri, metadata in selected]
            except (OSError, KeyError, ValueError, struct.error, zipfile.BadZipFile) as err:
                reasons[str(err)] += len(instances)
                entry["status"] = str(err)
                continue
            for pos, uv, tri, pixels, cutout in ready:
                draw_mesh(image, depth, pos, uv, tri, pixels, (mpp, args.tx, args.ty), instances,
                          alpha_cutout=cutout)
            counts[model] += len(instances)
            entry["status"] = "first fabric layer rendered" if fabric_preview else "diffuse rendered"
    Image.fromarray(image).save(args.output)
    if args.manifest:
        args.manifest.write_text(json.dumps(manifest, indent=2), encoding="utf-8")
    print(f"Resolved {sum(counts.values())}/{len(placements)} scene placements across {len(counts)} models; "
          f"{np.isfinite(depth).sum()} covered pixels")
    print("Most common drawn:", counts.most_common(12))
    print("Skipped:", reasons.most_common(15))


if __name__ == "__main__":
    main()
