//! Live tile renderer.
//! Base styles (opaque): land use, Mission Editor map, topographic, chart, all per terrain triangle
//! (TRITYPE bits, see AGENTS.md) with hillshade from the face normal.
//! Overlays (transparent): vector layers of the Mission Editor map (sup5), drawn with tiny-skia.
//!
//! Tile scheme (Leaflet CRS.Simple, lat = DCS x north, lng = DCS z east):
//! metres per pixel = TOP_MPP / 2^zoom, tile = 256 px; tile (tx, ty) covers
//! z in [tx, tx+1) * 256 * mpp and x in (-(ty+1), -ty] * 256 * mpp.

use dcs_core::sup5::Layer;
use dcs_core::surface::Surface;
use tiny_skia::{FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke, StrokeDash, Transform};

pub const TILE: usize = 256;
/// zoom 0 = 8192 m/px (one tile covers 2097 km); zoom 10 = 8 m/px; MAX_ZOOM 15 = 0.25 m/px.
/// Triangles are rasterised at every zoom, so edges stay sharp; the finest DCS mesh detail is about 1 m.
pub const MAX_ZOOM: u32 = 15;
/// Native close-up tiles for DCS runway materials (~4 mm/px at zoom 21).
pub const DCS_SAT_MAX_ZOOM: u32 = 21;
pub const TOP_MPP: f64 = 8192.0;

/// `satellite`: DCS ground imagery plus drawn scenery and original runway materials.
pub const STYLES: [&str; 6] = ["landuse", "memap", "topo", "chart", "satellite", "vectorsat"];
pub const OVERLAYS: [&str; 8] = dcs_core::sup5::LAYERS;

pub fn mpp(zoom: u32) -> f64 {
    TOP_MPP / (1u64 << zoom) as f64
}

/// tile box in world metres: (x0 south, z0 west, x1 north, z1 east)
pub fn tile_box(zoom: u32, tx: i64, ty: i64) -> (f64, f64, f64, f64, f64) {
    let m = mpp(zoom);
    let z0 = tx as f64 * TILE as f64 * m;
    let x1 = -(ty as f64) * TILE as f64 * m;
    (x1 - TILE as f64 * m, z0, x1, z0 + TILE as f64 * m, m)
}

const WATER: u32 = 0b111;

/// airfield surface (bit 32). Land cover bits do not tell grass from pavement: Caucasus marks its paved
/// runways 32 + 128 (Kutaisi), GermanyColdWar its grass field Uetersen mostly plain 32. Grass airfields
/// are known only from the chart generator (see lib.rs grass_boxes); bit 32 there is drawn as field.
fn paved(t: u32) -> bool {
    t & 32 != 0
}

/// base colour of a triangle for a style; `h` = mean height (m), `sh` = hillshade (0 = shadow, 1 = flat, 1.3 = lit)
fn colour(style: &str, t: u32, h: f64, sh: f64) -> [f32; 3] {
    let water = t & WATER != 0;
    match style {
        "memap" => {
            let c = if water {
                [170., 205., 235.]
            } else if paved(t) {
                [165., 165., 165.]
            } else if t & 64 != 0 {
                [236., 222., 206.]
            } else if t & 1024 != 0 {
                [212., 229., 196.]
            } else {
                [244., 241., 230.]
            };
            let k = if water { 1.0 } else { (0.82 + 0.18 * sh) as f32 };
            [c[0] * k, c[1] * k, c[2] * k]
        }
        "topo" => {
            if water {
                return [160., 200., 235.];
            }
            let c = hypso(h);
            let c = if paved(t) { [150., 150., 150.] } else if t & 64 != 0 { mix(c, [215., 190., 170.], 0.5) } else if t & 1024 != 0 { mix(c, [120., 170., 110.], 0.35) } else { c };
            let k = (0.6 + 0.4 * sh) as f32;
            [c[0] * k, c[1] * k, c[2] * k]
        }
        "chart" => {
            if water {
                [215., 232., 245.]
            } else if paved(t) {
                [170., 170., 170.]
            } else {
                [255., 255., 255.]
            }
        }
        "vectorsat" => {
            let c = if water { [65., 94., 104.] }
                else if paved(t) { [122., 121., 113.] }
                else if t & 1024 != 0 { [75., 97., 63.] }
                else if t & 64 != 0 { [119., 111., 98.] }
                else if t & 512 != 0 { [116., 126., 89.] }
                else { [133., 140., 101.] };
            let k = if water { 1. } else { (0.78 + 0.22 * sh) as f32 };
            c.map(|v| v * k)
        }
        "vector-palette-mask" => {
            let class = if water { 0. } else if paved(t) { 1. }
                else if t & 1024 != 0 { 2. } else if t & 64 != 0 { 3. }
                else if t & 512 != 0 { 4. } else { 5. };
            [class, (100. * sh) as f32, 0.]
        }
        _ => {
            let c = if water {
                [150., 195., 235.] // sea, lake, river
            } else if paved(t) {
                [120., 120., 120.] // runway, apron
            } else if t & 16 != 0 {
                [110., 100., 100.] // rail
            } else if t & 8 != 0 {
                [200., 190., 185.] // road
            } else if t & 64 != 0 {
                [232., 196., 150.] // settlement
            } else if t & 1024 != 0 {
                [120., 165., 105.] // forest
            } else if t & 512 != 0 {
                [200., 205., 160.] // shrub
            } else {
                [236., 232., 205.] // field, meadow, no class
            };
            let k = (0.55 + 0.45 * sh) as f32;
            [c[0] * k, c[1] * k, c[2] * k]
        }
    }
}

