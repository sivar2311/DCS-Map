# Changelog

## Unreleased

### Chart editor

- Click a chart thumbnail in the airfield info box or the left-hand airfield selection panel to open that sheet in the editor. Editable thumbnails show a pencil on hover or keyboard focus.
- Use the previous/next buttons or the left/right arrow keys to browse visible GND and PAR sheets. From the airfield info box, navigation stays within that airfield; from the selection panel, it follows all checked airfields in thumbnail order.
- Both editors support drag-to-pan and mouse-wheel zoom. The **− / % / +** controls are at the bottom left. Click the percentage to fit and center the entire sheet at 100%. Zoom and pan do not affect exports.
- **GND:** Show or hide holding-point markers and P-numbers per airfield. The coordinate table requires visible markers; turning the markers back on restores the previous table preference. Hidden standalone tables are skipped in thumbnails, navigation, and exports, and their cross-references are removed. Existing page identifiers and taxiway labels stay unchanged.
- **PAR:** Start with automatically generated apron labels or existing custom labels. Add names, edit them in the list with a double-click or **F2**, or delete the selected name with **Delete**. **Enter** accepts a rename and **Esc** cancels it. A label can have a different position or be hidden on each sheet; renaming or deleting it applies to all sheets. Parking stand numbers and grouping are not edited.
- Changes save automatically and appear in previews and PNG, SVG, and PDF exports. **Reset** restores automatic PAR labeling after confirmation without changing GND preferences. Deleting the last custom label instead leaves PAR deliberately unlabeled.
- GND preferences and PAR customizations are stored separately per airfield under `customizations/` in the viewer data folder. They survive cache rebuilds and move with the data folder. Existing PAR customizations without sheet-specific positions still work.
- **GND layout:** Hiding the coordinate table recenters the airfield and enlarges it where the map frame allows. Holding-point markers can remain visible.
- **PAR layout:** With manual apron labels, the map uses the space freed by the automatic stand table. Stand numbers and radio information remain visible; overview sheets with insets keep their layout to preserve label placement. Both layouts apply to previews and exports.

### Builds

- `npm run build` assigns an increasing release version from the UTC date and a local build counter. On Linux, `npm run build -- --bundles deb` produces a Debian package that can upgrade earlier builds.

### Terrain rendering

- Added a Satellite style using DCS color clipmaps with coarser imagery or land-use fallback for gaps. Caucasus uses its summer virtual textures. Vector terrain uses land-use colors and shading with the same scenery overlays instead of imagery.
- Added zoom-dependent roads, railways, forests, settlements, buildings, trees, and airfield pavement. Static aircraft, vehicles and ships are no longer mistaken for buildings.
- Supported road and rail bridges use their textured models. Supported modern and legacy runways and taxiways use DCS material textures and markings; unsupported airfields retain simplified rendering.
- Improved high-zoom airfield visibility and kept stand numbers visible at deeper zoom levels. The map status bar shows the current zoom.
- Documented the clipmap, airfield-surface, scenery-object and transport formats and added research tools to inspect them.
