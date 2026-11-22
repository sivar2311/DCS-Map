//! Airfield data extraction: port of extract_one (extract/dcs_extract.py). Writes the same JSON as Python.

use crate::py::{max_by_key, pmod, round0, round_n};
use crate::runway::{self, Ctx};
use crate::signs::{self, Hold, Part, Sign};
use dcs_core::{lua, projection::Projection, rn5, scn5::Scene, surface::Surface};
use regex::Regex;
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// everything read once per map
pub struct MapCtx {
    pub terrain: PathBuf,
    pub tname: String,
    pub surface: Surface,
    pub scene: Scene,
    pub beacons: Vec<lua::Beacon>,
    pub proj: Projection,
    pub preset: Value,
}

impl MapCtx {
    pub fn open(terrain: &Path, repo: &Path) -> Result<MapCtx, String> {
        let tname = terrain.file_name().ok_or("terrain folder")?.to_string_lossy().to_string();
        let find = |dir: &str, ext: &str| -> Result<PathBuf, String> {
            let mut v: Vec<PathBuf> = std::fs::read_dir(terrain.join(dir))
                .map_err(|e| format!("{dir}: {e}"))?
                .filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| x == ext))
                .collect();
            v.sort();
            v.into_iter().next().ok_or(format!("no *.{ext} in {dir}"))
        };
        let surface = Surface::open(find("surface", "surface5")?.to_str().unwrap()).map_err(|e| e.to_string())?;
        let scene = Scene::open(&find("Scenes", "scn5")?).map_err(|e| e.to_string())?;
        let beacons = lua::beacons(terrain);
        let samples: Vec<(f64, f64, f64, f64)> = beacons.iter().map(|b| (b.x, b.z, b.lat, b.lon)).collect();
        let proj = Projection::fit(&samples).ok_or("projection: too few beacons")?;
        let pf = repo.join("presets").join(format!("{tname}.json"));
        let preset = std::fs::read(&pf).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Value::Null);
        Ok(MapCtx { terrain: terrain.to_path_buf(), tname, surface, scene, beacons, proj, preset })
    }

    fn names(&self) -> Map<String, Value> {
        self.preset.get("names").and_then(|v| v.as_object()).cloned().unwrap_or_default()
    }

    fn preset_str(&self, key: &str, airfield: &str) -> String {
        self.preset.get(key).and_then(|v| v.get(airfield)).and_then(|v| v.as_str()).unwrap_or("").to_string()
    }

    fn ll(&self, x: f64, z: f64) -> (f64, f64) {
        self.proj.to_ll(x, z)
    }
}

fn building_rx() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(concat!(
            r"build|house|hangar|hungar|hanger|industrial|shed|warehouse|terminal|_term|airport|airoport|air_base|tower|",
            r"barrack|kaserne|block|city|town|urban|suburb|rural|german|baltic|cottage|apartment|dormitory|villa|",
            r"barn|granary|zoofarm|bakery|market|shop|office|school|church|hospital|hotel|kempinsky|mosque|stadium|",
            r"facil|bunker|shelter|tank|silo|station|fuel|garage|canopy|shader|military|kdp|weather|radar|",
            r"fire|storage|depot|power|factory|refinery|hall|apex|concreate|constr|container|kiosk|budka|shack|cabin|",
            r"hut|tent|_part|landmark|schonefeld|gurion|cover|food|gas"
        ))
        .unwrap()
    })
}

fn recip(d: &str) -> String {
    static R: OnceLock<Regex> = OnceLock::new();
    let c = R.get_or_init(|| Regex::new(r"^0*(\d{1,2})([LRC]?)").unwrap()).captures(d);
    let Some(c) = c else { return String::new() };
    let n = (c[1].parse::<i64>().unwrap_or(0) + 17).rem_euclid(36) + 1;
    let s = match &c[2] {
        "L" => "R",
        "R" => "L",
        o => o,
    };
    format!("{n:02}{s}")
}

const DIR8: [&str; 8] = ["NORTH", "NORTH-EAST", "EAST", "SOUTH-EAST", "SOUTH", "SOUTH-WEST", "WEST", "NORTH-WEST"];

struct Ramp {
    name: String,
    x: f64,
    z: f64,
    stands: Vec<String>,
}

