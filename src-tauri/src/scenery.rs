//! Scenery drawn over the satellite ground: roads and rail of `roads/<Map>.rn4`, buildings and trees of
//! `Scenes/<Map>.scn5`.
//! The colour clipmaps contain the bare ground only (the finer 1 m patches carry no houses at all), the Mission
//! Editor draws the scene objects on top. Generic rules from the model bounding box, no per-model tables:
//! - tree: the model name is a tree species of `surfaceDetails/*.ref` → round crown
//! - building: at least 2.5 m high, both sides at least 2.5 m, 10 m², reaching below ground or named like a
//!   building (chart rule) → rotated footprint, roof colour, shadow
//! Lights, fences, poles and small objects fail the size rule; aircraft, vehicles and ships stand on the ground.
//! Airfields: DCS's own runway blocks of surface5 (`dcs_core::runway5`): `Runway5.1` triangles with the DCS
//! asphalt texture `Fabric.zip/fabric.afb_asphalt` projected world-planar (16 m per repeat, assumed), the
//! marking (`RunwayOnlay5.1`) and tyre-mark (`OnlayMarks5.1`) triangles in fixed colours, because their real
//! texture and U/V are not decoded yet. Without such blocks: the older pavement + rn5 band drawing.

use dcs_core::rn4::Network;
use dcs_core::scn5::Scene;
use crate::{object_pass, runway_pass};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, Stroke, Transform};

pub struct Scenery {
    scene: Scene,
    terrain: PathBuf,
    bridges: OnceLock<Option<object_pass::Objects>>,
    roads: Option<Network>,
    /// runway and taxiway edges of `AirfieldsTaxiways/*.rn5` (fallback without runway blocks)
    paths: Vec<AfEdge>,
    /// DCS runway surface blocks of surface5
    runways: Option<dcs_core::runway5::Runways>,
    /// DCS asphalt texture
    asphalt: Option<Pixmap>,
    /// model index -> kind
    kinds: Vec<Kind>,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    None,
    Tree,
    Building,
    Bridge,
}

/// finest metres per pixel at which scenery is still drawn (zoom 11 and closer)
pub const MAX_MPP: f64 = 4.0;
/// Overview tiers, starting at zoom 8. Keep the detailed threshold separate.
pub const OVERVIEW_MAX_MPP: f64 = 32.0;

fn tree_species(terrain: &Path) -> HashSet<String> {
    std::fs::read_dir(terrain.join("surfaceDetails"))
        .map(|rd| {
            rd.flatten()
                .filter_map(|e| {
                    let p = e.path();
                    (p.extension()?.to_str()?.eq_ignore_ascii_case("ref")).then(|| p.file_stem()?.to_str().map(|s| s.to_lowercase()))?
                })
                .collect()
        })
        .unwrap_or_default()
}

impl Scenery {
    pub fn open(terrain: &Path) -> Option<Self> {
        let name = terrain.file_name()?.to_str()?;
        let scene = Scene::open(&terrain.join("Scenes").join(format!("{name}.scn5"))).ok()?;
        let trees = tree_species(terrain);
        // Exported vehicle bounds can extend below ground (e.g. wheel or
        // collision geometry). Do not turn aircraft bounds into roofs.
        let excl = regex::Regex::new(
            r"fence|wall|barrier|car_shader|telebridge|^(?:sign|traffic_light)_|^(?:boeing|airbus|airplane|aircraft)(?:[0-9_ -]|$)",
        ).unwrap();
        let kinds = scene
            .names
            .iter()
            .enumerate()
            .map(|(i, n)| {
                let n = n.to_lowercase();
                if n.contains('@') {
                    return Kind::None;
                }
                if object_pass::is_transport_bridge(&n) {
                    return Kind::Bridge;
                }
                if trees.contains(&n) {
                    return Kind::Tree;
                }
                let Some(b) = scene.bbox.get(i) else { return Kind::None };
                let (w, h, d) = (b[3] - b[0], b[4] - b[1], b[5] - b[2]);
                if !(h >= 2.5 && w >= 2.5 && d >= 2.5 && w * d >= 10.0) || excl.is_match(&n) {
                    return Kind::None;
                }
                // a model standing on the ground (box bottom at 0) is an object, not a building: aircraft,
                // vehicles, ships, cranes; buildings reach below ground. Such a model is a building only by its
                // name (the chart generator's building rule)
                let on_ground = b[1] > -0.05;
                if !on_ground || dcs_charts::extract::building_rx().is_match(&n) { Kind::Building } else { Kind::None }
            })
            .collect();
        let roads = dcs_core::rn4::read(&terrain.join("roads").join(format!("{name}.rn4"))).ok();
        let paths = airfield_edges(terrain);
        let runways = dcs_core::runway5::Runways::open(&terrain.join("surface").join(format!("{name}.surface5"))).ok().filter(|r| !r.blocks.is_empty());
        let asphalt = dcs_core::vfs::zip_member(&terrain.join("vfsTextures").join("Fabric.zip"), "fabric.afb_asphalt.tif.dds")
            .and_then(|d| dcs_core::vfs::dds_dxt5_rgb(&d))
            .ok()
            .and_then(|(w, h, rgb)| {
                let mut pm = Pixmap::new(w as u32, h as u32)?;
                for (o, i) in pm.data_mut().chunks_exact_mut(4).zip(rgb.chunks_exact(3)) {
                    o.copy_from_slice(&[i[0], i[1], i[2], 255]);
                }
                Some(pm)
            });
        Some(Scenery { scene, terrain: terrain.to_owned(), bridges: OnceLock::new(), roads, paths, runways, asphalt, kinds })
    }

