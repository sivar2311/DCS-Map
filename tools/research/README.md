# Research probes (format reverse engineering)

Throw-away Python probes from the 2026-11-22 sessions, kept so that a later agent can repeat the steps.
They are **not** part of the build or the checks. All read the DCS installation read-only; the paths are
hard-coded to `C:/Program Files/DCS World/Mods/terrains/GermanyColdWar` (edit them for another install or map).
Results and interpretation: `docs/clipmaps.md` (rn4, scenery) and `docs/airfield-surfaces.md` (onlay.sup4,
surface5 runway blocks, material-parameter table).

| Script | What it shows |
|---|---|
| `compare_dcs_sat.py` | Aligns a Mission Editor SAT screenshot to a viewer preview from shared pixel landmarks; writes reference, preview and difference side by side |
| `surface5_material_bindings.py` | Parses all material bindings and texture-array names in the checked GermanyColdWar build |
| `render_eddh_materials.py` | Renders original DCS pavement and marking textures at EDDH from the resolved bindings; compare the result using `compare_dcs_sat.py` |
| `composite_runway_preview.py` | Composites textured triangles exported by the Rust `runway_material_preview` example onto matching ground-only tiles |
| `surface5_transport_preview.py` | Shows original road and rail mesh coverage in diagnostic colours using `baseIndex` and `Pbase`; see `docs/transport-surfaces.md` |
| `render_road_splat.py` | Tests original blend, mask and close-up DDS textures on the EDDH road geometry; offline shader hypothesis |
| `render_ref_model.py` | Renders placed original `VaryHouseLod5.1` meshes from `.ref` with their diffuse DDS; bridge and house checks in `docs/scenery-objects.md` |
| `render_terrain_objects.py` | Discovers `scn5` placements, `.ref` model records and material assets automatically; exports an optional material manifest |
| `audit_terrain_objects.py` | Scans the scene model catalogues of all installed terrains, groups unsupported formats and missing inputs, and can render an automatic sample per terrain |
| `rn4_header.py` | rn4 header: class, version, edge type table, half-edge table |
| `rn4_edges.py` | finds edge records statistically in a window; header marker and type byte histogram (basis of `crates/dcs-core/src/rn4.rs`) |
| `onlay_strings.py` | onlay.sup4 header: descriptor names and string frequencies |
| `onlay_names.py` | the 3,467-name catalogue after the blocks |
| `onlay_blocks.py` | onlay.sup4 block attributes (`P`, `N`, `intensity`, `omni`, `materialParamsIndex`); total size = whole file → radar points |
| `surface5_categories.py` | block categories in the surface5 header (Runway5.1, RunwayOnlay5.1, OnlayMarks5.1, Splatmap5.1, …) |
| `surface5_runway_block.py` | fields of the first `Runway5.1` block and the preceding `Land` block |
| `surface5_param_table_start.py` | start of the material-parameter table (count `u32 398387`) and the texture lists before it |
| `surface5_param_entries.py` | first entries: kind, f64[16] matrix, f64[6], U/V bounds |
| `surface5_param_index.py` | builds `mpoffs.pkl` (offset of every entry, written to the current folder); needed by the next two |
| `surface5_uv_test.py` | applies an entry matrix to `parametricUVW` (local and world) → does not match yet |
| `surface5_materials.py` | the surface5 material table (385 entries); argument filters by category, e.g. `Runway` |
| `surface5_runway_blocks.py` | every Runway5.1 / RunwayOnlay5.1 / OnlayMarks5.1 block with material, box, translation; args `x z radius` list blocks near a point (writes `runway_blocks.pkl`) |
| `surface5_eddh_uv.py` | EDDH Runway5.1 block: fields and parameter matrices applied to its vertices |
| `surface5_borderuv.py` | `borderUV` against position (not linear) |
| `surface5_overlay_fit.py` | EDDH triangles over `hamburg.bmp.dds`, 8 axis orientations (`overlay_<k>.png`) |
| `surface5_overlay_fit2.py` | rotation/scale/offset fit of `hamburg.bmp` to the pavement (IoU 0.75 at 39.75°), `fit_best.png` |
| `surface5_param_kinds.py` | entry kinds; the 726 entries without U/V bounds |
| `surface5_param_match.py` | searches entries/conventions that map EDDH vertices into U/V bounds (none found) |
| `surface5_param_global.py` | loads the whole parameter table into `params.npz`; searches all entries for EDDH vertices |
| `surface5_param_where.py` | maps entry bounds back to positions (km away from the vertices) |
| `surface5_param_offset.py` | looks for a constant position offset per axis variant (none) |
| `surface5_param_borderuv.py` | `borderUV` as matrix input (no) |
| `surface5_texcoord_blocks.py` | block categories with explicit texture coordinates (`SplatmapUnique5.1`, `BreakingWaves4.0`) |
| `surface5_unique_uv.py` | explicit `mainTexCoord` vs entry bounds |
| `surface5_onlay_block.py` | fields of EDDH `RunwayOnlay5.1` / `OnlayMarks5.1` blocks and matrix test (args: block offsets 185445285 185446694 185447349) |
| `surface5_decal_names.py` | the asset name catalogue (3,467 names) before the material table; prints given indices |
| `surface5_render_test.py` | software render of EDDH: planar asphalt on Runway5.1, atlas decals on RunwayOnlay5.1 / OnlayMarks5.1 (args: tile metres, m/px, `--coverage`) |
| `assets_dump.py` | strings around a name in `misc/assets.assets` (asset layout) |
| `surface5_manifolds.py` | test "materialParamsIndex + k = manifold k" (fails) |
| `assets_mesh.py` | (unfinished) asset mesh fields; the asset format differs from surface5 descriptors |
| `assets_params.py` | parameter table of `assets.assets` (8,791 entries) and the test on `asphalt_crack_01` |
| `surface5_onlay_p.py` | onlay blocks: entry matrices applied to `P` / `parametricUVW`, bounds test |
| `surface5_entry_w.py` | W translation of the entries used by EDDH blocks (not a texture slice) |
| `surface5_param_props.py` | U/V bounds and matrices of neighbouring entries, tangents/binormals of the runway block |

From the repository root, run probes that write temporary files from the ignored
`scratch/` folder so generated output such as `mpoffs.pkl` stays out of Git:

```sh
mkdir -p scratch
(cd scratch && python ../tools/research/surface5_param_index.py)
```
