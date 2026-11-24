"""Draw a runway_material_preview JSONL over matching ground-only tiles."""
import argparse
from functools import lru_cache
import io
import json
from pathlib import Path
import zipfile

import numpy as np
from PIL import Image

from render_eddh_materials import draw


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("fabric", type=Path, help="terrain vfsTextures/Fabric.zip")
    p.add_argument("triangles", type=Path)
    p.add_argument("ground")
    p.add_argument("output")
    args = p.parse_args()
    with Image.open(args.ground) as bg:
        image = np.array(bg.convert("RGB"))
    with zipfile.ZipFile(args.fabric) as archive, args.triangles.open() as rows:
        members = {n.lower(): n for n in archive.namelist()}

        @lru_cache(None)
        def texture(name):
            member = members.get((name + ".dds").lower())
            if member is None:
                return None
            with Image.open(io.BytesIO(archive.read(member))) as dds:
                tex = dds.convert("RGBA")
            mips = [np.asarray(tex)]
            while max(tex.size) > 1:
                tex = tex.resize(tuple(max(1, s // 2) for s in tex.size), Image.Resampling.BOX)
                mips.append(np.asarray(tex))
            return mips

        missing = set()
        count = 0
        for row in rows:
            opaque, name, points, uv = json.loads(row)
            mips = texture(name)
            if mips is None:
                missing.add(name)
                continue
            draw(image, np.asarray(points), np.asarray(uv), mips, opaque, nearest=False)
            count += 1
    if count == 0:
        p.error("no textured triangles")
    Image.fromarray(image).save(args.output)
    print(f"{count} textured triangle candidates; missing DDS files: {sorted(missing)}")


if __name__ == "__main__":
    main()