    /// Overview settlement contours derived from the same building placements
    /// as the detailed roofs. The fixed world grid keeps adjacent tiles aligned.
    fn draw_settlements(&self, pm: &mut Pixmap, west: f64, north: f64, m: f64) {
        let cell = (m * 3.0).max(24.0);
        let (south, east) = (north - pm.height() as f64 * m, west + pm.width() as f64 * m);
        let grid = |v: f64| (v / cell).floor() as i64;
        let mut counts = std::collections::HashMap::<(i64, i64), u32>::new();
        for (id, x, z, _) in self.scene.query_idx(south - 2.0 * cell, west - 2.0 * cell,
                                                   north + 2.0 * cell, east + 2.0 * cell) {
            if matches!(self.kinds.get(id), Some(Kind::Building)) {
                *counts.entry((grid(x), grid(z))).or_default() += 1;
            }
        }
        let mut paint = Paint::default();
        paint.set_color_rgba8(116, 109, 98, 115);
        for x in grid(south)..=grid(north) {
            for z in grid(west)..=grid(east) {
                let own = counts.get(&(x, z)).copied().unwrap_or(0);
                let mut nearby = 0;
                let mut occupied = 0;
                for (dx, dz) in [(-1,0), (1,0), (0,-1), (0,1)] {
                    let n = counts.get(&(x + dx, z + dz)).copied().unwrap_or(0);
                    nearby += n;
                    occupied += u32::from(n > 0);
                }
                // Join adjacent built-up cells and fill small gaps, not isolated buildings.
                if !(own >= 3 || (own > 0 && own + nearby >= 3) || (own == 0 && occupied >= 3)) {
                    continue;
                }
                if let Some(rect) = tiny_skia::Rect::from_xywh(
                    ((z as f64 * cell - west) / m) as f32,
                    ((north - (x + 1) as f64 * cell) / m) as f32,
                    (cell / m) as f32, (cell / m) as f32,
                ) {
                    pm.fill_rect(rect, &paint, Transform::identity(), None);
                }
            }
        }
    }