fn mix(a: [f32; 3], b: [f32; 3], f: f32) -> [f32; 3] {
    [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f, a[2] + (b[2] - a[2]) * f]
}

/// hypsometric tint
fn hypso(h: f64) -> [f32; 3] {
    const R: [(f64, [f32; 3]); 7] = [
        (-50., [175., 205., 160.]),
        (100., [195., 218., 165.]),
        (400., [228., 228., 175.]),
        (900., [230., 205., 160.]),
        (1600., [205., 175., 145.]),
        (2600., [185., 165., 150.]),
        (4000., [245., 245., 245.]),
    ];
    if h <= R[0].0 {
        return R[0].1;
    }
    for w in R.windows(2) {
        if h <= w[1].0 {
            return mix(w[0].1, w[1].1, ((h - w[0].0) / (w[1].0 - w[0].0)) as f32);
        }
    }
    R[R.len() - 1].1
}

/// contour interval (m) for the topographic style, by metres per pixel
fn contour_step(m: f64) -> Option<f64> {
    match m {
        m if m <= 2.0 => Some(10.0),
        m if m <= 8.0 => Some(20.0),
        m if m <= 32.0 => Some(50.0),
        m if m <= 128.0 => Some(100.0),
        m if m <= 256.0 => Some(250.0),
        _ => None,
    }
}

pub struct Stats {
    pub blocks: usize,
    pub triangles: usize,
}

