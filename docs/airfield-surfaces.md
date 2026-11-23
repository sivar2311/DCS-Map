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

## 2026-11-23: materials, block header, airfield textures (continued)

- **Material table of surface5** (`tools/research/surface5_materials.py`): right after the decal name catalogue
  (`village_frg_05`, `yellow`), `u32 count` (385 on GermanyColdWar), entries `u32 2, str category, str name,
  u32 nprops, nprops × (str key, u32 0, u32 nvalues, nvalues × str value), i32 -1`. Examples: 0/1
  `RunwayOnlay5.1` (1: `paletteTexture fabricPalette.tif`, `USE_PALETTE`); 136 `OnlayMarks5.1`
  (`specularTexture tiremark_dirtmask.mr.tif`); 266–384 `Runway5.1` with `overlayTexture <airfield>.bmp` and
  `shaderDefine APPLY_AUTOMAPPED_OPACITY` or empty (EDDH: 377 / 378 `hamburg.bmp`).
- **Block header after the category** (`surface5_runway_blocks.py`): `str category, str name, u32 0,
  u32 material index, u32 ?, u16 ?, f32[6] local box`; the block translation is the matrix before it.
  EDDH: four `Runway5.1` blocks (materials 377/378) at translation (-61440, 0, -692224), plus
  `RunwayOnlay5.1` (materials 0, 1) and `OnlayMarks5.1` (136). The same blocks repeat for coarser tiles.
- **The airfield texture is the pavement plan** (`surface5_overlay_fit2.py`): `hamburg.bmp.dds` (1024²) fits
  the EDDH `Runway5.1` triangles with IoU 0.75 at a rotation of 39.75°, ≈ 3.65 m/px, no mirror (image: col =
  z east, row = −x north, then rotated). With `APPLY_AUTOMAPPED_OPACITY` it is an opacity mask; its content is
  the same area as the surface5 pavement. Where DCS stores this automapping is not found (not in the
  726 parameter entries without U/V bounds; those are 0.5-centred decal frames).
- **Per-vertex `materialParamsIndex`** (93 distinct entries in the EDDH block): none of row / column /
  inverse products with local, world or flattened positions lands in the entry bounds, and no entry within
  ±200 of the index does either (`surface5_param_match.py`). `borderUV` is not linear in the position (fit
  error 45 / 4929) – a band coordinate (u ≈ 0.73…0.99 across the edge, v along it).

Consequence: the airfield texture itself adds nothing a pavement fill does not already show; the DCS look
(asphalt/concrete fabrics, markings) depends on the fabric textures (`fabric.afb_*`) and the `RunwayOnlay5.1`
markings, whose UV mapping (per-vertex parameter entries) is the remaining key question.

## 2026-11-23 (afternoon): U/V search, results so far

- **No DCS shader sources for the terrain**: `Bazar/shaders` has only engine/effect `.fx`/`.hlsl`; nothing
  mentions `parametricUVW`, `borderUV`, `materialParamsIndex` or `overlayTexture` (terrain shaders are compiled
  or packed). The formula has to be found from the data.
- **Whole-table search** (`surface5_param_global.py`, writes `params.npz`): for EDDH `Runway5.1` vertices the
  entries whose bounds contain M·p are generic large-bound entries (≈ 200 local / 4 world hits, unrelated to
  the referenced index). Mapping the bounds back through the referenced entries (`surface5_param_where.py`)
  gives footprints km away from the vertices; spans do not match either (`surface5_param_offset.py`).
  `borderUV` as input does not work (`surface5_param_borderuv.py`).
- **Runway5.1 tangents are exactly (1,0,0) / (0,0,1)** for every vertex: the surface texture is most likely a
  world-planar projection (U/V = position × tiling), i.e. `parametricUVW` = local position *is* the mapping.
  The parameter entries with small bounds (e.g. 0.117–0.120 × 0.860–0.861) then look like sub-rectangles of
  an atlas (wear / dirt / crack masks, `!cracksmask`, `!dirtmask`), not the main U/V. Not proven.
