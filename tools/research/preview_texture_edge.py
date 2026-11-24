"""Preview a colour-only correction at a known texture coverage boundary."""
import argparse

import numpy as np
from PIL import Image, ImageDraw


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("native")
    p.add_argument("reference")
    p.add_argument("output")
    p.add_argument("--bounds", nargs=4, type=int, required=True, metavar=("L", "T", "R", "B"))
    p.add_argument("--width", type=float, default=96)
    args = p.parse_args()
    a = Image.open(args.native).convert("RGB")
    b = Image.open(args.reference).convert("RGB").resize(a.size, Image.Resampling.BILINEAR)
    src = np.asarray(a, dtype=np.float32)
    ref = np.asarray(b, dtype=np.float32)
    y, x = np.indices(src.shape[:2])
    l, t, r, bottom = args.bounds
    distance = np.minimum.reduce([x - l, y - t, r - 1 - x, bottom - 1 - y])
    band = (distance >= 4) & (distance < 40)
    if not band.any() or args.width <= 0:
        p.error("bounds must expose an inner edge in the image; width must be positive")
    # Estimate one RGB offset robustly; never resample or blend the output's image details.
    delta = np.clip(np.median((ref - src)[band], axis=0), -32, 32)
    w = np.clip(1 - distance / args.width, 0, 1)
    w = np.where(distance >= 0, w * w * (3 - 2 * w), 0)
    corrected = Image.fromarray(np.clip(np.rint(src + w[..., None] * delta), 0, 255).astype(np.uint8))
    panel = Image.new("RGB", (a.width * 2 + 12, a.height + 34), "#202429")
    draw = ImageDraw.Draw(panel)
    for x0, image, title in [(4, a, "Original"), (a.width + 8, corrected, "Nur Farbkorrektur, keine Bildmischung")]:
        draw.text((x0, 7), title, fill="white", font_size=16)
        panel.paste(image, (x0, 30))
    panel.save(args.output)
    print(f"Estimated RGB offset: {delta.tolist()}")


if __name__ == "__main__":
    main()