/// opaque base tile of a style (transparent where the terrain has no data), as premultiplied RGBA
/// `grass`: boxes of grass airfields (see lib.rs grass_boxes); their airfield bit is drawn as field
pub fn render_tile(s: &Surface, grass: &[[f64; 4]], style: &str, zoom: u32, tx: i64, ty: i64) -> (Pixmap, Stats) {
    let (x0, z0, x1, z1, m) = tile_box(zoom, tx, ty);
    let mut buf = vec![0u8; TILE * TILE * 4];
    let mut st = Stats { blocks: 0, triangles: 0 };
    let cstep = if style == "topo" { contour_step(m) } else { None };
    let mut contours: Vec<(f64, f64, f64, f64, bool)> = Vec::new();
    // light from the north-west, 45 deg up (x north, y up, z east)
    let l = {
        let v = [0.5f64, 0.7, -0.5];
        let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        [v[0] / n, v[1] / n, v[2] / n]
    };
    let w = TILE as f64;
    for bl in &s.blocks {
        if bl.maxx < x0 || bl.minx > x1 || bl.maxz < z0 || bl.minz > z1 {
            continue;
        }
        st.blocks += 1;
        let gb: Vec<&[f64; 4]> = grass.iter().filter(|g| !(bl.maxx < g[0] || bl.minx > g[2] || bl.maxz < g[1] || bl.minz > g[3])).collect();
        s.for_each_triangle(bl, |t, p| {
            let t = if t & 32 != 0 && !gb.is_empty() {
                let (cx, cz) = ((p[0][0] + p[1][0] + p[2][0]) / 3., (p[0][2] + p[1][2] + p[2][2]) / 3.);
                if gb.iter().any(|g| cx >= g[0] && cx <= g[2] && cz >= g[1] && cz <= g[3]) { (t & !32) | 128 } else { t }
            } else {
                t
            };
            // pixel coords: px east, py south
            let px = [(p[0][2] - z0) / m, (p[1][2] - z0) / m, (p[2][2] - z0) / m];
            let py = [(x1 - p[0][0]) / m, (x1 - p[1][0]) / m, (x1 - p[2][0]) / m];
            let (minx, maxx) = (px[0].min(px[1]).min(px[2]), px[0].max(px[1]).max(px[2]));
            let (miny, maxy) = (py[0].min(py[1]).min(py[2]), py[0].max(py[1]).max(py[2]));
            if maxx < 0. || maxy < 0. || minx >= w || miny >= w {
                return;
            }
            st.triangles += 1;
            // shading from the face normal
            let a = [p[1][0] - p[0][0], p[1][1] - p[0][1], p[1][2] - p[0][2]];
            let b = [p[2][0] - p[0][0], p[2][1] - p[0][1], p[2][2] - p[0][2]];
            let mut n = [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
            let ln = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-9);
            if n[1] < 0. {
                n = [-n[0], -n[1], -n[2]];
            }
            let sh = ((n[0] * l[0] + n[1] * l[1] + n[2] * l[2]) / ln / l[1]).clamp(0., 1.3);
            let hm = (p[0][1] + p[1][1] + p[2][1]) / 3.;
            let c = colour(style, t, hm, sh);
            let rgb = [c[0].min(255.) as u8, c[1].min(255.) as u8, c[2].min(255.) as u8];
            if let Some(step) = cstep {
                if t & WATER == 0 {
                    contour_segments(p, &px, &py, step, &mut contours);
                }
            }
            let mut put = |x: usize, y: usize| {
                let i = (y * TILE + x) * 4;
                buf[i] = rgb[0];
                buf[i + 1] = rgb[1];
                buf[i + 2] = rgb[2];
                buf[i + 3] = 255;
            };
            if maxx - minx < 1. && maxy - miny < 1. {
                // smaller than a pixel: plot the centroid
                let cx = (px[0] + px[1] + px[2]) / 3.;
                let cy = (py[0] + py[1] + py[2]) / 3.;
                if cx >= 0. && cy >= 0. && cx < w && cy < w {
                    put(cx as usize, cy as usize);
                }
                return;
            }
            // half-space fill, pixel centres
            let area = (px[1] - px[0]) * (py[2] - py[0]) - (px[2] - px[0]) * (py[1] - py[0]);
            if area.abs() < 1e-12 {
                return;
            }
            let ys = miny.max(0.).floor() as usize;
            let ye = (maxy.min(w - 1.)).ceil() as usize;
            let xs = minx.max(0.).floor() as usize;
            let xe = (maxx.min(w - 1.)).ceil() as usize;
            for y in ys..=ye.min(TILE - 1) {
                let fy = y as f64 + 0.5;
                for x in xs..=xe.min(TILE - 1) {
                    let fx = x as f64 + 0.5;
                    let w0 = (px[1] - fx) * (py[2] - fy) - (px[2] - fx) * (py[1] - fy);
                    let w1 = (px[2] - fx) * (py[0] - fy) - (px[0] - fx) * (py[2] - fy);
                    let w2 = (px[0] - fx) * (py[1] - fy) - (px[1] - fx) * (py[0] - fy);
                    if (w0 >= 0. && w1 >= 0. && w2 >= 0.) || (w0 <= 0. && w1 <= 0. && w2 <= 0.) {
                        put(x, y);
                    }
                }
            }
        });
    }
    let mut pm = Pixmap::from_vec(buf, tiny_skia::IntSize::from_wh(TILE as u32, TILE as u32).unwrap()).unwrap();
    if !contours.is_empty() {
        for index in [false, true] {
            let mut pb = PathBuilder::new();
            for &(ax, ay, bx, by, ix) in &contours {
                if ix == index {
                    pb.move_to(ax as f32, ay as f32);
                    pb.line_to(bx as f32, by as f32);
                }
            }
            if let Some(path) = pb.finish() {
                let mut paint = Paint::default();
                paint.set_color_rgba8(110, 80, 50, if index { 170 } else { 90 });
                paint.anti_alias = true;
                let stroke = Stroke { width: if index { 1.1 } else { 0.7 }, ..Default::default() };
                pm.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
            }
        }
    }
    (pm, st)
}