    /// draw onto a tile covering (x0 south, z0 west, x1 north, z1 east) at m metres per pixel
    /// `pavement`: paved airfield area of the tile (surface5), filled as concrete; runway and taxiway colours and
    /// markings are kept inside it (the rn5 type widths include the shoulders)
    /// `forest`: forest area of the tile (surface5 bit 1024), filled with a canopy of generated crowns
    pub fn draw(&self, pm: &mut Pixmap, pavement: Option<&tiny_skia::Path>, forest: Option<&tiny_skia::Path>, x0: f64, z0: f64, x1: f64, z1: f64, m: f64, runway_materials: impl FnOnce(&mut Pixmap) -> bool) {
        if m > OVERVIEW_MAX_MPP {
            return;
        }
        let detailed = m <= MAX_MPP;
        if !detailed {
            // Draw the overview land cover below roads, rails and pavement.
            if let Some(f) = forest {
                let mut paint = Paint::default();
                paint.set_color_rgba8(34, 61, 31, 105);
                pm.fill_path(f, &paint, FillRule::Winding, Transform::identity(), None);
            }
            self.draw_settlements(pm, z0, x1, m);
        }
        if let Some(f) = forest {
            if detailed {
                draw_forest(pm, f, z0, x1, m);
            } else {
                let mut paint = Paint::default();
                paint.anti_alias = true;
                paint.set_color_rgba8(44, 69, 35, (200.0 * (8.0 / m).sqrt()) as u8);
                pm.fill_path(f, &paint, FillRule::Winding, Transform::identity(), None);
            }
        }
        if let Some(r) = &self.roads {
            draw_roads(pm, r, x0, z0, x1, z1, m);
        }
        // DCS runway blocks touching the tile replace the older pavement + rn5 drawing
        let dcs: Vec<&dcs_core::runway5::Block> = self
            .runways
            .as_ref()
            .map(|r| r.blocks.iter().filter(|b| b.bbox[2] >= x0 && b.bbox[0] <= x1 && b.bbox[3] >= z0 && b.bbox[1] <= z1).collect())
            .unwrap_or_default();
        let has_pavement = dcs.iter().any(|b| b.kind == dcs_core::runway5::Kind::Pavement);
        let pavement = if has_pavement { None } else { pavement };
        if let (Some(r), false) = (&self.runways, dcs.is_empty()) {
            self.draw_dcs_pavement(pm, r, &dcs, x0, z0, x1, z1, m);
        }
        let mut mask = None;
        if let Some(p) = pavement {
            let mut paint = Paint::default();
            paint.set_color_rgba8(150, 150, 146, 255);
            pm.fill_path(p, &paint, FillRule::Winding, Transform::identity(), None);
            if detailed {
                let mut mk = tiny_skia::Mask::new(pm.width(), pm.height()).unwrap();
                mk.fill_path(p, FillRule::Winding, true, Transform::identity());
                mask = Some(mk);
            }
        }
        if !detailed {
            return;
        }
        if let Some(mk) = &mask {
            draw_airfields(pm, mk, &self.paths, x0, z0, x1, z1, m);
        }
        // Verified materials cover the simplified fallback, but stay below roofs and crowns.
        // Never draw the simplified marks underneath a textured mark.
        if !runway_materials(pm) {
            if let (Some(r), false) = (&self.runways, dcs.is_empty()) {
                draw_dcs_onlays(pm, r, &dcs, x0, z0, x1, z1, m);
            }
        }
        let pad = 128.0;
        let items = self.scene.query_idx(x0 - pad, z0 - pad, x1 + pad, z1 + pad);
        if items.iter().any(|&(id, _, _, _)| self.kinds.get(id) == Some(&Kind::Bridge)) {
            if let Some(bridges) = self.bridges.get_or_init(|| object_pass::Objects::open_bridges(&self.terrain)) {
                bridges.draw(&runway_pass::View {
                    side: pm.width() as usize, mpp: m, north: x1, west: z0,
                }, pm.data_mut());
            }
        }
        let px = |x: f64, z: f64| (((z - z0) / m) as f32, ((x1 - x) / m) as f32);
        let mut trees = Vec::new();
        let mut houses = Vec::new();
        for (t, x, z, hd) in items {
            if x < x0-40. || x > x1+40. || z < z0-40. || z > z1+40. { continue; }
            match self.kinds.get(t) {
                Some(Kind::Tree) => trees.push((t, x, z)),
                Some(Kind::Building) => houses.push((t, x, z, hd.unwrap_or(0.0))),
                _ => {}
            }
        }
        // shadows (light from the north-west: shadow towards south-east), then roofs, then crowns
        let shadow_off = |h: f64| (h * 0.35).min(8.0);
        let mut shadow = PathBuilder::new();
        let mut roofs: Vec<(PathBuilder, [u8; 3])> = Vec::new();
        for &(t, x, z, hd) in &houses {
            let b = self.scene.bbox[t];
            let (c, s) = (hd.to_radians().cos(), hd.to_radians().sin());
            let corner = |lx: f64, lz: f64| (x + lx * c - lz * s, z + lx * s + lz * c);
            let pts = [corner(b[0], b[2]), corner(b[3], b[2]), corner(b[3], b[5]), corner(b[0], b[5])];
            let so = shadow_off(b[4]);
            let poly = |pb: &mut PathBuilder, dx: f64, dz: f64| {
                for (k, &(wx, wz)) in pts.iter().enumerate() {
                    let (a, bb) = px(wx + dx, wz + dz);
                    if k == 0 { pb.move_to(a, bb) } else { pb.line_to(a, bb) }
                }
                pb.close();
            };
            poly(&mut shadow, -so, so);
            let col = roof_colour(&self.scene.names[t], x, z);
            let mut pb = PathBuilder::new();
            poly(&mut pb, 0.0, 0.0);
            roofs.push((pb, col));
        }
        let mut paint = Paint::default();
        paint.anti_alias = true;
        if let Some(p) = shadow.finish() {
            paint.set_color_rgba8(0, 0, 0, 70);
            pm.fill_path(&p, &paint, FillRule::Winding, Transform::identity(), None);
        }
        let edge = Stroke { width: (0.6 / m).clamp(0.5, 1.5) as f32, ..Default::default() };
        for (pb, c) in roofs {
            let Some(p) = pb.finish() else { continue };
            paint.set_color_rgba8(c[0], c[1], c[2], 255);
            pm.fill_path(&p, &paint, FillRule::Winding, Transform::identity(), None);
            paint.set_color_rgba8(c[0] / 2, c[1] / 2, c[2] / 2, 200);
            pm.stroke_path(&p, &paint, &edge, Transform::identity(), None);
        }
        // trees: shadow, crown, highlight
        let crown = |t: usize| {
            let b = self.scene.bbox[t];
            (((b[3] - b[0]).max(b[5] - b[2]) * 0.5 * 0.55).clamp(1.5, 7.0), b[4])
        };
        for pass in 0..3 {
            let mut pb = PathBuilder::new();
            for &(t, x, z) in &trees {
                let (r, h) = crown(t);
                let (dx, dz, rr) = match pass {
                    0 => (-shadow_off(h) * 0.5, shadow_off(h) * 0.5, r),
                    1 => (0.0, 0.0, r),
                    _ => (r * 0.25, -r * 0.25, r * 0.5),
                };
                let (a, b) = px(x + dx, z + dz);
                pb.push_circle(a, b, (rr / m) as f32);
            }
            let Some(p) = pb.finish() else { continue };
            match pass {
                0 => paint.set_color_rgba8(0, 0, 0, 60),
                1 => paint.set_color_rgba8(52, 78, 40, 235),
                _ => paint.set_color_rgba8(84, 112, 62, 120),
            }
            pm.fill_path(&p, &paint, FillRule::Winding, Transform::identity(), None);
        }
    }
}

impl Scenery {
    /// `Runway5.1` triangles with the asphalt texture, world-planar: texture pixel (k·z, −k·x), k = width / 16 m
    fn draw_dcs_pavement(&self, pm: &mut Pixmap, r: &dcs_core::runway5::Runways, blocks: &[&dcs_core::runway5::Block], x0: f64, z0: f64, x1: f64, z1: f64, m: f64) {
        let pb = tri_path(r, blocks, dcs_core::runway5::Kind::Pavement, x0, z0, x1, z1, m);
        let Some(path) = pb else { return };
        let mut paint = Paint::default();
        paint.anti_alias = true;
        match &self.asphalt {
            Some(tex) if m <= MAX_MPP => {
                let k = tex.width() as f64 / 16.0; // texture pixels per metre (one repeat per 16 m)
                let ts = Transform::from_row((1.0 / (k * m)) as f32, 0.0, 0.0, (1.0 / (k * m)) as f32, (-z0 / m) as f32, (x1 / m) as f32);
                paint.shader = tiny_skia::Pattern::new(tex.as_ref(), tiny_skia::SpreadMode::Repeat, tiny_skia::FilterQuality::Bilinear, 1.0, ts);
            }
            _ => paint.set_color_rgba8(108, 108, 104, 255),
        }
        pm.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
    }
}

