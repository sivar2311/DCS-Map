"""Register a clipmap audit against a Mission Editor screenshot and rank sources."""
import argparse
import json
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("audit", type=Path)
    p.add_argument("screenshot", type=Path)
    p.add_argument("--seed", nargs=3, type=float, required=True, metavar=("SCALE", "DX", "DY"),
                   help="preview to screenshot transform with screenshot sized to 2000px wide")
    p.add_argument("--local", required=True, help="image key for the sparse source")
    p.add_argument("--regional", required=True, help="image key for the regional source")
    args = p.parse_args()
    rows = json.loads((args.audit / "report.json").read_text())

    def load(name):
        return Image.open(args.audit / (name + ".png")).convert("RGBA")

    local = np.asarray(load(args.local))[:, :, 3] == 255
    broad = np.asarray(load(args.regional), dtype=np.float32)
    shot = Image.open(args.screenshot).convert("RGBA")
    shot = shot.resize((2000, round(shot.height * 2000 / shot.width)), Image.Resampling.LANCZOS)
    h, w = local.shape

    def warp(s, dx, dy, step=1):
        return shot.transform((w // step, h // step), Image.Transform.AFFINE,
                              (s * step, 0, dx, 0, s * step, dy), Image.Resampling.BILINEAR)

    def land(a):
        # Exclude screenshot UI, black annotation and bright lines, and obvious water.
        r, g, b, alpha = a.transpose(2, 0, 1)
        return (alpha == 255) & (r > 27) & (g > 35) & (r < 165) & (g < 165) & (b < g + 19)

    step = 4
    base = broad[2::step, 2::step]
    outside = ~local[2::step, 2::step] & land(base)

    def objective(t):
        s, dx, dy = t
        a = np.asarray(warp(s, dx, dy, step), dtype=np.float32)
        ok = outside & land(a)
        if ok.sum() < outside.sum() * 0.35:
            return float("inf")
        return np.minimum(np.abs(a[ok, :3] - base[ok, :3]), 30).mean()

    best = tuple(args.seed)
    for stride, ds in [(14, .04), (5, .015), (2, .005)]:
        s, dx, dy = best
        best = min(((s + i * ds, dx + j * stride, dy + k * stride)
                    for i in range(-2, 3) for j in range(-2, 3) for k in range(-2, 3)), key=objective)

    ref = warp(*best)
    data = np.asarray(ref, dtype=np.float32)
    common = land(data) & land(broad)
    results = []
    for row in [dict(image="viewer-ground"), *rows]:
        cand = np.asarray(load(row["image"]), dtype=np.float32)
        mask = common & land(cand)
        err = np.abs(data[:, :, :3] - cand[:, :, :3]).mean(axis=2)
        result = dict(row)
        for name, roi in [("inside", local), ("outside", ~local)]:
            values = err[roi & mask]
            result[name] = [int(values.size), round(float(values.mean()), 2) if values.size else None]
        results.append(result)
    (args.audit / "mission-report.json").write_text(json.dumps(dict(alignment=best, scores=results), indent=2))
    out = Image.new("RGB", (2 * w + 12, 2 * h + 64), "#202429")
    draw = ImageDraw.Draw(out)
    for i, (title, panel) in enumerate([
        ("Mission Editor (aligned)", ref), ("Current viewer ground", load("viewer-ground")),
        ("Continuous regional source", load(args.regional)), ("Local source, no fallback", load(args.local)),
    ]):
        x, y = 4 + i % 2 * (w + 4), 4 + i // 2 * (h + 30)
        draw.text((x, y), title, fill="white", font_size=16)
        out.paste(panel, (x, y + 22), panel)
    out.save(args.audit / "mission-vergleich.png")
    print("Alignment:", best, "outside registration cost:", round(float(objective(best)), 2))
    for result in results[:6]:
        print(result)


if __name__ == "__main__":
    main()
