# Airfield surfaces in the satellite view: findings so far

2026-11-22, work in progress. DCS data is read-only. Nothing on this page is implemented in
the viewer yet; the satellite view itself is committed (`439bd50`) and is not affected.

The colour clipmaps give the base ground only: at Hamburg (EDDH, ME zoom target
`-63317,-692857`) the 4 m texture shows streets and roof patterns, but no finished runway
pavement or markings. Those come from a separate airfield representation, which is what this
page investigates. Test airfield: **Hamburg**, all measurements below are from it.

## Where the airfield textures are

| Source | Content |
|---|---|
| `vfsTextures/Airfields.zip` | 57 textures, one per airfield, DXT5 DDS, named after the internal airfield name (`hamburg.bmp.dds`, 1024×1024) |
| `vfsTextures/TaxiwaysTextures.zip` | 29 material textures (`airfieldtaxiways.bmp.dds`, `stand_*`, `rwy_point_*`) |

Decoded `hamburg.bmp.dds` is a **plan view drawing** of the airfield, not a photographic
texture: thin outline strokes for the taxiway/runway bands, filled areas for the aprons with
the stand hatching. Only two colour classes (background luminance ~79 with 942,389 px,
content 114–127 with 106,187 px = 10.7 % of the texture). Alpha is fully opaque everywhere,
so **coverage cannot come from the texture alpha** — it must come from the geometry.

Content bounding box: rows 8–1018, cols 6–1014 (1011 × 1009 px), i.e. the drawing nearly
fills the whole texture.

## Geometry available today

`AirfieldsTaxiways/Hamburg.rn5` gives the network as polylines (centre lines), edge types
`runway_65m`, `taxiway_22m`, `taxiway_40m`, `taxiway_41m`, `taxiway_61m` (the width is in the
type name). Network extent: 4104 m north–south × 2944 m east–west. The existing charts use
these polylines plus the pavement triangles of `surface5` (TRITYPE bit 32), which is the
pavement *area*, not the markings.

The drawing has more than the polylines (aprons, hatching), so the per-record geometry that
DCS uses is still needed. The overlay file `surface/GermanyColdWar.onlay.sup4`
(`landscape4::lSuperficialFile`, data area begins at `B = 1566448`) is the candidate; see the
open grammar questions below.

## The transform question (scale / rotation / mirror / offset)

Simple, unambiguous facts:

- At 4 m/px the network bbox is 1026 × 736 px — so a 1024² texture fits the network at
  about 4 m/px **only if the drawing were axis-aligned with the network bbox**. The drawing's
  content box is nearly square (1011 × 1009), so the drawing frame is *not* axis-aligned:
  the aspect ratio requires a rotation near 45° and a scale near 4.9 m/px
  ((4104 + 2944) × sin 45° ≈ 4984 m over 1011 px). The drawing's own content is larger than
  the centre lines, so the true scale is ≤ 4.9 m/px.
- The image line angles measured earlier (−68.5°, 9.5°) do not match the rn5 runway angles
  (−31.0°, 71.6°) under any single rotation or mirror, so those detected lines are not the
  runways. Angle matching on single lines is not reliable here.

Fit attempts:

1. **FFT cross-correlation** (`airfit2.py`, `airfit6.py`): best "fit" S = 4.0, 40°, shift
   (353, 373) with score 0.968 — but that score counts only the samples that happened to fall
   inside the texture (6,998 of 31,415). Checked with the whole network: 18 % of the samples
   land on drawing content. **This fit is invalid** (wrap-around plus partial shape).
2. **Distance-tolerant fit with the whole shape** (`airfit7.py`, `airfit8.py`): the shape must
   fit inside the texture without wrapping, then the placement is refined by a translation
   hill-climb against the drawing content. `airfit7.py` (no translation search) gave a mean
   distance of 87 px → no fit. `airfit8.py` (with translation search) is running; its result
   decides whether the texture is a faithful plan view of the rn5 network at all.

Rule before any implementation: the transform must be **confirmed visually** by drawing the
rn5 centre lines over the decoded DDS, and it must hold for more than one airfield (a generic
rule, no Hamburg special case). A correlation peak alone is not evidence.

