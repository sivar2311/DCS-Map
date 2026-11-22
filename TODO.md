# TODO: DCS Map Viewer

- [ ] **Names without a preset** (port plan phase 6): fallback chain preset → `beacons.lua` / `radio.lua` → kneeboard
      file names of the terrain → internal name; export a preset proposal users can submit.
- [ ] **Test on a computer without Python and without the generator** (release folder `dist/`).
- [ ] Fallback to `%LOCALAPPDATA%` when the exe folder is not writable: not tried yet.
- [ ] Airfield layer: checked on GermanyColdWar only (other maps, grass strips).
- [ ] CLI commands for agents in the same exe (`render-area`, `sample`, `charts`), decided earlier.
- [ ] Localizer / glide slope symbols were removed (feather arrows wrong); redo when the geometry is clear.
- [ ] Cache management: "Cache leeren" in the settings (the cache grows with every year tried).
- [ ] Thumbnails are SVGs (0.6-5 MB): if scrolling stutters, write small preview PNGs when drawing.
- [ ] Compare the SVG display in the viewer with the saved resvg PNG on a few sheets.
- [ ] Placeholder for missing codes (`XXXX` or `----`), name and licence of the viewer: owner decisions.
- [ ] **SAT additional surfaces**: identify the Mission Editor's detailed runway materials/markings and other
      surface layers (including water), beyond the colour clipmap ground layer. Hamburg airport coordinates
      visually confirmed by the owner; streets/roof patterns occur in the reconstructed city texture,
      while the airport's finished pavement is absent. Format findings: `docs/clipmaps.md`,
      airfield textures and the open transform/material questions: `docs/airfield-surfaces.md`.
- [ ] **SAT forests**: reader for `surfaceDetails/<Map>.sd5` (forest areas / tree placement) and draw them like
      the single scn5 trees. Buildings, roads and rail are drawn (`src-tauri/src/scenery.rs`).
- [ ] **SAT scenery on other maps**: rn4 layout and scn5 size rule checked on GermanyColdWar (Hamburg) only.
- [ ] **SAT seasons**: default-season directories only for now; add explicit season selection later.
