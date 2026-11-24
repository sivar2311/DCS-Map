# DCS SAT: placed scenery objects

The offline `tools/research/render_ref_model.py` probe projects original
textured `VaryHouseLod5.1` and static `Speedtree5.1` meshes from terrain
`.ref` archives in top view.
It depth-tests the model's triangles and samples the named diffuse DDS
using the exported `diffuseTexCoord`. This is not wired into `dcssat`.
LOD selection, palette, lighting and full shader behaviour are not yet verified.

## Bridge and houses near EDDH

- `scn5` places `rw_bridge_2line` at `x=-65112.601, z=-693609.699`,
  heading `308.0715889°`. `Models/Bridges/Bridges.ref` contains its mesh,
  and `Models/Bridges/Bridges.texture.zip` the textures. The selected
  textured record has 1,760 vertices and 884 triangles and references
  `rw_bridge_2line.lod1.tif.dds`. The later position and diffuse UV streams
  in this record match the indexed streams expanded in triangle order;
  they are not a missing second mesh. At zoom 15 the rendered structure
  spans the gap between the rail ends without drawing an artificial link.
  The probe has no matching Mission Editor reference at this crossing.
- The same reader resolves `german_07` from `Models/Rural_house/Rural_house.ref`
  and its shared diffuse atlas in `Rural_house.texture.zip`. The mesh has
  329 vertices and 157 triangles. Eleven placements from the EDDH test
  neighbourhood were rendered with their `scn5` headings. The `.ref`
  also provides `paletteV` and `baseColorPacked`; the material names
  `fabricPalette.tif`. The unmodified diffuse atlas is not a complete
  implementation of the house shading. For the tested house record,
  `paletteV` contains `-1`, 1 and 21, and the 50×32 palette has distinct
  colour rows for 1 and 21. The reference shows roof variants that the
  diffuse-only pass cannot reproduce; how DCS samples and combines these
  inputs, including per-instance variation, is still open.

## Individual tree meshes

- `SurfaceDetails/riverbirch.ref` and `PoplarKatsura.ref` contain
  `Speedtree5.1` records. Static records observed with `options=0`
  pair geometry type 0 (bark) and 2 (foliage), each with explicit `P`,
  `diffuseTexCoord` and `TRI`. The probe reads the two diffuse textures
  by material name from the corresponding species ZIP in `vfsTextures`.
  It excludes the billboard records (types 4/5 in the birch sample).
- At EDDH zoom 13 the probe rendered 34 river birches and 33 poplars at
  scene positions and headings. In the aligned screenshot comparison,
  the preview has brighter foliage and does not cover all trees. Wind,
  LOD transitions, palette, ambient occlusion and model scaling are not
  reproduced by this static pass.
- The inspected GermanyColdWar `.sd5` header lists six detail references:
  three kinds of stone, marigold, `anabasis_setifera` and `grass_bush`.
  This is evidence for small decorative detail, not a source of forest
  tree placements in this build. Locate the forest data separately.

Reproduce the bridge on the matching transport preview at zoom 15,
tile `-10841 1014`, count 6:

```text
python tools/research/render_ref_model.py <Bridges.ref> <Bridges.texture.zip> rw_bridge_2line <transport.png> <bridge.png> 15 -10841 1014 -65112.601 -693609.699 308.0715889
```

Use `scnbox ... --model german_07` to report model positions. Supply
additional placements to the renderer with `--instance X Z HEADING`.

## Next checks

1. Compare more house meshes against the aligned EDDH screenshot and
   resolve palette sampling, roof colour and the editor's LOD transitions.
2. Resolve the tree palette, lighting and editor LOD behaviour. Locate
   forest placement separately from the individual `scn5` placements.
3. Port supported, verified formats to Rust before enabling object layers
   in `dcssat`; do not substitute the approximate viewer roofs or crowns.

## Automatic asset and material discovery

`render_terrain_objects.py` takes a terrain directory and viewport, not a
list of objects or a preset. It gets placements from `scn5` through
`scnbox --placements`, locates named model records in installed `.ref`
headers, and resolves the model's material inputs by their actual names.
It prefers the model's companion archive and then searches other archives
of the same terrain, rejecting conflicting candidates rather than guessing.
It never borrows assets from another terrain.

`--manifest <file.json>` records the selected geometry category, exported
streams, material properties and input resolution for each model. For example,
it locates the house's diffuse, palette, self-illumination and specular
inputs separately; it also finds the birch's diffuse, normal, AO, base-colour,
palette and billboard resources. Unresolved inputs such as `normalZ.png`
are reported, not replaced with guessed assets. This is an inventory of the
selected mesh materials, not a verified list of what the SAT shader uses.
Only diffuse colour is rendered today.

