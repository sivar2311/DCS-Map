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