/// group stands into ramps and name them by compass direction (port of ramps())
fn ramps(stands: &[&rn5::Node], cx: f64, cz: f64, rw: &[((f64, f64), (f64, f64))]) -> Vec<Ramp> {
    let (gap, min_stands, attach) = (500.0, 5usize, 1000.0);
    if stands.is_empty() {
        return vec![];
    }
    let o_ = |a: (f64, f64), b: (f64, f64), c: (f64, f64)| (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0);
    let across = |p: (f64, f64), q: (f64, f64)| rw.iter().any(|&(a, b)| o_(p, q, a) * o_(p, q, b) < 0.0 && o_(a, b, p) * o_(a, b, q) < 0.0);
    let p: Vec<(f64, f64)> = stands.iter().map(|s| (s.x, s.z)).collect();
    let mut lab: Vec<usize> = (0..stands.len()).collect();
    fn root(lab: &mut [usize], mut i: usize) -> usize {
        while lab[i] != i {
            lab[i] = lab[lab[i]];
            i = lab[i];
        }
        i
    }
    for i in 0..stands.len() {
        for j in i + 1..stands.len() {
            if (p[i].0 - p[j].0).hypot(p[i].1 - p[j].1) < gap && !across(p[i], p[j]) {
                let (ri, rj) = (root(&mut lab, i), root(&mut lab, j));
                lab[ri] = rj;
            }
        }
    }
    let mut groups: Vec<(usize, Vec<usize>)> = Vec::new();
    for i in 0..stands.len() {
        let r = root(&mut lab, i);
        match groups.iter_mut().find(|g| g.0 == r) {
            Some(g) => g.1.push(i),
            None => groups.push((r, vec![i])),
        }
    }
    let g_all: Vec<Vec<usize>> = groups.into_iter().map(|g| g.1).collect();
    let bigs: Vec<Vec<usize>> = g_all.iter().filter(|g| g.len() >= min_stands).cloned().collect();
    let all_big = bigs.is_empty();
    let mut big = if all_big { g_all.clone() } else { bigs };
    if !all_big {
        for g in g_all.iter().filter(|g| g.len() < min_stands) {
            let mut best: Option<(f64, usize)> = None;
            for (k, bg) in big.iter().enumerate() {
                for &s in g {
                    for &t in bg {
                        let d = (p[s].0 - p[t].0).hypot(p[s].1 - p[t].1);
                        if d < attach && !across(p[s], p[t]) && best.map_or(true, |b| d < b.0) {
                            best = Some((d, k));
                        }
                    }
                }
            }
            match best {
                Some((_, k)) => big[k].extend(g.iter().copied()),
                None => big.push(g.clone()),
            }
        }
    }
    struct R {
        st: Vec<usize>,
        x: f64,
        z: f64,
        name: String,
        d8: String,
    }
    let mut rr: Vec<R> = big
        .into_iter()
        .map(|g| {
            let n = g.len() as f64;
            let gx = dcs_core::pysum(g.iter().map(|&i| p[i].0)) / n;
            let gz = dcs_core::pysum(g.iter().map(|&i| p[i].1)) / n;
            let b = pmod((gz - cz).atan2(gx - cx).to_degrees(), 360.0);
            R {
                st: g,
                x: gx,
                z: gz,
                name: ["NORTH", "EAST", "SOUTH", "WEST"][(pmod(b + 45.0, 360.0) / 90.0).floor() as usize].into(),
                d8: DIR8[(pmod(b + 22.5, 360.0) / 45.0).floor() as usize].into(),
            }
        })
        .collect();
    if rr.len() == 1 {
        rr[0].name = String::new();
    }
    for pass in 0..2 {
        let mut names: Vec<String> = rr.iter().map(|r| r.name.clone()).collect();
        names.sort();
        names.dedup();
        for k in names {
            let mut same: Vec<usize> = (0..rr.len()).filter(|&i| rr[i].name == k).collect();
            if same.len() < 2 {
                continue;
            }
            if pass == 0 {
                for &i in &same {
                    rr[i].name = rr[i].d8.clone();
                }
            } else {
                let key = |i: &usize| if k == "NORTH" || k == "SOUTH" { rr[*i].z } else { -rr[*i].x };
                same.sort_by(|a, b| key(a).partial_cmp(&key(b)).unwrap());
                for (n, &i) in same.iter().enumerate() {
                    rr[i].name = format!("{} {}", k, n + 1);
                }
            }
        }
    }
    rr.into_iter()
        .map(|r| {
            let mut st: Vec<String> = r.st.iter().map(|&i| stands[i].name.clone()).collect();
            st.sort_by(|a, b| (a.chars().count(), a).cmp(&(b.chars().count(), b)));
            Ramp { name: format!("RAMP {}", r.name).trim().to_string(), x: r.x, z: r.z, stands: st }
        })
        .collect()
}