- **`SplatmapUnique5.1` blocks** carry explicit `mainTexCoord`, `closeup0..4TexCoord` (+ tangents) and
  `materialParamsIndex`; their explicit U/V are tiling values (−12.8…6.7) unrelated to the entry bounds
  (`surface5_unique_uv.py`).
- **Marking blocks** (`surface5_onlay_block.py`): `RunwayOnlay5.1` has `P` (positions), `N`, `offset`,
  `parametricUVW` = **decal-local metres** (e.g. −4.57…1.63), rotated tangents (0.951, 0, −0.309),
  `baseIndex`, `materialParamsIndex` (low numbers: 1534), `assetIndex` (3380), `TRI`.
  `OnlayMarks5.1` (tyre marks): quads with `parametricUVW` (±8, 0, 0…52.5) = a 16 × 52.5 m decal; entry 3678:
  matrix `u = 0.1995·x − 0.478`, `v = −0.2346·y + 0.704`, `w = −z`, bounds U 0…0.5, V 0.296…1.0. The decal
  data holds its length in the third component while the matrix reads the second for V, and the U range only
  fits 2.5 m of the 16 m width → the convention (axis order, units, or which entry) is still not right.
- Ideas not yet tried: entry index relative to a per-material base (onlay indices are small, runway indices
  ~117 k); `assetIndex` (decal asset table?) for `RunwayOnlay5.1`; checking the hypothesis "planar
  projection" visually by drawing `fabric.afb_asphalt*.tif` world-mapped over EDDH and comparing with the
  owner's ME screenshots; locating `fabric.*` and marking textures in `vfsTextures/*.zip`.

## 2026-11-23 (evening): textures found, planar test drawn

- **Textures** (`vfsTextures/`): `Fabric.zip` (216 files) with `!fabric.lua` (an ordered list `array = { … }` of
  the fabric/decal textures, likely the palette order), `fabric.afb_asphalt*.tif.dds`, `fabric.afb_concrete*`,
  the marking trim sheet `fabric.afb_marking.tif.dds` (512², vertical strips: white, yellow, black/yellow,
  red, dashed …), `fabric.afb_tire_tracks`, `tiremark_dirtmask`; `Palettes.zip/fabricpalette.tif` (32 × 50 RGB);
  `Fabric.mr/.nm/.si.zip` (material, normal, self-illum maps). `TaxiwaysTextures.zip/rwy_point_*.bmp` are
  icons (aircraft symbol), not markings.
- **Planar test** (`surface5_render_test.py`, scratch images `render_small.png`, `coverage.png`,
  `crop_thr.png`): EDDH `Runway5.1` triangles with `fabric.afb_asphalt` world-planar (16 m per tile) give a
  plausible asphalt surface over the whole pavement.
- **Decal geometry is right**: `RunwayOnlay5.1` triangles (drawn at their `P`) sit exactly where the ME shows
  runway markings (threshold, touchdown zone pairs, stand marks); `OnlayMarks5.1` (material 136, tyre marks)
  follow the taxiway centre lines.
- **Decal U/V still wrong**: with `[U, V, W] = [p0, p2, p1] @ M` wrapped into the entry bounds and the marking
  atlas, the touchdown zone pairs come out as mixed coloured strips instead of white bars. Either the texture
  is not `fabric.afb_marking` (palette / `assetIndex` decide), or the U/V rule is still off. For the tyre
  marks this rule gives a plausible ≈ 3 m repeat.
- White runway edge lines and yellow taxiway centre lines of the ME are probably part of `Runway5.1` itself:
  `borderUV` (u ≈ 0.73…0.99 across the edge band) would select an edge strip of the trim sheet.

## 2026-11-23 (night): export definitions and asset library

- `misc/materials.lma.lua` (plain Lua) defines every export material with its texture parameters and vertex
  streams; for `Runway5.1` five UV manifolds (`fabric`, `cracksMask`, `decal`, `dirtMask`, `overlay`), for
  `RunwayOnlay5.1` three (`fabricUV`, `fabricNormalUV`, `specularUV`) plus palette props, for `OnlayMarks5.1`
  two; `MeshAssetManifold5` has `xyz2uvw` (FLOAT16) – the parameter entries are xyz→uvw manifolds.
  Textures come from texture arrays (`!fabric` = `Fabric.zip/!fabric.lua` order). Full excerpt: handover.