/// contour line pieces of one triangle (pixel coords), every 5th line is an index contour
fn contour_segments(p: &[[f64; 3]; 3], px: &[f64; 3], py: &[f64; 3], step: f64, out: &mut Vec<(f64, f64, f64, f64, bool)>) {
    let h = [p[0][1], p[1][1], p[2][1]];
    let (lo, hi) = (h[0].min(h[1]).min(h[2]), h[0].max(h[1]).max(h[2]));
    let mut k = (lo / step).ceil();
    while k * step <= hi {
        let lv = k * step;
        let mut pts: Vec<(f64, f64)> = Vec::with_capacity(2);
        for (i, j) in [(0usize, 1usize), (1, 2), (2, 0)] {
            let (a, b) = (h[i], h[j]);
            if (a < lv) != (b < lv) {
                let f = (lv - a) / (b - a);
                pts.push((px[i] + (px[j] - px[i]) * f, py[i] + (py[j] - py[i]) * f));
            }
        }
        if pts.len() == 2 {
            out.push((pts[0].0, pts[0].1, pts[1].0, pts[1].1, (k as i64).rem_euclid(5) == 0));
        }
        k += 1.;
    }
}

struct LineStyle {
    rgba: [u8; 4],
    width: f32,
    dash: Option<[f32; 2]>,
    fill: Option<[u8; 4]>,
}

fn overlay_style(layer: &str, color: u32, m: f64) -> LineStyle {
    // lines get a little wider when zoomed in
    let z = if m <= 4.0 { 1.6 } else if m <= 32.0 { 1.25 } else { 1.0 };
    let ls = |rgba: [u8; 4], width: f32, dash: Option<[f32; 2]>| LineStyle { rgba, width: width * z, dash, fill: None };
    match layer {
        "roads" => {
            // highest colour index classes are the major roads on most maps
            if color == 5 { ls([215, 110, 40, 235], 2.0, None) } else { ls([190, 120, 70, 210], 1.1, None) }
        }
        "rail" => ls([60, 60, 60, 230], 1.2, Some([6., 3.])),
        "water" => LineStyle { rgba: [60, 120, 200, 230], width: 1.1 * z, dash: None, fill: Some([140, 185, 230, 220]) },
        "towns" => LineStyle { rgba: [0, 0, 0, 0], width: 0., dash: None, fill: Some([215, 120, 80, 120]) },
        "borders" => ls([170, 30, 140, 230], 2.2, Some([9., 4.])),
        "power" => ls([120, 60, 170, 200], 0.8, None),
        "mgrs" => ls([40, 40, 40, 130], 0.8, None),
        _ => ls([140, 110, 80, 160], 0.7, None),
    }
}

