"""Align a Mission Editor SAT screenshot to a satellite_preview image.

Pass three or more corresponding pixel centres as
reference_x,reference_y:preview_x,preview_y (same landmarks in both images).
Use landmarks spread across the view; coordinates refer to the original files.
Requires NumPy and Pillow. The output contains no UI outside the covered area.
"""

import argparse
import math

import numpy as np
from PIL import Image


def pair(value):
    try:
        ref, preview = (tuple(map(float, p.split(","))) for p in value.split(":"))
        if len(ref) == len(preview) == 2 and all(map(math.isfinite, ref + preview)):
            return ref, preview
    except ValueError:
        pass
    raise argparse.ArgumentTypeError("expected ref_x,ref_y:preview_x,preview_y")


def fit(points):
    """Least-squares north-up fit: uniform scale and translation, no rotation."""
    ref, dst = np.asarray(points).transpose(1, 0, 2)
    ref_c = ref - ref.mean(axis=0)
    dst_c = dst - dst.mean(axis=0)
    spread = np.sum(dst_c**2)
    if not spread:
        raise ValueError("preview landmarks must span more than one point")
    scale = np.sum(ref_c * dst_c) / spread
    if scale <= 0:
        raise ValueError("landmarks do not define a positive map scale")
    offset = ref.mean(axis=0) - scale * dst.mean(axis=0)
    rms = np.sqrt(np.mean(np.sum((scale * dst + offset - ref)**2, axis=1)))
    return scale, offset, rms


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("screenshot")
    parser.add_argument("preview")
    parser.add_argument("output", help="PNG: aligned DCS reference | viewer | amplified RGB difference")
    parser.add_argument("points", type=pair, nargs="+")
    parser.add_argument("--crop", nargs=4, type=int, metavar=("LEFT", "TOP", "RIGHT", "BOTTOM"),
                        help="comparison bounds in preview pixels (exclude the DCS UI)")
    args = parser.parse_args()
    if len(args.points) < 3:
        parser.error("provide at least three corresponding landmarks")
    try:
        scale, (dx, dy), rms = fit(args.points)
    except ValueError as err:
        parser.error(str(err))
    with Image.open(args.screenshot) as src, Image.open(args.preview) as dst:
        left, top, right, bottom = args.crop or (0, 0, dst.width, dst.height)
        if not (0 <= left < right <= dst.width and 0 <= top < bottom <= dst.height):
            parser.error("crop must be inside the preview")
        crop = dst.convert("RGBA").crop((left, top, right, bottom))
        # Pillow transforms edge coordinates, while landmarks use pixel centres.
        shift = (1 - scale) / 2
        ref = src.convert("RGBA").transform(
            crop.size, Image.Transform.AFFINE,
            (scale, 0, dx + scale * left + shift, 0, scale, dy + scale * top + shift),
            Image.Resampling.BICUBIC,
        )
    a, b = np.asarray(ref), np.asarray(crop)
    valid = (a[:, :, 3] == 255) & (b[:, :, 3] == 255)
    if not valid.any():
        parser.error("no opaque overlap")
    diff = np.abs(a[:, :, :3].astype(np.int16) - b[:, :, :3])
    heat = np.where(valid[:, :, None], np.minimum(diff * 3, 255), 0).astype(np.uint8)
    out = Image.new("RGBA", (3 * crop.width, crop.height))
    for i, image in enumerate((ref, crop, Image.fromarray(heat))):
        out.paste(image, (i * crop.width, 0))
    out.save(args.output)
    print(f"Landmark RMS: {rms:.2f} reference px; scale {scale:.4f}; "
          f"opaque overlap {valid.sum()}/{valid.size}; mean absolute RGB difference {diff[valid].mean():.2f}")


if __name__ == "__main__":
    main()
