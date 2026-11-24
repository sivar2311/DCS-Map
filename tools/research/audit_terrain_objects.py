"""Inventory all installed scene catalogues and group rendering gaps by format.

No map or model allowlist. Coverage is by distinct scene model name, not
instances or pixels. Use --verify to exercise mesh and texture resolution.
"""
import argparse
from collections import Counter, defaultdict
from contextlib import ExitStack
import json
import math
import mmap
import os
from pathlib import Path
import re
import struct
import subprocess
import sys
import zipfile

from render_ref_model import CATEGORY, MODEL, Reference, identity_detail, inspect_fabric, meshes
from render_terrain_objects import asset_files, child, texture_resolver

ATTACHMENT = re.compile(rb"(?:sub)?object:[ \t]*[ -~]+")
NUMBER = rb"[-+]?(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][-+]?\d+)?"
ILS = re.compile(rb"BEACON_TYPE_ILS_LOCALIZER\b[^{}]{0,700}?\bposition\s*=\s*\{\s*("
                 + NUMBER + rb")\s*,\s*" + NUMBER + rb"\s*,\s*(" + NUMBER + rb")")


def reference_inventory(data, wanted):
    end = struct.unpack_from("<Q", data, 8)[0]
    if not 36 <= end <= min(len(data), 64 * 1024 * 1024):
        return {}
    head = data[:end]
    if b"landscape4::lReferenceFile" not in head[:128]:
        return {}
    markers = [m for m in MODEL.finditer(head) if len(m[2]) == m[1][0]]
    result = defaultdict(set)
    for i, m in enumerate(markers):
        name = m[2].decode("ascii").casefold()
        if name not in wanted:
            continue
        limit = markers[i+1].start() if i+1 < len(markers) else len(head)
        # The last model shares the section with later tables; use only its
        # first category here. The actual mesh parser validates boundaries.
        categories = [c[2].decode("ascii") for c in CATEGORY.finditer(head, m.end(), limit)
                      if len(c[2]) == c[1][0] and len(c[4]) == c[3][0]]
        result[name].update(categories if i+1 < len(markers) else categories[:1])
    return result


def attachment_names(data, wanted):
    end = struct.unpack_from("<Q", data, 8)[0]
    if not 36 <= end <= min(len(data), 64 * 1024 * 1024):
        return set()
    head = data[:end]
    return {m[0].split(b":", 1)[1].strip().decode("ascii").casefold()
            for m in ATTACHMENT.finditer(head)
            if m.start() >= 4 and struct.unpack_from("<I", head, m.start()-4)[0] == len(m[0])
            and m[0].split(b":", 1)[1].strip().decode("ascii").casefold() in wanted}


def verify(data, name, source, locate, reference, all_materials=False):
    visited = set()
    selected = []
    limitations = set()
    while name and name not in visited and len(visited) < 8:
        visited.add(name)
        lod = next(meshes(data, name, reference), [])
        if not lod:
            inspect_fabric(data, name, lod, reference)
        if lod:
            selected.extend(lod)
        else:
            limitations.add("no decoded mesh")
        name = identity_detail(data, name, reference)
    if name:
        limitations.add("unsupported attachment chain")
    if not selected:
        return ("unsupported mesh or material layout", [], sorted(limitations), {})
    missing = []
    auxiliary = defaultdict(set)
    for diffuse, _, _, _, metadata in selected:
        try:
            locate(source, diffuse)
        except ValueError as err:
            missing.append(str(err))
        if metadata["category"] == "VaryHouse5.1":
            limitations.add("first fabric layer only")
        if all_materials:
            for key, value in metadata["properties"].items():
                if key == "diffuseTexture" or not (key.lower().endswith("texture") or key.lower() == "bilboarddata"):
                    continue
                try:
                    locate(source, value)
                except ValueError:
                    auxiliary[key].add(value)
            for binding in metadata.get("bindings", []):
                for layer in binding["textures"]:
                    if layer["name"] is None:
                        auxiliary[layer["array"]].add(f"unresolved index {layer['index']}")
                    else:
                        try:
                            locate(source, layer["name"])
                        except ValueError:
                            auxiliary[layer["array"]].add(layer["name"])
    return ("diffuse asset unresolved" if missing else "diffuse asset resolved",
            sorted(set(missing)), sorted(limitations), {k: sorted(v) for k, v in sorted(auxiliary.items())})