On two 512×512 test windows at zoom 13, discovery rendered the diffuse
pass for 583 of 1,295 placements around EDDH (56 models) and 333 of 1,094
around Damascus (20 models). The Damascus count rose from 127 after the
reader accepted static foliage-only meshes (96 Salsola placements) and
stopped dropping the final named record in a `.ref` file (110 lamp bodies).
Billboards and light effects were not added. The counts are raw scene placements, including
small objects and lights; they are not a measure of mission editor parity.
The skipped entries expose unhandled formats and asset paths. New maps
using supported formats must not require presets; other formats or asset
registrations require a generic reader or resolver, never a per-map fix.

For not-yet-rendered `VaryHouse5.1` models, the manifest also inventories the
per-vertex material bindings and resolves texture arrays in their `.ref`
archive. For example, at EDDH binding 81 of `wooden_fence_block4` selects
`fabric.oldwood_lining` and `decal.edera` diffuse, normal and
metalness/roughness inputs. It declares `UV1`–`UV4`; the textures are
not drawn until layer selection and blending have been checked.

## Batch verification across installed terrains

`audit_terrain_objects.py` enumerates installed terrain directories and compares
the whole `scn5` model catalogue with the shipped `.ref` records. With
`--verify` it resolves supported mesh and diffuse texture inputs; with
`--material-assets` it also lists unresolved auxiliary slots separately.
It caches parsed tables per `.ref` archive during the scan. The JSON report
contains per-model evidence and groups gaps by format and resolution status,
including separately tracked light attachments. An `object:` or `subobject:` attachment
name is not an independent mesh.

The legacy `VaryHouseLod4.1` reader uses `P`, `diffuseTexCoord`, and `TRI`
as the modern LOD pass does, but reads named material properties inline
after each category record. This path is selected from the record, not a
map name. `VaryHouse4.1`, `Speedtree4.1`, `TreeInstancer4.1`, other effect
families, and the adjacent `lModels5File` (`.m5`) metadata still need
independent format and rendering verification.

Add both `--satellite-preview <exe>` and `--preview-dir <dir>` to render
a ground/objects sample per terrain. The sampler uses an ILS position where
available and otherwise selects a compact scene node by instance count.
This is a smoke check, not a pixel comparison to the Mission Editor, and
the catalogue counts are distinct model names, not placements.

The asset audit covered all eight installed terrains. The legacy LOD reader
resolved meshes and diffuse asset names for 509 catalogue entries in Caucasus
and 597 in Nevada, where the previous reader resolved none. The binding reader
also accepts the older tag-0 records without the trailing word; this removed
60 binding parse failures in Persian Gulf, but did not by itself make those
models renderable. Resolved diffuse assets do not imply verified shaders,
material layers, attachment transforms, or LOD selection.

```text
python tools/research/audit_terrain_objects.py <DCS/Mods/terrains> <scnbox.exe> <report.json> --material-assets --satellite-preview <satellite_preview.exe> --preview-dir <scratch-dir>
python tools/research/test_ref_objects.py
```

```text
python tools/research/render_terrain_objects.py <terrain> <scnbox.exe> <ground.png> <objects.png> 13 -2710 246 --manifest <materials.json>
```

### Terrain aircraft and attached details

Aircraft shipped as terrain objects follow the same `scn5` placement and
`.ref` model resolution as other objects. They are not treated as buildings
and do not need an aircraft list. At EDDH the apron probe resolves `boeing727`,
`boeing727_svet` and `boeing_747_pan_am` from `Models/Vehicles/Vehicles.ref`.
The latter two include an identity `detail:` reference to the base aircraft;
rendering only the named model draws just the attachment, not the full plane.
The preview follows these first-slot identity attachments within the same
reference archive, rejecting ambiguous targets and cycles. Other attachment
transforms and effects are not implemented.

`--fabric-diffuse` also previews the first fabric layer of a `VaryHouse5.1`
mesh with explicit `UV1` and a consistent triangle binding. This makes the
747's variant geometry visible over its attached base aircraft, but does not
reproduce additional decals, material maps or lighting. It is an offline
preview, not an enabled viewer pass. Aircraft placed by a mission rather
than shipped with the terrain have a different source and are out of this
terrain pass.

For the apron, render tiles at zoom 14, `-5397 487`, count `4`, then run:

```text
python tools/research/render_terrain_objects.py <GermanyColdWar> <scnbox.exe> <apron.png> <aircraft.png> 14 -5397 487 --fabric-diffuse --manifest <materials.json>
```