- `misc/assets.assets` (`lAssetFile2.0`, 3,141 assets) holds the decal/marking assets (`AirfieldDecals`,
  `markingRunway`, `markingLetters`, `markingTaxiway`, `taxiwayStands`, `skidMarks` …) with meshes
  (`parametricUVW`, `materialManifold[0..7]`, `materialParamsIndex`, U/V bounds); `assets_dump.py`.
- Test "entry = materialParamsIndex + k for manifold k" (`surface5_manifolds.py`): fails; the steps between
  distinct indices of one block vary (1, 3, 4, 5, 7, 13, 17), so the number of entries per vertex group is
  not a fixed 5.

## 2026-11-23 (late): asset meshes and the bounds criterion

- **Asset mesh layout** (`assets_mesh.py` is unfinished; raw dump in the session): indexed polygon mesh with
  f64 values; streams `parametricUVW` (fmt 3, f64×3 per vertex: `asphalt_crack_01` = rectangle
  ±0.4048 × ±1.0975 m), `parametricTangent/Binormal`, `materialManifold[0..2]` (f64 per face-vertex, all
  6357 here), `materialParamsIndex` (0), `lsa5point`; material `asphalt_cracks_material` (`RunwayOnlay5.1`,
  `onlay = true`, `priorBias`, `shaderDefine USE_PARAMETRIC_UVW`).
- **assets.assets has its own parameter table** (`assets_params.py`): 8,791 entries (same entry layout as
  surface5) right before B. Entry 6357 is a full 3D rotation/scale (e.g. rows (0.0975, 0.0188, −0.157),
  (0.0219, −0.092, 0.312), (−0.009, −0.034, −0.937), translation (−1.21, 0.97, 7.83)); applied to the
  asset's `parametricUVW` it gives U ≈ −1.2…−1.26, V ≈ 0.92…1.0, W ≈ 6.7…8.9, bounds U −0.78…−0.18,
  V 0.37…0.57 – again outside.
- **Positions as input** for the onlay blocks (`surface5_onlay_p.py`, `P` local / world): 0 vertices inside
  the bounds; `parametricUVW` reaches only 132/2260 and 30–60/2706 in two blocks.
- **Conclusion**: across all tests, mapped vertices practically never fall inside the `minU…maxV` bounds,
  even where the visual result is plausible (tyre marks). The bounds are therefore probably **not** the U/V
  range of the mapped vertices (perhaps the region in the *source* scene or a mip/atlas hint), and
  "inside the bounds" is not a valid test. Further U/V work must be judged visually (render a decal with a
  candidate rule and compare with the ME), e.g. one `markingRunway` asset at the EDDH threshold.

## 2026-11-23 (end of day): texture selection still open

- `assetIndex` belongs to another block in the same descriptor range (115 values, all 3380 = asset name
  `_eu_02` from the catalogue, `surface5_decal_names.py` now parses it forward correctly); the
  `RunwayOnlay5.1` blocks themselves have no asset index. The descriptor range between two category names
  can contain the fields of several blocks – a proper block delimiter is still needed for a reader.
- The extra `f64[6]` of every parameter entry are zero (sample of 7,968 entries).
- The W translation of the entries (`surface5_entry_w.py`) is not a texture-array slice: RunwayOnlay
  −17.4, −17.6, 0, −15.5, 3.0 …; OnlayMarks 0, −2.4, 3.0; Runway ±53.6, ±245.3, 23.0.
- So which texture of the `!fabric` array a decal vertex uses is still unknown (not in the entry, not in the
  block material, not in `assetIndex`). Remaining candidates: the `materialIndex`/`colorIndex` of the
  source asset materials in `assets.assets` (e.g. `asphalt_cracks_material`), and the export pre-processors
  named in `materials.lma.lua` (`paletteVRunway51`, `paletteURandomize`, `baseColorRunway51`).