def audit(terrain, scnbox, verify_assets, all_materials=False):
    scene_files = list(asset_files(terrain, ("Scenes",), ".scn5"))
    if not scene_files:
        return None
    wanted = set()
    for scene in scene_files:
        names = subprocess.check_output([str(scnbox), str(scene), "--inventory"], encoding="utf-8")
        wanted.update(n.casefold() for n in json.loads(names))
    model_refs = defaultdict(list)
    attachments = set()
    light_names = {n for n in wanted if "@light_" in n}
    failures = []
    for path in asset_files(terrain, ("Models", "SurfaceDetails"), ".ref"):
        try:
            with path.open("rb") as f, mmap.mmap(f.fileno(), 0, access=mmap.ACCESS_READ) as data:
                for model, categories in reference_inventory(data, wanted).items():
                    model_refs[model].append((path, sorted(categories)))
                if light_names - attachments:
                    attachments.update(attachment_names(data, light_names - attachments))
        except (OSError, ValueError, struct.error) as err:
            failures.append({"archive": path.relative_to(terrain).as_posix(), "error": str(err)})
    old_count = sum(1 for _ in asset_files(terrain, ("Models",), ".m5"))
    models = {}
    sources = defaultdict(list)
    for name in sorted(wanted):
        records = model_refs.get(name, [])
        model = models[name] = {
            "categories": sorted({category for _, categories in records for category in categories}),
            "references": [str(path.relative_to(terrain).as_posix()) for path, _ in records],
            "status": "not in inspected .ref files" if not records else (
                "ambiguous model reference" if len(records) > 1 else "model record located"),
        }
        if not records and name in light_names:
            model["status"] = ("linked light attachment (not rendered)" if name in attachments
                               else "unresolved light attachment label")
        if len(records) == 1:
            sources[records[0][0]].append((name, model))
    if verify_assets:
        with ExitStack() as stack:
            locate, _ = texture_resolver(terrain, stack)
            for source, group in sources.items():
                with source.open("rb") as f, mmap.mmap(f.fileno(), 0, access=mmap.ACCESS_READ) as data:
                    reference = Reference(data)
                    for name, model in group:
                        try:
                            status, missing, limitations, auxiliary = verify(
                                data, name, source, locate, reference, all_materials)
                        except (OSError, ValueError, struct.error, zipfile.BadZipFile) as err:
                            status, missing, limitations, auxiliary = "unreadable material data", [], [str(err)], {}
                        model.update(status=status, missing=missing, limitations=limitations)
                        if auxiliary:
                            model["auxiliary_inputs_unresolved"] = auxiliary
    status = Counter(model["status"] for model in models.values())
    formats = Counter(category for model in models.values() for category in model["categories"])
    auxiliary = Counter(key for model in models.values() for key in model.get("auxiliary_inputs_unresolved", {}))
    return {"scene_models": len(wanted), "legacy_m5_archives": old_count,
            "status": dict(sorted(status.items())), "formats": dict(formats.most_common()),
            "unresolved_auxiliary_slots": dict(auxiliary.most_common()),
            "reference_errors": failures, "models": models}


def preview(terrain, scnbox, satellite, out):
    beacon = child(terrain, "beacons.lua")
    m = ILS.search(beacon.read_bytes()) if beacon else None
    if m:
        x, z = map(float, m.groups())
        source = "ILS"
    else:
        scene = next(asset_files(terrain, ("Scenes",), ".scn5"))
        point = json.loads(subprocess.check_output([str(scnbox), str(scene), "--sample"], encoding="utf-8"))
        if not point:
            return {"status": "no suitable scene sample position"}
        x, z = point
        source = "scene node"
    zoom, count, tile_m = 12, 2, 512
    tx, ty = math.floor(z/tile_m - .5), math.floor(-x/tile_m - .5)
    ground, final = (out / f"{terrain.name}-{stage}.png" for stage in ("ground", "objects"))
    subprocess.run([str(satellite), str(terrain), str(ground), str(zoom), str(tx), str(ty), str(count)],
                   env={**os.environ, "NO_SCENERY": "1"}, check=True, capture_output=True, encoding="utf-8")
    run = subprocess.run(
        [sys.executable, str(Path(__file__).with_name("render_terrain_objects.py")),
         str(terrain), str(scnbox), str(ground), str(final), str(zoom), str(tx), str(ty), "--fabric-diffuse"],
        check=True, capture_output=True, encoding="utf-8")
    return {"status": "rendered", "source": source, "zoom": zoom, "tiles": [tx, ty, count], "file": str(final),
            "result": run.stdout.splitlines()[0]}


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("terrains", type=Path, help="DCS Mods/terrains directory")
    p.add_argument("scnbox", type=Path)
    p.add_argument("output", type=Path)
    p.add_argument("--verify", action="store_true", help="resolve meshes and diffuse texture names")
    p.add_argument("--material-assets", action="store_true",
                   help="also audit declared auxiliary material inputs (implies --verify)")
    p.add_argument("--satellite-preview", type=Path, help="also render one automatic scene sample per terrain")
    p.add_argument("--preview-dir", type=Path)
    args = p.parse_args()
    if bool(args.satellite_preview) != bool(args.preview_dir):
        p.error("--satellite-preview and --preview-dir must be supplied together")
    if args.preview_dir:
        args.preview_dir.mkdir(parents=True, exist_ok=True)
    report = {}
    for terrain in sorted(args.terrains.iterdir()):
        if not terrain.is_dir():
            continue
        try:
            data = audit(terrain, args.scnbox.resolve(), args.verify or args.material_assets, args.material_assets)
        except (OSError, ValueError, subprocess.CalledProcessError) as err:
            report[terrain.name] = {"error": str(err)}
            print(terrain.name, err, flush=True)
            continue
        if data is not None:
            report[terrain.name] = data
            print(f"{terrain.name}: {data['scene_models']} model names, {data['status']}, "
                  f"{data['legacy_m5_archives']} m5 archives", flush=True)
            if args.satellite_preview:
                try:
                    data["preview"] = preview(terrain, args.scnbox.resolve(), args.satellite_preview.resolve(),
                                              args.preview_dir.resolve())
                except (OSError, subprocess.CalledProcessError) as err:
                    data["preview"] = {"status": "failed", "error": getattr(err, "stderr", None) or str(err)}
                print(f"  preview: {data['preview']}", flush=True)
    args.output.write_text(json.dumps(report, indent=2), encoding="utf-8")


if __name__ == "__main__":
    main()