/// tile path of the triangles of one block kind
fn tri_path(r: &dcs_core::runway5::Runways, blocks: &[&dcs_core::runway5::Block], kind: dcs_core::runway5::Kind, x0: f64, z0: f64, x1: f64, z1: f64, m: f64) -> Option<tiny_skia::Path> {
    let mut pb = PathBuilder::new();
    let (w, h) = ((z1 - z0) / m, (x1 - x0) / m);
    for b in blocks.iter().filter(|b| b.kind == kind) {
        r.triangles(b, |t| {
            let p = t.map(|(x, z)| ((z - z0) / m, (x1 - x) / m));
            if p.iter().all(|q| q.0 < -1.0) || p.iter().all(|q| q.0 > w + 1.0) || p.iter().all(|q| q.1 < -1.0) || p.iter().all(|q| q.1 > h + 1.0) {
                return;
            }
            pb.move_to(p[0].0 as f32, p[0].1 as f32);
            pb.line_to(p[1].0 as f32, p[1].1 as f32);
            pb.line_to(p[2].0 as f32, p[2].1 as f32);
            pb.close();
        });
    }
    pb.finish()
}

/// tyre / rubber marks dark, markings light (fixed colours: the DCS textures of these blocks are not decoded)
fn draw_dcs_onlays(pm: &mut Pixmap, r: &dcs_core::runway5::Runways, blocks: &[&dcs_core::runway5::Block], x0: f64, z0: f64, x1: f64, z1: f64, m: f64) {
    use dcs_core::runway5::Kind;
    let mut paint = Paint::default();
    paint.anti_alias = true;
    for (kind, c) in [(Kind::Marks, [58u8, 58, 58, 200]), (Kind::Marking, [236, 236, 228, 255])] {
        if let Some(path) = tri_path(r, blocks, kind, x0, z0, x1, z1, m) {
            paint.set_color_rgba8(c[0], c[1], c[2], c[3]);
            pm.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
        }
    }
}

/// band style of an edge type: (width m, edge colour, surface colour, centre dashes); None: not drawn
fn road_style(class: u8, t: &str) -> Option<(f64, [u8; 4], [u8; 4], bool)> {
    const ASPHALT: [u8; 4] = [74, 76, 80, 255];
    const VERGE: [u8; 4] = [150, 140, 120, 150];
    // Class 0 is the airfield routing graph (taxiways, runway centre routes,
    // parking links), not a visible network of public roads.
    if !matches!(class, 1 | 2) || t.contains("tunnel") {
        return None;
    }
    if class == 1 {
        return Some((3.5, [110, 104, 96, 230], [78, 72, 66, 255], false));
    }
    Some(match t.split('_').next().unwrap_or(t) {
        "motorway" => (16.0, VERGE, ASPHALT, true),
        "primary" => (8.0, VERGE, ASPHALT, true),
        "viaduct" => (9.0, [60, 60, 64, 255], ASPHALT, true),
        "secondary" | "link" => (6.0, VERGE, ASPHALT, false),
        "tramway" => (2.5, [90, 90, 90, 200], [120, 118, 112, 255], false),
        "track" => (3.0, [140, 128, 104, 90], [158, 146, 120, 230], false),
        _ => (5.0, VERGE, ASPHALT, false),
    })
}

/// roads and rail as bands: tracks first, then rail, then paved roads by width (wider roads on top)
type RoadPoint = (f64, f64);
const JUNCTION_REACH: f64 = 64.;

fn approach(points: impl Iterator<Item = RoadPoint>) -> Option<(RoadPoint, RoadPoint)> {
    let mut points = points;
    let end = points.next()?;
    let inner = points.take(64).find(|p| (p.0-end.0).hypot(p.1-end.1) >= 5.)?;
    let d = (inner.0-end.0, inner.1-end.1);
    let len = d.0.hypot(d.1);
    Some((end, (d.0/len, d.1/len)))
}

fn junction(ends: &[(RoadPoint, RoadPoint)]) -> Option<RoadPoint> {
    if ends.len() < 3 { return None; }
    let origin = ends[0].0;
    let (mut a, mut b, mut c, mut u, mut v) = (0., 0., 0., 0., 0.);
    for &((x, z), (dx, dz)) in ends {
        let (x, z) = (x-origin.0, z-origin.1);
        let (nx, nz) = (-dz, dx);
        let d = nx*x + nz*z;
        a += nx*nx; b += nx*nz; c += nz*nz; u += nx*d; v += nz*d;
    }
    let det = a*c-b*b;
    if det < 0.1 { return None; }
    let p = (origin.0+(u*c-v*b)/det, origin.1+(v*a-u*b)/det);
    ends.iter().all(|&((x,z), (dx,dz))| {
        let (x,z) = (p.0-x,p.1-z);
        x.hypot(z) <= JUNCTION_REACH && (-dz*x+dx*z).abs() <= 8.
    }).then_some(p)
}