/// transparent overlay tile of one vector layer
pub fn render_overlay(layer: &Layer, name: &str, zoom: u32, tx: i64, ty: i64) -> Pixmap {
    let (x0, z0, x1, z1, m) = tile_box(zoom, tx, ty);
    let mut pm = Pixmap::new(TILE as u32, TILE as u32).unwrap();
    let pad = 3.0 * m;
    let ids = layer.query(x0 - pad, z0 - pad, x1 + pad, z1 + pad);
    let tf = |x: f64, z: f64| (((z - z0) / m) as f32, ((x1 - x) / m) as f32);
    // group shapes of the same colour into one path
    let mut by_colour: std::collections::BTreeMap<u32, (PathBuilder, PathBuilder)> = Default::default();
    for i in ids {
        let s = &layer.shapes[i];
        let e = by_colour.entry(s.color).or_insert_with(|| (PathBuilder::new(), PathBuilder::new()));
        for t in &s.tris {
            let (a, b, c) = (tf(t[0].0, t[0].1), tf(t[1].0, t[1].1), tf(t[2].0, t[2].1));
            e.1.move_to(a.0, a.1);
            e.1.line_to(b.0, b.1);
            e.1.line_to(c.0, c.1);
            e.1.close();
        }
        for sg in &s.segs {
            let (a, b) = (tf(sg[0].0, sg[0].1), tf(sg[1].0, sg[1].1));
            e.0.move_to(a.0, a.1);
            e.0.line_to(b.0, b.1);
        }
    }
    for (colour, (lines, fills)) in by_colour {
        let st = overlay_style(name, colour, m);
        if let (Some(f), Some(path)) = (st.fill, fills.finish()) {
            let mut paint = Paint::default();
            paint.set_color_rgba8(f[0], f[1], f[2], f[3]);
            paint.anti_alias = true;
            pm.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
        }
        if st.width > 0. {
            if let Some(path) = lines.finish() {
                let mut paint = Paint::default();
                paint.set_color_rgba8(st.rgba[0], st.rgba[1], st.rgba[2], st.rgba[3]);
                paint.anti_alias = true;
                let stroke = Stroke {
                    width: st.width,
                    line_cap: LineCap::Round,
                    line_join: LineJoin::Round,
                    dash: st.dash.and_then(|d| StrokeDash::new(vec![d[0], d[1]], 0.)),
                    ..Default::default()
                };
                pm.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
            }
        }
    }
    pm
}

/// PNG of a premultiplied pixmap (fast compression)
pub fn encode_png(pm: &Pixmap) -> Vec<u8> {
    let mut rgba = pm.data().to_vec();
    for px in rgba.chunks_exact_mut(4) {
        let a = px[3] as u32;
        if a > 0 && a < 255 {
            for c in &mut px[..3] {
                *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
    let mut out = Vec::new();
    {
        let mut e = png::Encoder::new(&mut out, TILE as u32, TILE as u32);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        e.set_compression(png::Compression::Fast);
        let mut w = e.write_header().unwrap();
        w.write_image_data(&rgba).unwrap();
    }
    out
}

/// paved airfield area (TRITYPE bit 32, not on grass airfields) of a tile, in tile pixels: the colour clipmaps show
/// the airfields as bare soil, the Mission Editor paints the pavement on top
pub fn pavement_path(s: &Surface, grass: &[[f64; 4]], zoom: u32, tx: i64, ty: i64) -> Option<tiny_skia::Path> {
    tritype_path(s, grass, 32, zoom, tx, ty)
}

/// forest area (TRITYPE bit 1024) of a tile, in tile pixels
pub fn forest_path(s: &Surface, zoom: u32, tx: i64, ty: i64) -> Option<tiny_skia::Path> {
    tritype_path(s, &[], 1024, zoom, tx, ty)
}

fn tritype_path(s: &Surface, grass: &[[f64; 4]], bit: u32, zoom: u32, tx: i64, ty: i64) -> Option<tiny_skia::Path> {
    let (x0, z0, x1, z1, m) = tile_box(zoom, tx, ty);
    let mut pb = PathBuilder::new();
    for bl in &s.blocks {
        if bl.maxx < x0 || bl.minx > x1 || bl.maxz < z0 || bl.minz > z1 {
            continue;
        }
        s.for_each_triangle(bl, |t, p| {
            if t & bit == 0 {
                return;
            }
            let (cx, cz) = ((p[0][0] + p[1][0] + p[2][0]) / 3., (p[0][2] + p[1][2] + p[2][2]) / 3.);
            if !grass.is_empty() && grass.iter().any(|g| cx >= g[0] && cx <= g[2] && cz >= g[1] && cz <= g[3]) {
                return;
            }
            let pt = |k: usize| (((p[k][2] - z0) / m) as f32, ((x1 - p[k][0]) / m) as f32);
            let (a, b, c) = (pt(0), pt(1), pt(2));
            if a.0.max(b.0).max(c.0) < 0. || a.1.max(b.1).max(c.1) < 0. || a.0.min(b.0).min(c.0) > 256. || a.1.min(b.1).min(c.1) > 256. {
                return;
            }
            pb.move_to(a.0, a.1);
            pb.line_to(b.0, b.1);
            pb.line_to(c.0, c.1);
            pb.close();
        });
    }
    pb.finish()
}
