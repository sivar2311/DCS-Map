"""Isolate the clipmaps covering a viewer window and identify the pixels each supplies."""
import argparse
import json
import os
from pathlib import Path
import subprocess

import numpy as np
from PIL import Image, ImageDraw


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("exe", type=Path)
    p.add_argument("terrain", type=Path)
    p.add_argument("out", type=Path)
    for name in ("zoom", "tx", "ty", "tiles"):
        p.add_argument(name, type=int)
    args = p.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    base = [str(args.exe.resolve()), str(args.terrain.resolve())]
    env = {k: v for k, v in os.environ.items() if not k.startswith("PREVIEW_")}
    env["NO_SCENERY"] = "1"
    inventory = json.loads(subprocess.check_output(base + ["--clipmap-inventory"], env=env))
    mpp = 8192 / 2**args.zoom
    span = 256 * mpp
    west, north = args.tx * span, -args.ty * span
    east, south = west + args.tiles * span, north - args.tiles * span

    def render(name, selection=None):
        path = args.out / f"{name}.png"
        variant = env if selection is None else {**env, "PREVIEW_CLIPMAP": selection}
        subprocess.run(base + [str(path), *map(str, (args.zoom, args.tx, args.ty, args.tiles))],
                       env=variant, check=True, stdout=subprocess.DEVNULL)
        return np.asarray(Image.open(path).convert("RGBA"))

    current = render("viewer-ground")
    reports = []
    candidates = []
    for s, (path, levels) in enumerate(inventory):
        for l, (res, (x0, z0, x1, z1)) in enumerate(levels):
            if south >= x1 or north <= x0 or west >= z1 or east <= z0:
                continue
            name = f"source-{s}-level-{l}"
            data = render(name, f"{s}:{l}")
            valid = data[:, :, 3] == 255
            if not valid.any():
                continue
            same = valid & (current[:, :, 3] == 255) & np.all(current[:, :, :3] == data[:, :, :3], axis=2)
            row = dict(image=name, clipmap=Path(path).name, resolution=res, coverage=int(valid.sum()),
                       exact_viewer_matches=int(same.sum()))
            reports.append(row)
            candidates.append((row, data))
    reports.sort(key=lambda row: -row["exact_viewer_matches"])
    panels = [("Viewer: selected sources", current)]
    panels.extend((f'{r["clipmap"]} / {r["resolution"]:g} m', a)
                  for r, a in sorted(candidates, key=lambda item: -item[0]["exact_viewer_matches"])[:5])
    out = Image.new("RGB", (1040, 550 * ((len(panels) + 1) // 2)), "#202429")
    draw = ImageDraw.Draw(out)
    for i, (title, a) in enumerate(panels):
        x, y = 4 + (i % 2) * 520, (i // 2) * 550
        draw.text((x, y + 7), title, fill="white", font_size=16)
        image = Image.fromarray(a)
        image.thumbnail((512, 512))
        out.paste(image, (x, y + 30), image)
    out.save(args.out / "vergleich.png")
    (args.out / "report.json").write_text(json.dumps(reports, indent=2), encoding="utf-8")
    print(f"{len(reports)} covered levels; total pixels: {current.shape[0]*current.shape[1]}")
    for row in reports[:6]:
        print(row)


if __name__ == "__main__":
    main()