## `onlay.sup4`: what is established and what is not

Established (read-only observations):

- Header `[0, B)` with `B = 1566448`; class name `landscape4::lSuperficialFile`.
- Attribute descriptor grammar is the same as `crates/dcs-core/src/scn5.rs`: `u32 1`, `u32 len`,
  name, `u16 fmt`, `u16 stride`, `u32 flag`, `u64 size`, `u48 offset` relative to `B`.
- Record blocks are 371 bytes, block names such as `Building`, each block ends with
  `u32 nrecords` (238) and `u32 nattr` (5).
- Group 1 attributes: `P` (fmt 2, stride 12, size 2856, off 27776), one 16-byte attribute
  (size 3808, off 30632), `intensity` (fmt 0, stride 4, off 33488), `omni` (off 34440),
  `materialParamsIndex` (fmt 4, stride 4, off 35392) — 238 records, 5 attributes, 36 bytes/record.
- `P` decodes as 238 f32 coordinate triples, `intensity`/`omni` as f32, `materialParamsIndex`
  as u32. In group 1 all `materialParamsIndex` values are 0.

Not established (open questions):

- The **material name table alignment**: parsing names from 1432725 gives 577 consecutive
  names (`asphalt_light_patch_02`, `asphalt_overlay`, `marking_*`, `motorway_*`, …), but the
  same grammar applied at 1432771 gives 0 names → the alignment must be re-derived before the
  index → texture mapping can be trusted. `misc/materials.lma.lua` does not contain these
  names, so the table is binary-only.
- Which field holds the **polygon points** per record (per triangle), and where the **texture
  coordinates** and the per-record scale/extent are.
- Whether textures are assigned per airfield block or per record.
- The record-block header layout between the name and the first attribute descriptor: the walk
  from 396/423 does not settle it, so block parsing is not reliable yet.

## Multi-airfield survey (2026-11-22)

- `AirfieldsTaxiways` has **454** networks, but `Airfields.zip` has only **57** textures → the
  per-airfield textures cannot cover the map's airfields. After normalizing names
  (lower case, spaces to underscores), 36 of the 57 texture names match an rn5 file name;
  21 have no rn5 counterpart (`afb_over`, `berlin_tempelhof`, `dusseldorf_szczecins`, …).
- Content share per texture varies from ~7 % (Haina, 77,150 px) to 86 % (Bremen, 902,828 px), so
  the textures are not uniform sparse drawings.
- PCA of the drawing content vs. PCA of the network polylines gives different aspect ratios and
  no consistent angle offset (median difference 119°, spread 171° across 18 airfields) → the
  texture content contains more than the rn5 network (aprons, buildings, hatching), so the scale
  cannot be derived from the bounding-box or aspect ratio alone. Only the direct fit against the
  drawing content can settle the transform.

## Already working, and what the open task actually is

The viewer's airfield layer is drawn on a Leaflet canvas renderer, i.e. **above** the tile pane,
so it already appears on top of the satellite style: runway bands (filled black / green dashed
for grass) from zoom 9, designators and taxiways from 11, buildings from 12, stand numbers from 13.
Nothing is missing in the sense of "no airfield is drawn". What is missing is DCS's own painted
airfield look: the vector layer is an approximation, and the per-airfield textures are not used.

Options, in order of cost:

1. **Keep the vector airfield layer over the satellite base** (works today, no format work).
   Optional improvement: fill the pavement area from the `surface5` bit-32 triangles instead of
   the centre-line band polygons, which is the area DCS actually paints.
2. **Use the DCS airfield textures** where they exist (57 for GermanyColdWar): needs the
   transform (scale/rotation/mirror/offset), the per-record geometry, and the material mapping —
   all still open, and it would only cover some airfields, so it cannot be a general rule.
3. Do nothing more for the airfield surfaces and keep the open task documented.

## Not yet done

- Confirm or reject the plan-view hypothesis for EDDH visually (`/tmp/opencode/airoverlay.py`,
  `/mnt/d/clipmap-audit/airtex_fit_overlay.png` is the current attempt, not yet accepted).
