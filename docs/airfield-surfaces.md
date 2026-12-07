# DCS airfield surfaces

The Mission Editor SAT view is the visual reference. The Satellite view and
the Rust offline preview (`--runway-materials`) share the diffuse pass
for original DCS pavement, markings and tyre marks.

## Verified format

Airfield surfaces are geometry blocks in `surface/<Map>.surface5`:

| Block | Layer | Position stream |
|---|---|---|
| `Runway5.1` | Pavement | `parametricUVW` |
| `RunwayOnlay5.1` | Paint and other onlays | `P` |
| `OnlayMarks5.1` | Tyre marks | `P` |

Block-local positions are placed using the block translation. The existing Rust
geometry reader is [`runway5.rs`](../crates/dcs-core/src/runway5.rs).
`surface/<Map>.onlay.sup4` contains
radar points, not runway textures. `misc/materials.lma.lua` describes the material
slots and exported streams.

For the verified EDDH diffuse pass, the chain is:

1. Per-vertex `materialParamsIndex` selects a **material binding**, not a UV matrix.
2. The first six-word texture descriptor starting with `(2, 0)` selects a member
   of `!fabric` by its third word. Resolve the member name through the embedded
   texture array and load its `.dds` from `vfsTextures/Fabric.zip`.
3. Manifold slot zero selects the matrix. Compute `[parametricUVW.x, .y, .z, 1] @ matrix`
   per vertex and interpolate U/V across the triangle. The onlay pass uses DDS alpha.

In the checked GermanyColdWar build, the 385-entry material table is followed
by 148,351 bindings at bytes `240237982..277011430`, then ten named texture
arrays ending at byte `277018554`. A binding has tag `1`, one extra word,
counted arrays of `f32[4]`, `f32` and `i32`, counted six-word texture descriptors,
a counted list of manifold indices and one trailing word. The later manifold
table contains 398,387 entries; observed kind `2` stores a 4×4 `f64` matrix,
six additional `f64` values and properties. These offsets and counts are build
observations, not format constants.

| Example at EDDH | Vertex binding | Diffuse member | Manifold |
|---|---:|---|---:|
| Pavement | 117645 | `fabric.afb_asphalt.tif` | 324022 |
| Marking | 1534 | `fabric.afb_marking.tif` | 2484 |
| Tyre mark | 3678 | `tiremark_dirtmask.tif` | 5679 |

Do not clamp or wrap into `minU/maxU/minV/maxV`: those properties are not a
validity test for the interpolated texture coordinates. The per-airfield
`overlayTexture` (e.g. `hamburg.bmp` in `Airfields.zip`) is separate from the
diffuse texture; the material can enable `APPLY_AUTOMAPPED_OPACITY`.
In all four inspected EDDH pavement blocks, the fifth manifold (slot 4,
`overlay` in `materials.lma.lua`) maps the vertices to U/V within `[0, 1]`.
The installed `hamburg.bmp.dds` is 1024×1024 BC3 with constant alpha 255
and varying RGB, so sampling its DDS alpha cannot implement the opacity mask.
The mask's sampled channel, `borderUV` and blend rule still need verification.

## Verified against the Mission Editor

### EDDH threshold 15 at close range

The triangle-window probe at X −59964, Z −691841 (35 m radius) resolved
340/340 candidate vertices. Concrete binding 117801 references
`fabric.afb_concrete_01.tif` (512×512 in `Fabric.zip`, 128×128 in
`Fabric.min.zip`); the full diffuse image already shows the narrow grooves.
The same record binds `cracksmask_01.tif` (1024×1024, with a visible slab grid),
its crack normal map, concrete normal and metalness/roughness maps, sand decal,
and `dirtmask_02.tif`. The first manifold is 324471 for the fabric and the
second is 324491 for the crack mask. The asset bindings are observed; the
exact shader channel/blending rule for the joints remains to be checked.
Native zooms up to 21 are supported by `satellite_preview` and by the viewer's
`satellite` tile layer. The other styles keep their previous zoom limits.

At EDDH runway 05, the offline render aligns with the threshold bars, touchdown
blocks and dark runway streaks in a Mission Editor reference image. Pavement tone,
blend edges and surrounding scenery still differ.

Reproduce with local originals (no DCS data in the repository):

1. Run `tools/research/surface5_param_global.py` from a scratch directory to
   generate `params.npz` for the checked GermanyColdWar build.
2. Run `satellite_preview` with `NO_SCENERY=1`, zoom 13, tile `-2711 244`,
   count `6`, to produce `ground.png`. See [handover.md](handover.md).
3. Capture your own Mission Editor reference of runway 05. Choose at least three corresponding pixel landmarks and a crop for that image and the rendered preview.