/// Cut the export's overlapping approach back to the shared node.
fn join_approach(points: &mut Vec<RoadPoint>, node: RoadPoint) {
    let mut travelled = 0.;
    let mut best = (f64::INFINITY, 0, 0.);
    for (i, p) in points.windows(2).enumerate() {
        let (dx,dz) = (p[1].0-p[0].0,p[1].1-p[0].1);
        let len = dx.hypot(dz);
        if len == 0. { continue; }
        let t = (((node.0-p[0].0)*dx+(node.1-p[0].1)*dz)/(len*len)).clamp(0., ((JUNCTION_REACH-travelled)/len).min(1.));
        let d = (node.0-p[0].0-t*dx).hypot(node.1-p[0].1-t*dz);
        if d < best.0 { best = (d,i,t); }
        travelled += len;
        if travelled >= JUNCTION_REACH { break; }
    }
    let skip = (best.1 + usize::from(best.2 >= 1. - 1e-6)).min(points.len().saturating_sub(2));
    points.drain(..skip);
    points[0] = node;
}

/// Small junction surface from the shoulders of the joined approaches.
fn junction_outline(node: RoadPoint, approaches: &[(RoadPoint, f64)], extra: f64) -> Vec<RoadPoint> {
    let mut corners = Vec::with_capacity(approaches.len() * 4);
    for &((dx, dz), width) in approaches {
        let half = width * 0.5 + extra;
        for along in [0., (width * 0.4).min(6.)] {
            for side in [-half, half] {
                corners.push((node.0 + dx * along - dz * side, node.1 + dz * along + dx * side));
            }
        }
    }
    corners.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    corners.dedup();
    let cross = |a: RoadPoint, b: RoadPoint, c: RoadPoint| {
        (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0)
    };
    let mut hull = Vec::new();
    for reverse in [false, true] {
        let start = hull.len();
        let n = corners.len();
        for i in 0..n {
            let p = corners[if reverse { n - 1 - i } else { i }];
            while hull.len() >= start + 2 && cross(hull[hull.len()-2], hull[hull.len()-1], p) <= 0. {
                hull.pop();
            }
            hull.push(p);
        }
        hull.pop();
    }
    hull
}

fn road_level(name: &str) -> u8 {
    u8::from(name.starts_with("viaduct") || name.starts_with("bridge"))
}

#[cfg(test)]
mod junction_tests {
    use super::*;

    #[test]
    fn trims_overlapping_approaches_to_a_shared_node() {
        let ends = [((8., 0.), (-1., 0.)), ((-8., 0.), (1., 0.)), ((0., -8.), (0., 1.))];
        let node = junction(&ends).unwrap();
        assert_eq!(node, (0., 0.));
        let mut points = vec![(0., -8.), (0., -2.), (0., 6.), (0., 30.)];
        join_approach(&mut points, node);
        assert_eq!(points, vec![(0., 0.), (0., 6.), (0., 30.)]);
    }

    #[test]
    fn rejects_parallel_or_distant_approaches() {
        assert!(junction(&[((0., 0.), (1., 0.)); 3]).is_none());
        assert!(junction(&[((0., 0.), (1., 0.)), ((1., 0.), (1., 0.)), ((100., 0.), (0., 1.))]).is_none());
    }

    #[test]
    fn junction_surface_is_bounded_and_bridge_has_own_level() {
        let hull = junction_outline((0., 0.), &[((1.,0.), 8.), ((-1.,0.), 8.), ((0.,1.), 6.)], 0.);
        assert!(hull.len() >= 4);
        assert!(hull.iter().all(|&(x,z)| x.abs() <= 4. && z.abs() <= 4.));
        assert!(road_level("viaduct_motorway") > road_level("motorway"));
        assert!(road_level("bridge") > road_level("primary"));
    }
}

