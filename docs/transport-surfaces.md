# DCS SAT: road and rail surfaces

The diagnostic preview separates shipped surface geometry from the approximate
`rn4` bands used by `satellite`. It does not draw DCS materials and is not enabled
in `dcssat`.

## Verified geometry

Read the category and name from the file, not the map name. GermanyColdWar
has `Splatmap5.1` records named `Road` and `Rail`; Caucasus has `Road5.1`
records with those names. Both also have `SurfaceVaryHouseLod5.1` records
named `Road`; GermanyColdWar has some named `Rail` as well.

For inspected records, `TRI` indexes the block's `baseIndex` stream. That
stream indexes `Pbase` in the same transform group. `Pbase` can follow the
onlay records: choosing the preceding `Pbase` unconditionally uses another
terrain tile. `parametricUVW` is material-local, not the road position. The
probe checks the decoded local X/Z bounds against the category's box before
projecting the indexed positions to world coordinates.

| Preview | Main road blocks drawn | Main rail blocks drawn | Additional LOD road records drawn | Road records rejected in viewport |
|---|---:|---:|---:|---:|
| EDDH, zoom 13 | 27 | 5 | 0 | 0 |
| Batumi, zoom 8 | 15 | 4 | 4 | 0 |

Several authored boxes are slightly larger than the indexed geometry. Checking
containment rather than equality recovered the four previously rejected EDDH
records and both Batumi records. At EDDH the recovered primary and secondary
road meshes now follow continuous village roads visible in a Mission Editor reference.
This does not establish coverage of every road.
Batumi was checked against ground imagery only, not against a corresponding
Mission Editor screenshot.

## Material evidence and next steps

`misc/materials.lma.lua` describes the `Splatmap5.1` blend and mask textures
and manifold slots 3–7 for five close-up colour textures. EDDH binding 5973
selects lined and unlined asphalt-pavement textures in `!closeuptextures`;
rail bindings 5937–5939 select `railroad.tif`, `railroad_gravel.tif` and
`grass_dry.tif`. The diffuse descriptors examined for these bindings have
prefix `(2, 4)`, not the runway pass's `(2, 0)`.

The block material names the blend and mask DDS members in
`vfsTextures/VectorDataAssets.zip`. The binding's five `(2, 4)` diffuse inputs
resolve through `!closeuptextures` to `vfsTextures/CloseupTextures.zip`. The
new offline probe combines those original inputs for three EDDH materials
(IDs 83, 179 and 185), covering 693 visible triangles. It tests the mask's
alpha and uses manifold 0 for the blend/mask U/V and 3–7 for the diffuse
layers. Ordered and normalized channel blending are hypotheses, not verified
DCS shader rules. The ordered result shows the road layout but is too bright
and noisy; on pixels changed by more than three RGB levels its mean reference
error rises from 20.91 to 23.06. A V flip does not improve that result.

### Filtering check and first rail preview

The probe now has trilinear filtering with a generated mip pyramid. Splat RGBA
components must be downsampled independently: alpha is a fourth weight, not
image opacity, so premultiplying by alpha destroys the RGB weights. On the
same fixed 38,215-pixel EDDH road region, the errors are 20.91 for ground
only, 23.06 for finest-level bilinear ordered blending, 25.02 for trilinear
ordered blending, and 21.94 for trilinear normalized blending. Filtering
does not by itself establish the DCS blend. None of these candidates beats
the ground baseline on that region.

The first textured rail sample draws 483 triangles using `railroad.tif` and
`railroad_gravel.tif`. The `grass_dry.tif` binding has no matching DDS in
the inspected terrain texture ZIPs. The explicit diagnostic
`--missing-on-ground` option substitutes existing ground only for that
missing input; it is not presumed to match DCS. The sample is partial and
does not yet have a matching SAT screenshot of the rail segment.

### Base colours and the rail gap near EDDH

- `CloseupBaseColor.zip/closeup_base_color.tif` is a 40×1 lookup table. Its
  40 entries match the order in `CloseupTextures.zip/!closeuptextures.lua`,
  not the order of the 42-name surface5 array. Join by texture name.
  `Palettes.zip/closeuppalette.tif` is a separate 256×64 texture; the sampled
  road materials do not set the `USE_PALETTE_FOR_*` defines. Do not apply
  that palette indiscriminately.
- The `--base-color --normalized` probe scored 22.24 on the fixed EDDH region
  versus 21.94 for filtered close-up textures and 20.91 for ground alone.
  Substituting the base colours directly does not explain the SAT shading.
- `grass_dry.tif.dds` exists in Kola's close-up archive, but not in the checked
  GermanyColdWar archives or their Lua list. Kola is not a verified dependency
  of GermanyColdWar, so do not borrow its texture. How DCS resolves the
  GermanyColdWar binding remains open.
- At the rail gap, the surface records include `road_motorway` and
  `crossroad_transparent_motorway`. Adding those original materials renders
  the motorway, but does not close the track gap. In the currently decoded
  `rn4` network, the two `rail_main` edges also stop about 24.5 m apart near
  the motorway. `scn5` places `rw_bridge_2line` at x=-65112.601,
  z=-693609.699, heading 308.07°: within one metre of an edge endpoint
  and aligned with the track. The nearby scene also includes
  `viaduct_column_huge`. This identifies the missing bridge as a scene
  object rather than evidence of a missing ground-level rail mesh. Do not
  invent a connector; resolve the model and check its SAT appearance.

Next: determine how DCS combines close-up colour with ground imagery and
resolve the grass binding before enabling the pass in `dcssat`. Investigate
bridge models in the [scenery pass](scenery-objects.md); an offline render now
places the original mesh across this specific gap.

Reproduce the EDDH geometry probe, using the same tiles as the existing
`satellite_preview --runway-materials` example:

```text
python tools/research/surface5_transport_preview.py <GermanyColdWar.surface5> <eddh-preview.png> <transport.png> 13 -2711 244
python tools/research/render_road_splat.py <GermanyColdWar> <params.npz> <eddh-preview.png> <textured.png> 13 -2711 244
python tools/research/render_road_splat.py <GermanyColdWar> <params.npz> <eddh-rail-ground.png> <rail.png> 12 -1360 118 --material 45 --material 88 --material 166 --missing-on-ground
cargo run --manifest-path crates/dcs-core/Cargo.toml --example rn4stat -- <GermanyColdWar.rn4> -65119 -693600 60
cargo run --manifest-path crates/dcs-core/Cargo.toml --example scnbox -- <GermanyColdWar.scn5> -65199 -693680 -65039 -693520 --model rw_bridge_2line
```

The rail ground preview uses zoom 12, tiles `-1360 118`, count `10`.