```text
python tools/research/render_eddh_materials.py <GermanyColdWar> <params.npz> <ground.png> <materials.png>
python tools/research/compare_dcs_sat.py <reference.jpg> <materials.png> <compare.png> <pair-1> <pair-2> <pair-3> --crop <left> <top> <right> <bottom>
```

The same modern diffuse pass can now be rendered without Python (except for
the visual comparison). It samples the DDS's stored mips and preserves BC3
alpha on marks. Use `15 -10830 991 6` for the threshold 05 close-up:

```text
cargo run --manifest-path src-tauri/Cargo.toml --example satellite_preview -- <GermanyColdWar> <materials.png> 13 -2711 244 6 --runway-materials
```

Alignment residual: 1.93 reference pixels. In the 10,822-pixel runway polygon
(`1027,1173 1050,1190 1485,918 1454,919` in preview coordinates), mean absolute
RGB error was 27.87 for ground only, 22.96 with unfiltered textures, and 19.19
with a generated mip pyramid and trilinear filtering. Across the full crop the
filtered render still scored worse than ground alone (14.33 vs 13.02), so this
is evidence for the runway pass, not for a whole-scene match.

The Rust preview with stored DDS mips scores 19.37 in the same runway polygon
and 14.24 across the full crop. It rendered EDDH at zooms 13 and 15 and
Kastrup and Damascus at zoom 12 without unavailable textures in those windows.
Matching Mission Editor screenshots for Kastrup and Damascus are still needed.

## Remaining work

1. Delimit geometry blocks reliably so descriptors from neighbouring blocks
   cannot be misassigned. The Rust reader currently checks the stream strides
   and lengths against the position stream.
2. Verify the pavement masks, overlay coordinates and blend rules, including
   `borderUV`, `APPLY_AUTOMAPPED_OPACITY` and the additional fabric, crack and
   dirt layers. Preserve the distinction between verified diffuse sampling and
   the full DCS material shader.
3. Check more airfields and terrains against their Mission Editor views.

### Rust reader checks

`runway_material.rs` discovers the verified modern layout by its
`RunwayOnlay5.1` material-list and `!fabric` array records. It validates the
intervening binding records and the manifold stream through the header tail
without hard-coded byte offsets. `runway_materials <surface5> <x> <z> <radius>
[binding ...]` reports the resolved diffuse bindings. In 3,500 m test windows:

| Airfield | Terrain | Resolved vertices |
|---|---|---:|
| Hamburg (EDDH) | GermanyColdWar | 29,335 / 29,335 |
| Kastrup | GermanyColdWar | 147,450 / 147,450 |
| Damascus | Syria | 79,796 / 79,796 |

At EDDH all three example binding IDs above resolve to the same texture and
manifold as the Python probe. The Kastrup and Damascus counts validate data
resolution, not a visual match.

### Caucasus uses a legacy runway export

The reader recognizes export families from the category records, not from
the terrain name. It reports all families found in each file; a single file
can mix exports. Stream validation is still required before decoding a block.
Caucasus has no modern `Runway5.1` / `RunwayOnlay5.1` runway blocks. It has
`OldRunway5.1`, `OldRunwayOnlay5.1`, `Runway5.0` and `RunwayOnlay5.0`. The
inspected `Old...5.1` blocks contain `parametricUVW` and `materialParamsIndex`,
and now resolve through the legacy material table. In the older files the
`!fabric` array can follow other named arrays, so its slot is discovered from
the array order. The Caucasus full-size runway DDS members also require a
larger bounded ZIP read than the modern 512 px DDS members.
An inspected `RunwayOnlay5.0`
block instead supplies explicit `fabricUV` and `fabricTextureIndex` streams;
`Runway5.0` has a separate `MANIFOLDS` stream. `Fabric.zip` is present and
contains asphalt textures. `RunwayOnlay5.0` now resolves explicit UVs and
indices using each block's inline `fabricTexture` list. The four observed
`Runway5.0` pavement records with `MANIFOLDS` remain unsupported.
The legacy onlay and parametric diffuse paths were checked in viewer previews at
Kutaisi, Creech and the Persian Gulf screenshot location.

At Ivalo the modern onlays coexist with `SplatmapUnique5.1` blocks. Their
indexed triangles cover more than the pavement: drawing them as opaque
pavement without the authored blend masks produced false grey surfaces.
The renderer counts but skips these blocks until the masks are supported.
Onlays no longer disable simplified pavement when there is
no decoded pavement block. Class-0 airfield routing edges in `.rn4` are not public roads
and must not be drawn as dark road strokes over the airfield.

For modern archives, the `runway_material_preview` Rust example can export
textured triangles at the same zoom and tile coordinates as `satellite_preview`.
`tools/research/composite_runway_preview.py` composites them over the
ground-only image. This is an offline diffuse preview, not the full ME shader.

Research scripts and earlier experiments are indexed in
[tools/research/README.md](../tools/research/README.md).