fn draw_roads(pm: &mut Pixmap, net: &Network, x0: f64, z0: f64, x1: f64, z1: f64, m: f64) {
    let px = |x: f64, z: f64| (((z - z0) / m) as f32, ((x1 - x) / m) as f32);
    let mut groups: Vec<(((u8, u8, u32), [u8; 4], [u8; 4], bool), PathBuilder, PathBuilder)> = Vec::new();
    let mut nodes = std::collections::HashMap::<u32, Vec<_>>::new();
    let mut patches = std::collections::BTreeMap::<u32, (RoadPoint, Vec<(RoadPoint, f64)>, f64, [u8;4], [u8;4])>::new();
    if m <= MAX_MPP {
        let pad = 3. * JUNCTION_REACH + 20.;
        for i in net.query(x0 - pad, z0 - pad, x1 + pad, z1 + pad) {
            let r = &net.roads[i];
            let t = net.type_name(r);
            if r.class != 2 || road_level(t) != 0 || t.contains("tunnel")
                || road_style(r.class, t).is_none() { continue; }
            for (id, a) in r.nodes.into_iter().zip([
                approach(r.pts.iter().copied()), approach(r.pts.iter().rev().copied()),
            ]) {
                if let Some(((x,z), dir)) = a {
                    if x >= x0-pad && x <= x1+pad && z >= z0-pad && z <= z1+pad {
                        nodes.entry(id).or_default().push(((x,z),dir));
                    }
                }
            }
        }
    }
    let draw_pad = if m <= MAX_MPP { JUNCTION_REACH + 20. } else { 20. };
    for i in net.query(x0 - draw_pad, z0 - draw_pad, x1 + draw_pad, z1 + draw_pad) {
        let r = &net.roads[i];
        let Some((w, edge, surf, dash)) = road_style(r.class, net.type_name(r)) else { continue };
        if m > MAX_MPP && w / m < 0.18 { continue; }
        // drawing order: unpaved tracks, rail, paved roads by width
        let order = if net.type_name(r).starts_with("track") { 0 } else if r.class == 1 { 1 } else { 2 };
        let level = if m <= MAX_MPP { road_level(net.type_name(r)) } else { 0 };
        let key = ((level, order, (w * 10.0) as u32), edge, surf, dash);
        let k = match groups.iter().position(|g| g.0 == key) {
            Some(k) => k,
            None => {
                groups.push((key, PathBuilder::new(), PathBuilder::new()));
                groups.len() - 1
            }
        };
        let t = net.type_name(r);
        let joins = if r.class == 2 && road_level(t) == 0 {
            r.nodes.map(|id| nodes.get(&id).and_then(|ends| junction(ends)))
        } else { [None; 2] };
        let mut joined = Vec::new();
        if joins.iter().any(Option::is_some) {
            joined.extend_from_slice(&r.pts);
            if let Some(p) = joins[0] { join_approach(&mut joined, p); }
            if let Some(p) = joins[1] {
                joined.reverse();
                join_approach(&mut joined, p);
                joined.reverse();
            }
        }
        let points = if joined.is_empty() { &r.pts } else { &joined };
        if order == 2 {
            for (i, &p) in joins.iter().enumerate() {
                let Some(p) = p else { continue };
                let dir = if i == 0 { approach(points.iter().copied()) }
                    else { approach(points.iter().rev().copied()) };
                let Some((_, dir)) = dir else { continue };
                let patch = patches.entry(r.nodes[i]).or_insert((p, Vec::new(), w, edge, surf));
                patch.1.push((dir, w));
                if w > patch.2 { (patch.2, patch.3, patch.4) = (w, edge, surf); }
            }
        }
        let add = |pb: &mut PathBuilder, pts: &[RoadPoint]| {
            for (j, &(x,z)) in pts.iter().enumerate() {
                let (a,b) = px(x,z);
                if j == 0 { pb.move_to(a,b) } else { pb.line_to(a,b) }
            }
        };
        add(&mut groups[k].1, points);
        if dash && m <= 1. {
            let gap = (w * 0.65).max(9.);
            let mut from = 0.;
            let total: f64 = points.windows(2).map(|p| (p[1].0-p[0].0).hypot(p[1].1-p[0].1)).sum();
            let start = if joins[0].is_some() { gap } else { 0. };
            let end = total - if joins[1].is_some() { gap } else { 0. };
            let mut middle = Vec::new();
            for p in points.windows(2) {
                let d = (p[1].0-p[0].0,p[1].1-p[0].1);
                let len = d.0.hypot(d.1);
                if len > 0. && start.max(from) < end.min(from+len) {
                    let at = |s: f64| (p[0].0+d.0*(s-from)/len,p[0].1+d.1*(s-from)/len);
                    if middle.is_empty() { middle.push(at(start.max(from))); }
                    middle.push(at(end.min(from+len)));
                }
                from += len;
            }
            add(&mut groups[k].2, &middle);
        }
    }
    groups.sort_by_key(|g| g.0 .0);
    let mut paint = Paint::default();
    paint.anti_alias = true;
    let band = |w: f64| Stroke {
        width: (w / m).max(1.0) as f32,
        line_cap: tiny_skia::LineCap::Round,
        line_join: tiny_skia::LineJoin::Round,
        ..Default::default()
    };
    let paths: Vec<_> = groups.into_iter().filter_map(|(k, pb, dash)| Some((k, pb.finish()?, dash.finish()))).collect();
    let fill_junctions = |pm: &mut Pixmap, paint: &mut Paint, casing: bool| {
        for (node, roads, _, edge, surf) in patches.values() {
            if roads.len() < 3 { continue; }
            let hull = junction_outline(*node, roads, if casing { 1. } else { 0. });
            if hull.len() < 3 { continue; }
            let mut pb = PathBuilder::new();
            for (i, (x, z)) in hull.into_iter().enumerate() {
                let (a, b) = px(x, z);
                if i == 0 { pb.move_to(a, b); } else { pb.line_to(a, b); }
            }
            pb.close();
            if let Some(path) = pb.finish() {
                let [r,g,b,a] = if casing { *edge } else { *surf };
                paint.set_color_rgba8(r,g,b,a);
                pm.fill_path(&path, paint, FillRule::Winding, Transform::identity(), None);
            }
        }
    };
    for level in 0..=1 {
        let layer = paths.iter().filter(|entry| (entry.0).0.0 == level);
        for (((_, _, w), edge, _, _), p, _) in layer.clone().filter(|_| m <= MAX_MPP) {
            let w = *w as f64 / 10.0;
            paint.set_color_rgba8(edge[0], edge[1], edge[2], edge[3]);
            pm.stroke_path(p, &paint, &band(w + 2.0), Transform::identity(), None);
        }
        if level == 0 && m <= MAX_MPP { fill_junctions(pm, &mut paint, true); }
        for (((_, _, w), _, surf, _), p, _) in layer.clone() {
            let w = *w as f64 / 10.0;
            let opacity = if m > MAX_MPP { (w / m).min(1.0) } else { 1.0 };
            paint.set_color_rgba8(surf[0], surf[1], surf[2], (surf[3] as f64 * opacity) as u8);
            pm.stroke_path(p, &paint, &band(w), Transform::identity(), None);
        }
        if level == 0 && m <= MAX_MPP { fill_junctions(pm, &mut paint, false); }
        for (_, _, dash) in layer {
            if let Some(p) = dash {
                let st = Stroke {
                    width: (0.15 / m).max(0.7) as f32,
                    dash: tiny_skia::StrokeDash::new(vec![(3.0 / m) as f32, (6.0 / m) as f32], 0.0),
                    ..Default::default()
                };
                paint.set_color_rgba8(225, 225, 215, 200);
                pm.stroke_path(p, &paint, &st, Transform::identity(), None);
            }
        }
    }
}