- A reader in `crates/dcs-core` for the airfield overlay and drawing in `src-tauri/src/satellite.rs`
  — deliberately postponed until the geometry, the transform and the material mapping are proven.
- Committing: nothing of this investigation is committed; commit only on request.


## Correction (2026-11-22, Windows session): where the runway surfaces really are

**`onlay.sup4` does not hold the runway surfaces.** It is `RadarPointsOnlay5.1`: 3,861 blocks (category
`Building`) with the fields `P`, `N` (f32×3), `intensity`, `omni` (f32) and `materialParamsIndex` (u32, all 0
in the samples); their sizes add up to 591.7 MB of the 591.9 MB data area, i.e. the file is radar reflection
points. The 3,467 names after the blocks (`asphalt_overlay`, `marking_*`, crossings, `village_*`) are a name
catalogue, not geometry. The open questions of the `onlay.sup4` section above are therefore moot.

The runway surfaces are blocks of **`surface/<Map>.surface5`**, next to the `Surface5.0 Land` blocks
(survey of the header, 384 MB): `Runway5.1` (222+ blocks), `RunwayOnlay5.1` (333+), `OnlayMarks5.1`,
`Splatmap5.1` (roads, rail, beaches, crossings), `Lake5.1`, `River`, `Sea5.1`, `Forest`/`Simple5.1`,
`SurfaceVaryHouseLod5.1`. As in sup5, a block's field descriptors precede its category name.

First `Runway5.1` block (header offset 3357410), fields:

| Field | fmt / stride | Content (sample) |
|---|---|---|
| `baseIndex` | 4 / 4 | vertex indices into the preceding `Land` block (15579, 15580, …) |
| `parametricUVW` | 2 / 12 | f32×3, values like the block-local positions (1761.8, 110.7, 3609.6) |
| `parametricTangent`, `parametricBinormal` | 2 / 12 | f32×3 |
| `borderUV` | (some blocks) | |
| `materialParamsIndex` | 4 / 4 | per vertex, large values (96471, 96472) → a global material-parameter table, not yet found |
| `TRI` | 6 / 12 | u32×3, block-local indices |

The materials are listed in `surface/<Map>.tile` (`landscape5::SurfaceTile`): e.g. `RunwayOnlay5.1 Runway`
with `paletteTexture fabricPalette.tif` (`USE_PALETTE`), the marking textures `airfieldtaxiways.bmp`,
`rwy_point_*.bmp`, `stand_*.bmp` (in `vfsTextures/TaxiwaysTextures.zip`), and `Splatmap5.1` materials with
`blendTexture` / `maskTexture` / `normalmapTexture` / `paletteTexture` per crossing or road piece.

Next steps: find the material-parameter table that `materialParamsIndex` points into (texture, UV transform),
then draw `Runway5.1` / `RunwayOnlay5.1` triangles textured in the `dcssat` style.

### Material-parameter table (found, mapping still open)

At the end of the `surface5` header (GermanyColdWar: count `u32 398387` at 277018554, entries up to B):
each entry is `u32 kind` (2), `f64[16]` 4×4 matrix (row vectors; rows 0 and 2 hold a 2D scale/rotation of
about 1/16 m, row 1 `(0, 0, -1, 0)`, row 3 the translation), `f64[6]` zeros, `u32 n` and n string pairs —
almost always `maxU`, `maxV`, `minU`, `minV` as decimal text. Before the table: texture lists such as
`!cracksmask` / `!dirtmask` with their `.tif` variants.

`materialParamsIndex` of the `Runway5.1` vertices indexes this table (first block: 96471, 96472). Applying
the matrix to `parametricUVW` (block-local or with the block translation) does **not** land inside the
entry's U/V bounds yet: solving for the point that would, gives the right z (≈ 3570–3640) but an x about
5,600 m off and a footprint far larger than the 0.05 × 0.2 UV box. So either `parametricUVW` is not the
input of this matrix, or the matrix belongs to a decal frame (cracks / dirt masks) and not to the main
runway texture. Next: compare entries across one whole runway and check `borderUV` blocks.