fn xz(v: (f64, f64)) -> Value {
    json!([v.0, v.1])
}

/// extract one airfield (internal or display name); returns (display name, data)
pub fn extract_one(m: &MapCtx, airfield: &str) -> Result<(String, Value), String> {
    let names = m.names();
    let net = names.iter().find(|(_, v)| v.as_str() == Some(airfield)).map(|(k, _)| k.clone()).unwrap_or(airfield.to_string());
    let disp = names.get(&net).and_then(|v| v.as_str()).unwrap_or(&net).to_string();
    let lower = disp.to_lowercase();
    let mut own: Vec<&lua::Beacon> = m.beacons.iter().filter(|b| b.airfield.to_lowercase() == lower).collect();
    if own.is_empty() {
        own = m.beacons.iter().filter(|b| b.airfield.to_lowercase().starts_with(&lower)).collect();
    }
    let rn5p = m.terrain.join("AirfieldsTaxiways").join(format!("{net}.rn5"));
    let (cx, cz) = if let Some(c) = rn5::net_center(&rn5p) {
        c
    } else if !own.is_empty() {
        let n = own.len() as f64;
        (dcs_core::pysum(own.iter().map(|b| b.x)) / n, dcs_core::pysum(own.iter().map(|b| b.z)) / n)
    } else {
        return Err("airfield not found in AirfieldsTaxiways or beacons.lua".into());
    };
    let geo_src = format!("transverse mercator fitted on {} beacons (central meridian {:.3})", m.beacons.len(), m.proj.lon0);
    // the network file is named by the internal name (resolve_net_name finds it by position otherwise)
    let netname = net.clone();
    let network = if rn5p.exists() { rn5::read(&rn5p, cx, cz, 20000.0) } else { None };
    let (edges, nodes, t_edge, t_node) = match &network {
        Some(n) => (n.edges.clone(), n.nodes.clone(), n.edge_types.clone(), n.node_types.clone()),
        None => (vec![], vec![], vec![], vec![]),
    };
    let heliport = rn5p.exists() && !edges.iter().any(|e| e.kind.starts_with("runway") || e.kind.starts_with("vpp"));
    let half = 4000.0;
    let parts: Vec<Part> = if heliport {
        vec![]
    } else {
        m.scene
            .query(cx - half, cz - half, cx + half, cz + half, Some(&signs::is_sign_part))
            .into_iter()
            .map(|h| Part { part: h.model, x: h.x, z: h.z, heading: h.heading.unwrap_or(f64::NAN) })
            .collect()
    };
    let signs_: Vec<Sign> = signs::group_signs(&parts, 3.5, 15.0);
    let mut holds: Vec<Hold> = signs::pair_holds(&signs_, 220.0);
    for h in holds.iter_mut() {
        if !h.taxiway.is_empty() {
            continue;
        }
        let mut best: Option<(f64, String)> = None;
        for g in &signs_ {
            if g.location.is_empty() {
                continue;
            }
            let d = (g.x - h.x).hypot(g.z - h.z);
            if d < 120.0 && best.as_ref().map_or(true, |b| (d, &g.location) < (b.0, &b.1)) {
                best = Some((d, g.location.clone()));
            }
        }
        if let Some((_, loc)) = best {
            h.taxiway = loc.chars().take(2).collect();
            h.taxiway_source = Some("nearest sign");
        }
    }
    // pavement (bit 32) within 4 km
    let tri = m.surface.triangles(cx - 4000.0, cz - 4000.0, cx + 4000.0, cz + 4000.0, 32);
    let pavement: Vec<Value> = tri.iter().map(|t3| Value::Array(t3.iter().map(|q| xz(m.ll(q.0, q.1))).collect())).collect();
    // buildings: scene objects with a real footprint within 120 m of pavement
    let mut buildings: Vec<Value> = Vec::new();
    if !pavement.is_empty() {
        let cents: Vec<(f64, f64)> =
            tri.iter().map(|t| (dcs_core::pysum(t.iter().map(|q| q.0)) / 3.0, dcs_core::pysum(t.iter().map(|q| q.1)) / 3.0)).collect();
        let mut grid: std::collections::HashMap<(i64, i64), Vec<(f64, f64)>> = std::collections::HashMap::new();
        for q in &cents {
            grid.entry(((q.0 / 120.0).floor() as i64, (q.1 / 120.0).floor() as i64)).or_default().push(*q);
        }
        let near_pav = |x: f64, z: f64| {
            let (gx, gz) = ((x / 120.0).floor() as i64, (z / 120.0).floor() as i64);
            (-1..=1).any(|i| (-1..=1).any(|j| grid.get(&(gx + i, gz + j)).is_some_and(|v| v.iter().any(|q| (q.0 - x).hypot(q.1 - z) < 120.0))))
        };
        static EXCL: OnceLock<Regex> = OnceLock::new();
        let excl = EXCL.get_or_init(|| Regex::new("fence|wall|barrier|car_shader|telebridge").unwrap());
        let idx: std::collections::HashMap<&str, usize> =
            m.scene.names.iter().enumerate().fold(std::collections::HashMap::new(), |mut h, (i, n)| {
                h.insert(n.as_str(), i); // the last index of a name, as the Python dict
                h
            });
        for o in m.scene.query(cx - 4000.0, cz - 4000.0, cx + 4000.0, cz + 4000.0, Some(&|n: &str| !n.contains('@'))) {
            let bb = idx.get(o.model.as_str()).and_then(|&i| m.scene.bbox.get(i));
            let (Some(bb), Some(hd)) = (bb, o.heading) else { continue };
            if !building_rx().is_match(&o.model) || excl.is_match(&o.model) {
                continue;
            }
            let [mnx, mny, mnz, mxx, mxy, mxz] = *bb;
            if (mxx - mnx) * (mxz - mnz) < 80.0 || mxy - mny < 3.0 || (mxx - mnx).max(mxz - mnz) > 600.0 {
                continue;
            }
            if !near_pav(o.x, o.z) {
                continue;
            }
            let h = hd.to_radians();
            let (ux, uz) = (h.cos(), h.sin());
            let corners: Vec<Value> = [(mnx, mnz), (mxx, mnz), (mxx, mxz), (mnx, mxz)]
                .iter()
                .map(|(lx, lz)| xz(m.ll(o.x + lx * ux - lz * uz, o.z + lx * uz + lz * ux)))
                .collect();
            let (la, lo) = m.ll(o.x, o.z);
            buildings.push(json!({"type": o.model, "height": round_n(mxy - mny, 1), "ll": corners, "lat": la, "lon": lo}));
        }
    }
    // runways
    let ctx = Ctx { surface: &m.surface, scene: &m.scene };
    let hold_in: Vec<(String, f64, f64)> = holds.iter().map(|h| (h.runway.clone(), h.x, h.z)).collect();
    let checks = if heliport { vec![] } else { runway::check(&ctx, &m.terrain, &netname, network.as_ref(), &hold_in) };
    let mut rwys: Vec<Map<String, Value>> = Vec::new();
    for c in checks {
        if let Some(err) = c.error {
            if c.from_holds {
                continue;
            }
            let mut r = Map::new();
            r.insert("name_a".into(), json!(c.rwy));
            r.insert("name_b".into(), json!(recip(&c.rwy)));
            r.insert("grass".into(), json!(true));
            r.insert("error".into(), json!(err));
            rwys.push(r);
            continue;
        }
        let usable = c.usable.is_some();
        let grass = c.pave_len < 400 || c.width > 120;
        if grass && c.from_holds {
            continue;
        }
        let mut r = Map::new();
        r.insert("name_a".into(), json!(c.rwy));
        r.insert("name_b".into(), json!(recip(&c.rwy)));
        r.insert("heading_grid".into(), json!(c.heading));
        r.insert("grass".into(), json!(grass));
        r.insert("width".into(), json!(c.width));
        r.insert("pavement_length".into(), json!(c.pave_len));
        r.insert("length".into(), json!(if usable { c.usable.unwrap() } else { c.pave_len }));
        r.insert("length_source".into(), json!(if usable { "lights" } else { "pavement" }));
        r.insert("end_a".into(), xz(c.end_a.unwrap_or(c.pave_a)));
        r.insert("end_b".into(), xz(c.end_b.unwrap_or(c.pave_b)));
        r.insert("thr_a".into(), xz(c.thr_a.or(c.end_a).unwrap_or(c.pave_a)));
        r.insert("thr_b".into(), xz(c.thr_b.or(c.end_b).unwrap_or(c.pave_b)));
        r.insert("pave_a".into(), xz(c.pave_a));
        r.insert("pave_b".into(), xz(c.pave_b));
        r.insert("source".into(), json!("pavement extent + lights on the runway pavement"));
        rwys.push(r);
    }
    let pt = |r: &Map<String, Value>, k: &str| -> Option<(f64, f64)> {
        let a = r.get(k)?.as_array()?;
        Some((a.first()?.as_f64()?, a.get(1)?.as_f64()?))
    };
    let hdg = |r: &Map<String, Value>| r.get("heading_grid").and_then(|v| v.as_f64());
    let isgrass = |r: &Map<String, Value>| r.get("grass").and_then(|v| v.as_bool()).unwrap_or(false);
    // one runway with rn4 ends at both sides: keep it once
    let mut uniq: Vec<Map<String, Value>> = Vec::new();
    for r in rwys {
        let mut dup = false;
        for u in &uniq {
            if isgrass(&r) != isgrass(u) || hdg(&r).is_none() || hdg(u).is_none() {
                continue;
            }
            if (pmod(hdg(&r).unwrap() - hdg(u).unwrap() + 90.0, 180.0) - 90.0).abs() > 5.0 {
                continue;
            }
            let ((ax, az), (bx, bz)) = (pt(u, "end_a").unwrap(), pt(u, "end_b").unwrap());
            let (ra, rb) = (pt(&r, "end_a").unwrap(), pt(&r, "end_b").unwrap());
            let (mx, mz) = ((ra.0 + rb.0) / 2.0, (ra.1 + rb.1) / 2.0);
            let l = (bx - ax).hypot(bz - az);
            let l = if l != 0.0 { l } else { 1.0 };
            if ((bx - ax) * (mz - az) - (bz - az) * (mx - ax)).abs() / l < 30.0 {
                dup = true;
                break;
            }
        }
        if !dup {
            uniq.push(r);
        }
    }
    let mut rwys = uniq;
    // grass-only airfields: the runway edges of the network give the strip
    let mut rw_edges: Vec<&rn5::Edge> = edges.iter().filter(|e| e.kind.starts_with("runway") || e.kind.starts_with("vpp")).collect();
    if rwys.iter().any(|r| !isgrass(r)) {
        rw_edges.clear();
    }
    static WRX: OnceLock<Regex> = OnceLock::new();
    let wrx = WRX.get_or_init(|| Regex::new(r"^(?:runway|vpp)_?(\d+)").unwrap());
    for r in rwys.iter_mut() {
        if !isgrass(r) || hdg(r).is_none() || rw_edges.is_empty() {
            continue;
        }
        let (Some(ea), Some(eb)) = (pt(r, "end_a").or(pt(r, "pave_a")), pt(r, "end_b").or(pt(r, "pave_b"))) else { continue };
        let h_ = hdg(r).unwrap().to_radians();
        let (ux, uz) = (h_.cos(), h_.sin());
        let (mx, mz) = ((ea.0 + eb.0) / 2.0, (ea.1 + eb.1) / 2.0);
        let (mut ss, mut ws) = (Vec::new(), Vec::new());
        for e in &rw_edges {
            let on: Vec<f64> = e
                .pts
                .iter()
                .filter(|p| (-(p.0 - mx) * uz + (p.1 - mz) * ux).abs() < 60.0)
                .map(|p| (p.0 - mx) * ux + (p.1 - mz) * uz)
                .collect();
            if !on.is_empty() {
                ss.extend(on);
                if let Some(c) = wrx.captures(&e.kind) {
                    ws.push(c[1].parse::<i64>().unwrap_or(0));
                }
            }
        }
        let len = r.get("length").and_then(|v| v.as_f64()).unwrap_or(0.0);
        if ss.is_empty() {
            continue;
        }
        let (s0, s1) = ss.iter().fold((f64::MAX, f64::MIN), |a, &x| (a.0.min(x), a.1.max(x)));
        if s1 - s0 <= len {
            continue;
        }
        let (mut pa, mut pb) = ((mx + ux * s0, mz + uz * s0), (mx + ux * s1, mz + uz * s1));
        if (ea.0 - mx) * ux + (ea.1 - mz) * uz > 0.0 {
            std::mem::swap(&mut pa, &mut pb);
        }
        for (k, v) in [("end_a", pa), ("end_b", pb), ("thr_a", pa), ("thr_b", pb)] {
            r.insert(k.into(), xz(v));
        }
        r.insert("length".into(), json!(round0(s1 - s0)));
        r.insert("length_source".into(), json!("network"));
        if let Some(w) = ws.iter().max() {
            r.insert("width".into(), json!(w));
        }
    }
    for r in rwys.iter_mut() {
        for k in ["thr_a", "thr_b", "end_a", "end_b", "pave_a", "pave_b"] {
            if let Some(p) = pt(r, k) {
                r.insert(format!("{k}_ll"), xz(m.ll(p.0, p.1)));
            }
        }
    }
    // aerodrome reference point
    let hard: Vec<&Map<String, Value>> = rwys.iter().filter(|r| !isgrass(r) && pt(r, "pave_a").is_some()).collect();
    let airbase = if !hard.is_empty() {
        let r = max_by_key(&hard, |r| r.get("pavement_length").and_then(|v| v.as_f64()).unwrap_or(0.0)).unwrap();
        let ((xa, za), (xb, zb)) = (pt(r, "pave_a").unwrap(), pt(r, "pave_b").unwrap());
        let (ax, az) = ((xa + xb) / 2.0, (za + zb) / 2.0);
        let mut hs: Vec<f64> = Vec::new();
        for r in &hard {
            let ((xa, za), (xb, zb)) = (pt(r, "pave_a").unwrap(), pt(r, "pave_b").unwrap());
            for t in [0.25, 0.5, 0.75] {
                let (px, pz) = (xa + (xb - xa) * t, za + (zb - za) * t);
                hs.extend(m.surface.heights(px - 30.0, pz - 30.0, px + 30.0, pz + 30.0, 32));
            }
        }
        hs.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let (la, lo) = m.ll(ax, az);
        json!({"name": disp, "x": ax, "z": az, "lat": la, "lon": lo,
               "alt": if hs.is_empty() { Value::Null } else { json!(round_n(hs[hs.len() / 2], 2)) },
               "source": "longest runway centre / pavement height"})
    } else {
        let soft: Vec<&Map<String, Value>> = rwys.iter().filter(|r| pt(r, "end_a").is_some() && pt(r, "end_b").is_some()).collect();
        let pads: Vec<&rn5::Node> = nodes.iter().filter(|n| n.kind.starts_with("stand")).collect();
        let (ax, az, src) = if !soft.is_empty() {
            let r = max_by_key(&soft, |r| r.get("length").and_then(|v| v.as_f64()).unwrap_or(0.0)).unwrap();
            let (a, b) = (pt(r, "end_a").unwrap(), pt(r, "end_b").unwrap());
            ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0, "grass runway centre / ground height")
        } else if !pads.is_empty() {
            let n = pads.len() as f64;
            (dcs_core::pysum(pads.iter().map(|p| p.x)) / n, dcs_core::pysum(pads.iter().map(|p| p.z)) / n, "centre of the pads / ground height")
        } else {
            (cx, cz, "network centre / ground height")
        };
        let mut hs = m.surface.heights(ax - 40.0, az - 40.0, ax + 40.0, az + 40.0, 0xFFFF_FFFF);
        hs.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let (la, lo) = m.ll(ax, az);
        json!({"name": disp, "x": ax, "z": az, "lat": la, "lon": lo,
               "alt": if hs.is_empty() { Value::Null } else { json!(round_n(hs[hs.len() / 2], 2)) }, "source": src})
    };
    // ramps
    let stands: Vec<&rn5::Node> = nodes.iter().filter(|n| n.kind.starts_with("stand")).collect();
    let rw_seg: Vec<((f64, f64), (f64, f64))> = rwys
        .iter()
        .filter(|r| !isgrass(r))
        .map(|r| (pt(r, "end_a").or(pt(r, "pave_a")).unwrap(), pt(r, "end_b").or(pt(r, "pave_b")).unwrap()))
        .collect();
    let pk: Vec<&rn5::Node> = stands.iter().copied().filter(|n| !n.kind.contains("vpp")).collect();
    let (rcx, rcz) = if pk.is_empty() {
        (cx, cz)
    } else {
        let n = pk.len() as f64;
        (dcs_core::pysum(pk.iter().map(|s| s.x)) / n, dcs_core::pysum(pk.iter().map(|s| s.z)) / n)
    };
    let rp = ramps(&pk, rcx, rcz, &rw_seg);
    // hold board text with a misplaced glyph: the runway pair with the same characters, nearest to the hold
    let rdist = |hx: f64, hz: f64, r: &Map<String, Value>| {
        let (Some((ax, az)), Some((bx, bz))) = (pt(r, "end_a"), pt(r, "end_b")) else { return f64::MAX };
        let l2 = (bx - ax).powf(2.0) + (bz - az).powf(2.0);
        let l2 = if l2 != 0.0 { l2 } else { 1.0 };
        let t = (((hx - ax) * (bx - ax) + (hz - az) * (bz - az)) / l2).clamp(0.0, 1.0);
        (hx - ax - t * (bx - ax)).hypot(hz - az - t * (bz - az))
    };
    let s = |r: &Map<String, Value>, k: &str| r.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
    let mut pairs: Vec<(String, usize)> = rwys.iter().enumerate().map(|(i, r)| (format!("{}-{}", s(r, "name_a"), s(r, "name_b")), i)).collect();
    pairs.extend(rwys.iter().enumerate().map(|(i, r)| (format!("{}-{}", s(r, "name_b"), s(r, "name_a")), i)));
    let sorted_chars = |t: &str| {
        let mut c: Vec<char> = t.chars().collect();
        c.sort();
        c
    };
    for h in holds.iter_mut() {
        if !h.runway.is_empty() && !pairs.iter().any(|p| p.0 == h.runway) {
            let same: Vec<&(String, usize)> = pairs.iter().filter(|p| sorted_chars(&p.0) == sorted_chars(&h.runway)).collect();
            if !same.is_empty() {
                let mut best = same[0];
                for q in &same {
                    if rdist(h.x, h.z, &rwys[q.1]) < rdist(h.x, h.z, &rwys[best.1]) {
                        best = q;
                    }
                }
                h.runway = best.0.clone();
            }
        }
    }
    // radio
    let code = {
        let c = m.preset_str("icao", &disp);
        if c.is_empty() { m.preset_str("highway", &disp) } else { c }
    };
    let callsign = m.preset_str("radio_callsigns", &disp);
    let mut radio = lua::radio(&m.terrain, &disp, &[]);
    if radio.is_empty() {
        let keys: Vec<&str> = [code.as_str(), callsign.as_str(), disp.as_str(), netname.as_str()].into_iter().collect();
        radio = lua::radio(&m.terrain, &netname, &keys);
    }
    // output
    let (clat, clon) = m.ll(cx, cz);
    let sign_json = |g: &Sign| {
        let (la, lo) = m.ll(g.x, g.z);
        let mut o = Map::new();
        o.insert("text".into(), json!(g.text));
        o.insert("glyphs".into(), json!(g.glyphs));
        o.insert("styles".into(), json!(g.styles));
        o.insert("parts".into(), json!(g.parts));
        o.insert("heading".into(), json!(g.heading));
        o.insert("x".into(), json!(g.x));
        o.insert("z".into(), json!(g.z));
        if let Some(f) = &g.faces {
            o.insert("faces".into(), json!(f));
        }
        o.insert("kind".into(), json!(g.kind));
        o.insert("location".into(), json!(g.location));
        o.insert("taxiway".into(), json!(g.taxiway));
        if let Some(r) = &g.runway {
            o.insert("runway".into(), json!(r));
        }
        o.insert("lat".into(), json!(la));
        o.insert("lon".into(), json!(lo));
        Value::Object(o)
    };
    let hold_json = |h: &Hold| {
        let (la, lo) = m.ll(h.x, h.z);
        let mut o = Map::new();
        o.insert("taxiway".into(), json!(h.taxiway));
        o.insert("runway".into(), json!(h.runway));
        o.insert("width".into(), json!(h.width));
        o.insert("x".into(), json!(h.x));
        o.insert("z".into(), json!(h.z));
        if let Some(s) = h.taxiway_source {
            o.insert("taxiway_source".into(), json!(s));
        }
        o.insert("lat".into(), json!(la));
        o.insert("lon".into(), json!(lo));
        Value::Object(o)
    };
    let node_json = |n: &rn5::Node| {
        let (la, lo) = m.ll(n.x, n.z);
        let mut o = Map::new();
        o.insert("index".into(), json!(n.index));
        o.insert("type".into(), json!(n.kind));
        o.insert("name".into(), json!(n.name));
        o.insert("x".into(), json!(n.x));
        o.insert("z".into(), json!(n.z));
        o.insert("h".into(), json!(n.h));
        o.insert("heading_grid".into(), json!(n.heading_grid));
        o.insert("edges".into(), json!(n.edges));
        if let Some(t) = &n.type_rn5 {
            o.insert("type_rn5".into(), json!(t));
        }
        o.insert("lat".into(), json!(la));
        o.insert("lon".into(), json!(lo));
        if n.kind.starts_with("stand") {
            if let Some(r) = rp.iter().find(|r| r.stands.contains(&n.name)) {
                // Python assigns every ramp in turn: the last ramp containing the name wins
                let last = rp.iter().filter(|r| r.stands.contains(&n.name)).last().unwrap_or(r);
                o.insert("ramp".into(), json!(last.name));
            }
        }
        Value::Object(o)
    };
    let beacon_json = |b: &lua::Beacon| {
        let f = b.freq_hz;
        json!({"airfield": b.airfield, "id": b.id, "type": b.kind, "callsign": b.callsign, "freq_hz": f,
               "channel": b.channel, "direction": b.direction, "x": b.x, "alt": b.alt, "z": b.z, "lat": b.lat, "lon": b.lon,
               "freq_mhz": f.filter(|v| *v != 0.0 && *v > 1e6).map(|v| v / 1e6),
               "freq_khz": f.filter(|v| *v != 0.0 && *v <= 1e6).map(|v| v / 1e3)})
    };
    let data = json!({
        "airfield": disp,
        "network_name": netname,
        "terrain": m.tname,
        "georef": {"source": geo_src, "max_error_m": round_n(m.proj.error_m, 2)},
        "center": {"x": cx, "z": cz, "lat": clat, "lon": clon},
        "radio_mhz": Value::Object(radio.iter().map(|(k, v)| (k.clone(), json!(v))).collect()),
        "beacons": own.iter().map(|b| beacon_json(b)).collect::<Vec<_>>(),
        "airbase": airbase,
        "ramps": rp.iter().map(|r| { let (la, lo) = m.ll(r.x, r.z);
            json!({"name": r.name, "x": r.x, "z": r.z, "stands": r.stands, "lat": la, "lon": lo}) }).collect::<Vec<_>>(),
        "signs": signs_.iter().map(sign_json).collect::<Vec<_>>(),
        "holds": holds.iter().map(hold_json).collect::<Vec<_>>(),
        "runway_geometry": rwys.into_iter().map(Value::Object).collect::<Vec<_>>(),
        "pavement": pavement,
        "buildings": buildings,
        "sign_parts": parts.iter().map(|p| json!({"part": p.part, "x": p.x, "z": p.z, "heading": p.heading})).collect::<Vec<_>>(),
        "network_types": {"edge": t_edge, "node": t_node},
        "nodes": nodes.iter().map(node_json).collect::<Vec<_>>(),
        "network": edges.iter().map(|e| json!({"index": e.index, "type": e.kind, "a": e.node_a, "b": e.node_b,
            "ll": e.pts.iter().map(|p| xz(m.ll(p.0, p.1))).collect::<Vec<_>>(),
            "xz": e.pts.iter().map(|p| json!([round_n(p.0, 2), round_n(p.1, 2)])).collect::<Vec<_>>()})).collect::<Vec<_>>(),
    });
    Ok((disp, data))
}