pub struct AfEdge {
    runway: bool,
    /// paved width from the edge type name (`taxiway_10_25m` = 10.25 m)
    width: f64,
    pts: Vec<(f64, f64)>,
    /// the first / last point ends the runway (no other runway edge there): threshold markings
    ends: [bool; 2],
    bbox: [f64; 4],
}

fn type_width(kind: &str) -> Option<f64> {
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let c = RE.get_or_init(|| regex::Regex::new(r"^(?:runway|taxiway)_(\d+)(?:_(\d+))?m").unwrap()).captures(kind)?;
    let a: f64 = c[1].parse().ok()?;
    Some(match c.get(2) {
        Some(f) => format!("{a}.{}", f.as_str()).parse().ok()?,
        None => a,
    })
}

fn airfield_edges(terrain: &Path) -> Vec<AfEdge> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(terrain.join("AirfieldsTaxiways")) else { return out };
    let mut files: Vec<_> = rd.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("rn5"))).collect();
    files.sort();
    for f in files {
        let Some(net) = dcs_core::rn5::read(&f, 0.0, 0.0, 1e9) else { continue };
        let mut deg: std::collections::HashMap<u32, usize> = std::collections::HashMap::new();
        for e in net.edges.iter().filter(|e| e.kind.starts_with("runway")) {
            *deg.entry(e.node_a).or_default() += 1;
            *deg.entry(e.node_b).or_default() += 1;
        }
        for e in &net.edges {
            let Some(width) = type_width(&e.kind) else { continue };
            let runway = e.kind.starts_with("runway");
            let pts: Vec<(f64, f64)> = e.pts.iter().map(|p| (p.0, p.1)).collect();
            if pts.len() < 2 {
                continue;
            }
            let mut bbox = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
            for &(x, z) in &pts {
                bbox = [bbox[0].min(x), bbox[1].min(z), bbox[2].max(x), bbox[3].max(z)];
            }
            let ends = [runway && deg.get(&e.node_a) == Some(&1), runway && deg.get(&e.node_b) == Some(&1)];
            out.push(AfEdge { runway, width, pts, ends, bbox });
        }
    }
    out
}

/// taxiways (concrete, yellow centre line) under runways (asphalt, white centre line, threshold bars), inside the pavement
fn draw_airfields(pm: &mut Pixmap, mask: &tiny_skia::Mask, edges: &[AfEdge], x0: f64, z0: f64, x1: f64, z1: f64, m: f64) {
    let px = |x: f64, z: f64| (((z - z0) / m) as f32, ((x1 - x) / m) as f32);
    let vis: Vec<&AfEdge> = edges
        .iter()
        .filter(|e| { let p = e.width; e.bbox[2] + p >= x0 && e.bbox[0] - p <= x1 && e.bbox[3] + p >= z0 && e.bbox[1] - p <= z1 })
        .collect();
    if vis.is_empty() {
        return;
    }
    let mut paint = Paint::default();
    paint.anti_alias = true;
    let line = |pts: &[(f64, f64)]| {
        let mut pb = PathBuilder::new();
        for (j, &(x, z)) in pts.iter().enumerate() {
            let (a, b) = px(x, z);
            if j == 0 { pb.move_to(a, b) } else { pb.line_to(a, b) }
        }
        pb.finish()
    };
    let band = |w: f64, cap: tiny_skia::LineCap| Stroke { width: (w / m).max(1.0) as f32, line_cap: cap, line_join: tiny_skia::LineJoin::Round, ..Default::default() };
    for runway in [false, true] {
        for e in vis.iter().filter(|e| e.runway == runway) {
            let Some(p) = line(&e.pts) else { continue };
            let c = if runway { [66, 68, 72] } else { [128, 128, 124] };
            paint.set_color_rgba8(c[0], c[1], c[2], 255);
            // runway types include the shoulders (EDDH: runway_65m, 45 m asphalt): core 0.7 of the type width
            let w = if runway { e.width * 0.7 } else { e.width };
            pm.stroke_path(&p, &paint, &band(w, if runway { tiny_skia::LineCap::Butt } else { tiny_skia::LineCap::Round }), Transform::identity(), Some(mask));
        }
        for e in vis.iter().filter(|e| e.runway == runway) {
            if m > 2.0 {
                continue;
            }
            let Some(p) = line(&e.pts) else { continue };
            let thin = |w: f64| Stroke { width: (w / m).max(0.6) as f32, ..Default::default() };
            if !runway {
                paint.set_color_rgba8(214, 176, 40, 230);
                pm.stroke_path(&p, &paint, &thin(0.3), Transform::identity(), Some(mask));
                continue;
            }
            paint.set_color_rgba8(232, 232, 228, 240);
            let mut st = thin(0.9);
            st.dash = tiny_skia::StrokeDash::new(vec![(30.0 / m) as f32, (20.0 / m) as f32], 0.0);
            pm.stroke_path(&p, &paint, &st, Transform::identity(), Some(mask));
            // threshold bars: 8 stripes 30 m long, starting 6 m inside the runway end
            for (k, end) in e.ends.iter().enumerate() {
                if !end {
                    continue;
                }
                let (a, b) = if k == 0 { (e.pts[0], e.pts[1]) } else { (e.pts[e.pts.len() - 1], e.pts[e.pts.len() - 2]) };
                let (dx, dz) = (b.0 - a.0, b.1 - a.1);
                let l = (dx * dx + dz * dz).sqrt().max(1e-9);
                let (ux, uz, nx, nz) = (dx / l, dz / l, -dz / l, dx / l);
                let half = e.width * 0.35 - 3.0;
                let n = 8;
                let step = 2.0 * half / (2 * n) as f64;
                let mut pb = PathBuilder::new();
                for i in 0..n {
                    let s0 = -half + step * (2 * i) as f64 + step * 0.5;
                    let s1 = s0 + step;
                    let corner = |t: f64, s: f64| px(a.0 + ux * t + nx * s, a.1 + uz * t + nz * s);
                    let c = [corner(6.0, s0), corner(36.0, s0), corner(36.0, s1), corner(6.0, s1)];
                    pb.move_to(c[0].0, c[0].1);
                    for q in &c[1..] {
                        pb.line_to(q.0, q.1);
                    }
                    pb.close();
                }
                if let Some(path) = pb.finish() {
                    pm.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), Some(mask));
                }
            }
        }
    }
}

