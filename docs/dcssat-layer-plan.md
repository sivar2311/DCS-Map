# Plan: Mission Editor SAT layer parity

`dcssat` should reproduce the visible DCS Mission Editor SAT view from the
installed terrain, not from screenshots or the approximate `satellite` renderer.
Screenshots are local comparison references, never runtime inputs. A layer is
ready only when its source data, placement, draw order and zoom behaviour are
verified. A pixel-identical match is a goal, not a claim: the editor's shaders,
filtering and lighting may introduce differences.

## 1. Establish a repeatable reference

- Use the existing EDDH screenshot series at overview, approach and threshold
  scales. Add matching Mission Editor captures at Kastrup, Damascus and Batumi
  with recorded zoom/scale, season and enabled overlays. Include a coastline,
  a town, forest and open terrain. Keep the DCS interface and mission markers
  out of imagery comparisons.
- Align each image using `compare_dcs_sat.py`, record alignment error and crop
  bounds, and compare by region (pavement, roofs, roads, shoreline, vegetation)
  as well as by the whole frame. Treat JPEG artefacts and alignment error as
  limitations, not as shader differences. Save before/after previews per layer.
- Keep a switch in the offline preview to render a single layer or a cumulative
  stack. Derive the true draw order and zoom transitions from references rather
  than assuming the order below.

## 2. Finish ground and airfield materials

- **Ground:** verify mip selection, filtering, transitions between resolutions
  and the season used by the editor. Compare the colour clipmap and Caucasus
  virtual-texture paths. At close zoom, first determine which surface material
  or splat layers provide detail that the base imagery does not contain.
- **Airfields:** integrate the verified modern diffuse pass in the Rust preview
  first. Secure block boundaries and check shared edges. Add the per-airfield
  opacity and transition masks, then the relevant crack, dirt and overlay
  textures; verify their UVs and blend rules at EDDH, Kastrup and Damascus.
  The source and existing checks are described in [airfield-surfaces.md](airfield-surfaces.md).
- **Legacy airfields:** resolve the older parametric bindings and the explicit
  UV/texture-index layout independently at Batumi. Dispatch by validated block
  records and streams, not terrain names. A missing or unsupported block must
  not fall back to viewer-coloured pavement in the authentic render pass.

## 3. Reconstruct the remaining scene layers

| Layer | Investigate first | Visual check |
|---|---|---|
| Roads and rail | Compare `surface5` road/onlay geometry and its material bindings with the `rn4` network. Establish which source draws the visible roads and tracks; use actual materials and UVs, not fixed-width viewer strokes. | Junctions, bridge decks, rail crossings and transitions at a town and near EDDH. |
| Buildings and other objects | Use `scn5` placements to resolve DCS models and materials. Check whether SAT displays full models, dedicated LODs or proxies before implementing roofs, yards and shadows. | An EDDH neighbourhood and a terminal/apron at two zoom levels, including roof colour, footprint and orientation. |
| Forest and individual trees | Establish how the installed surface-detail data and scene instances encode placement, species and LOD. Do not reuse generated crowns as DCS data. | Forest edge, sparse trees, parks and field boundaries, with and without the layer. |
| Water and shorelines | Separate baked water colour from `Sea`, river, lake and breaking-wave surfaces. Resolve masks and material blending at coasts and rivers before approximating shader effects. | Batumi shoreline, Kastrup coast and Hamburg/Elbe; compare water interiors and edge transitions separately. |

Build these as independent passes. In each case, start by rendering a known
patch offline with the original data, compare it against SAT, then generalize
the reader and renderer. If a terrain has no verified source for a pass, leave
that pass out and report the coverage gap.

Transport progress: [road and rail surface geometry](transport-surfaces.md)
is decoded in an offline diagnostic on GermanyColdWar and Caucasus. An
experimental original-texture pass reproduces continuous EDDH village roads;
the DCS blend and colour match are still open.

Object progress: the [scenery probe](scenery-objects.md) renders original
bridge and house meshes from `.ref` at their `scn5` placements. Vegetation
uses a distinct model format; the same preview can now draw static bark
and foliage for the verified birch and poplar records.
Discover all placements, model records, material slots and texture archives
from installed data. Do not use presets or map-specific object or texture
lists. Support new export formats at the reader level and report unsupported
or ambiguous data. An asset being found does not establish its shader
semantics: validate the used texture layers, UV streams and LOD rules
before enabling the complete pass.

## 4. Integrate and check the complete stack

- Enable verified passes in `dcssat` one at a time. Keep the separate
  `satellite` style and its approximations unchanged. Check tile seams,
  overlapping geometry, zoom transitions, missing data and render/cache cost.
- Treat labels, airfield symbols and mission graphics as a separate UI pass.
  Compare them only after the background passes are validated; don't bake them
  into terrain tiles.
- Call out remaining shader and rendering differences explicitly. Claim parity
  only for the layers, zooms and terrains actually checked against DCS.

**First implementation milestone:** the modern textured runway pass is available
in the Rust `satellite_preview --runway-materials` mode, independently of the
approximate scenery. Verify pavement masks at EDDH next, then compare Kastrup
and Damascus against DCS before enabling it in the viewer. Investigate Batumi's
legacy format as a separate compatibility task.