fn hash2(a: i64, b: i64) -> u64 {
    let mut h = (a as u64).wrapping_mul(0x9E3779B97F4A7C15) ^ (b as u64).wrapping_mul(0xC2B2AE3D27D4EB4F);
    h ^= h >> 29;
    h = h.wrapping_mul(0xBF58476D1CE4E5B9);
    h ^ (h >> 32)
}

/// forest: dark canopy base, then crowns on a world-anchored jittered 7 m grid (deterministic, seamless across
/// tiles) in shadow / crown / highlight passes, all clipped to the forest area
fn draw_forest(pm: &mut Pixmap, area: &tiny_skia::Path, z0: f64, x1: f64, m: f64) {
    let mut mask = tiny_skia::Mask::new(pm.width(), pm.height()).unwrap();
    mask.fill_path(area, FillRule::Winding, true, Transform::identity());
    let mut paint = Paint::default();
    paint.anti_alias = true;
    paint.set_color_rgba8(40, 60, 32, 200);
    pm.fill_path(area, &paint, FillRule::Winding, Transform::identity(), None);
    if m > 2.0 {
        return;
    }
    const G: f64 = 7.0;
    let (z1, xs) = (z0 + 256.0 * m, x1 - 256.0 * m);
    let (i0, i1) = (((xs - 8.0) / G).floor() as i64, ((x1 + 8.0) / G).ceil() as i64);
    let (j0, j1) = (((z0 - 8.0) / G).floor() as i64, ((z1 + 8.0) / G).ceil() as i64);
    let mut crowns = Vec::new();
    for i in i0..=i1 {
        for j in j0..=j1 {
            let h = hash2(i, j);
            let fx = (h & 0xFFFF) as f64 / 65535.0;
            let fz = ((h >> 16) & 0xFFFF) as f64 / 65535.0;
            let r = 2.6 + ((h >> 32) & 0xFF) as f64 / 255.0 * 2.2;
            let shade = ((h >> 40) & 0xFF) as u8;
            crowns.push(((i as f64 + fx) * G, (j as f64 + fz) * G, r, shade));
        }
    }
    let px = |x: f64, z: f64| (((z - z0) / m) as f32, ((x1 - x) / m) as f32);
    for pass in 0..3 {
        let mut by_shade: [PathBuilder; 3] = [PathBuilder::new(), PathBuilder::new(), PathBuilder::new()];
        for &(x, z, r, sh) in &crowns {
            let (dx, dz, rr) = match pass {
                0 => (-r * 0.4, r * 0.4, r),
                1 => (0.0, 0.0, r),
                _ => (r * 0.3, -r * 0.3, r * 0.45),
            };
            let (a, b) = px(x + dx, z + dz);
            by_shade[(sh % 3) as usize].push_circle(a, b, (rr / m) as f32);
        }
        for (k, pb) in by_shade.into_iter().enumerate() {
            let Some(p) = pb.finish() else { continue };
            let c: [u8; 4] = match (pass, k) {
                (0, _) => [18, 28, 14, 90],
                (1, 0) => [46, 70, 36, 255],
                (1, 1) => [56, 80, 40, 255],
                (1, _) => [40, 62, 34, 255],
                (_, _) => [86, 110, 60, 110],
            };
            paint.set_color_rgba8(c[0], c[1], c[2], c[3]);
            pm.fill_path(&p, &paint, FillRule::Winding, Transform::identity(), Some(&mask));
        }
    }
}

/// deterministic roof colour: the model picks a family, the position a small variation
fn roof_colour(model: &str, x: f64, z: f64) -> [u8; 3] {
    const ROOFS: [[u8; 3]; 6] = [[168, 84, 64], [146, 74, 58], [120, 120, 124], [92, 94, 100], [176, 168, 156], [136, 100, 80]];
    let mut h: u32 = 2166136261;
    for b in model.bytes() {
        h = (h ^ b as u32).wrapping_mul(16777619);
    }
    let base = ROOFS[(h as usize) % ROOFS.len()];
    let v = ((((x.floor() as i64).wrapping_mul(73856093) ^ (z.floor() as i64).wrapping_mul(19349663)) & 15) as i32) - 8;
    base.map(|c| (c as i32 + v).clamp(0, 255) as u8)
}
