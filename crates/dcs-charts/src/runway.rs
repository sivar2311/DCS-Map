//! Usable runway geometry: port of extract/runway_check.py (axis from rn4 / taxi network / hold signs,
//! pavement extent along the axis, axis refinement, width, transverse light rows = thresholds and ends).

use crate::py::{pmod, round0};
use dcs_core::{rn5, scn5::Scene, surface::Surface};
use regex::Regex;
use std::path::Path;
use std::sync::OnceLock;

/// nominal width of a runway end: rn5 edge width, unknown, or 'holds' (runway known only from hold signs)
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Wnom {
    None,
    Num(i64),
    Holds,
}

#[derive(Clone, Debug)]
pub struct End {
    pub des: String,
    pub x: f64,
    pub z: f64,
    pub hd: f64,
    pub wn: Wnom,
}

#[derive(Clone, Debug)]
pub struct Check {
    pub rwy: String,
    pub from_holds: bool,
    pub error: Option<&'static str>,
    pub pave_len: i64,
    pub width: i64,
    pub usable: Option<i64>,
    pub heading: f64,
    /// pave_a, pave_b, end_a, end_b, thr_a, thr_b (grid x, z)
    pub pave_a: (f64, f64),
    pub pave_b: (f64, f64),
    pub end_a: Option<(f64, f64)>,
    pub end_b: Option<(f64, f64)>,
    pub thr_a: Option<(f64, f64)>,
    pub thr_b: Option<(f64, f64)>,
}

/// scene lights used for runways: no glow, spot or omni lights, no approach or taxi lights
pub fn is_runway_light(n: &str) -> bool {
    !n.contains('@') && !n.contains("glow") && (n.contains("spot") || n.contains("omni")) && !n.starts_with("app") && !n.contains("taxi")
}

fn rows_along(mut pts: Vec<(f64, f64, String)>, gap: f64) -> Vec<Vec<(f64, f64, String)>> {
    pts.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap().then(a.1.partial_cmp(&b.1).unwrap()).then(a.2.cmp(&b.2)));
    let mut rows: Vec<Vec<(f64, f64, String)>> = Vec::new();
    let mut cur: Vec<(f64, f64, String)> = Vec::new();
    for q in pts {
        if let Some(last) = cur.last() {
            if q.0 - last.0 > gap {
                rows.push(std::mem::take(&mut cur));
            }
        }
        cur.push(q);
    }
    if !cur.is_empty() {
        rows.push(cur);
    }
    rows
}

/// fallback axes when the .rn4 has no 'k#DD' runway end: longest runway edges of the taxi network
pub fn network_ends(net: &rn5::Network) -> Vec<End> {
    static W: OnceLock<Regex> = OnceLock::new();
    let w = W.get_or_init(|| Regex::new(r"_(\d+)").unwrap());
    let mut segs: Vec<(f64, f64, f64, f64, f64, Option<i64>)> = Vec::new();
    for e in &net.edges {
        let tn = &e.kind;
        if (tn.starts_with("runway") || tn.starts_with("vpp")) && e.pts.len() >= 2 {
            let (a, b) = (e.pts[0], e.pts[e.pts.len() - 1]);
            let wn = w.captures(tn).and_then(|c| c[1].parse().ok());
            segs.push(((b.0 - a.0).hypot(b.1 - a.1), a.0, a.1, b.0, b.1, wn));
        }
    }
    segs.sort_by(|a, b| {
        (b.0, b.1, b.2, b.3, b.4).partial_cmp(&(a.0, a.1, a.2, a.3, a.4)).unwrap().then(b.5.cmp(&a.5))
    });
    let mut out: Vec<End> = Vec::new();
    for (l, xa, za, xb, zb, wn) in segs {
        if l < 300.0 {
            break;
        }
        let hd = pmod((zb - za).atan2(xb - xa).to_degrees(), 360.0);
        if out.iter().any(|o| {
            let h2 = o.hd.to_radians();
            (pmod(hd - o.hd + 90.0, 180.0) - 90.0).abs() < 5.0 && (-(xa - o.x) * h2.sin() + (za - o.z) * h2.cos()).abs() < 60.0
        }) {
            continue;
        }
        out.push(End { des: String::new(), x: (xa + xb) / 2.0, z: (za + zb) / 2.0, hd, wn: wn.map_or(Wnom::None, Wnom::Num) });
    }
    // parallel axes point the same way, so that they get the same number
    for i in 0..out.len() {
        for j in 0..i {
            let (e, f) = (out[i].hd, out[j].hd);
            if (pmod(e - f + 90.0, 180.0) - 90.0).abs() < 5.0 && (pmod(e - f + 180.0, 360.0) - 180.0).abs() > 90.0 {
                out[i].hd = pmod(out[i].hd + 180.0, 360.0);
            }
        }
    }
    // designators; parallel axes with the same number get L/R (left = smaller lateral offset)
    for e in out.iter_mut() {
        let n = round0(e.hd / 10.0).rem_euclid(36);
        e.des = format!("{:02}", if n == 0 { 36 } else { n });
    }
    let nums: Vec<String> = {
        let mut v: Vec<String> = out.iter().map(|e| e.des.clone()).collect();
        v.sort();
        v.dedup();
        v
    };
    for num in nums {
        let mut g: Vec<usize> = (0..out.len()).filter(|&i| out[i].des == num).collect();
        if g.len() == 2 {
            let a = out[g[0]].hd.to_radians();
            let key = |i: &usize| -out[*i].x * a.sin() + out[*i].z * a.cos();
            g.sort_by(|p, q| key(p).partial_cmp(&key(q)).unwrap());
            out[g[0]].des.push('L');
            out[g[1]].des.push('R');
        }
    }
    out
}

/// nominal width of the rn5 runway edge axis each rn4 runway end lies on; heading turned to the designator
pub fn snap_ends(ends: &[(String, f64, f64, f64)], axes: &[End], max_off: f64, max_dh: f64) -> Vec<End> {
    static D: OnceLock<Regex> = OnceLock::new();
    let d = D.get_or_init(|| Regex::new(r"^\d+").unwrap());
    let mut out = Vec::new();
    for (des, x0, z0, hd) in ends {
        let mut hd = *hd;
        let mut best: Option<(f64, Wnom)> = None;
        for a in axes {
            if (pmod(hd - a.hd + 90.0, 180.0) - 90.0).abs() > max_dh {
                continue;
            }
            let ar = a.hd.to_radians();
            let off = -(x0 - a.x) * ar.sin() + (z0 - a.z) * ar.cos();
            if off.abs() < max_off && best.map_or(true, |b| off.abs() < b.0.abs()) {
                best = Some((off, a.wn));
            }
        }
        if let Some(m) = d.find(des) {
            let n: f64 = m.as_str().parse().unwrap_or(0.0);
            if (pmod(hd - n * 10.0 + 180.0, 360.0) - 180.0).abs() > 90.0 {
                hd = pmod(hd + 180.0, 360.0);
            }
        }
        out.push(End { des: des.clone(), x: *x0, z: *z0, hd, wn: best.map_or(Wnom::None, |b| b.1) });
    }
    out
}

/// runway width from the edge lights (see runway_check.edge_light_width)
fn edge_light_width(objs: &[dcs_core::scn5::Instance], x0: f64, z0: f64, ux: f64, uz: f64, p0: f64, p1: f64, step: f64) -> Option<f64> {
    let l = p1 - p0;
    // insertion-ordered bins per side
    let mut side: [Vec<(i64, Vec<f64>)>; 2] = [Vec::new(), Vec::new()];
    for o in objs {
        let m = &o.model;
        if m.contains("blue") || m.contains("red") || m.contains("green") {
            continue;
        }
        let (dx, dz) = (o.x - x0, o.z - z0);
        let (s, t) = (dx * ux + dz * uz, -dx * uz + dz * ux);
        if p0 <= s && s <= p1 && 8.0 < t.abs() && t.abs() < 60.0 {
            let k = round0(t.abs() / step);
            let sd = &mut side[if t > 0.0 { 0 } else { 1 }];
            match sd.iter_mut().find(|e| e.0 == k) {
                Some(e) => e.1.push(s),
                None => sd.push((k, vec![s])),
            }
        }
    }
    let rows = |d: &Vec<(i64, Vec<f64>)>| -> Vec<i64> {
        let get = |k: i64| d.iter().find(|e| e.0 == k).map(|e| e.1.clone()).unwrap_or_default();
        let mut out = Vec::new();
        for (k, v0) in d {
            let mut v = get(k - 1);
            v.extend(v0.iter().copied());
            v.extend(get(k + 1));
            if v.len() >= 8 {
                let (mn, mx) = v.iter().fold((f64::MAX, f64::MIN), |a, &x| (a.0.min(x), a.1.max(x)));
                if mx - mn >= 0.5 * l {
                    out.push(*k);
                }
            }
        }
        out
    };
    let (a, b) = (rows(&side[0]), rows(&side[1]));
    let mut pairs: Vec<(i64, i64, i64)> = Vec::new();
    for &ka in &a {
        for &kb in &b {
            if (ka - kb).abs() <= 2 {
                pairs.push((ka + kb, ka, kb));
            }
        }
    }
    pairs.sort();
    pairs.first().map(|p| p.0 as f64 * step)
}

fn num(d: &str) -> Option<(i64, String)> {
    let i = d.find(|c: char| !c.is_ascii_digit()).unwrap_or(d.len());
    if i == 0 {
        return None;
    }
    Some((d[..i].parse().ok()?, d[i..].to_string()))
}

/// runways that only the hold signs know (McCarran 01L/19R); holds: (runway text, x, z)
pub fn hold_axes(scene: &Scene, holds: &[(String, f64, f64)], ends: &[End], box_r: f64) -> Vec<End> {
    static SPLIT: OnceLock<Regex> = OnceLock::new();
    let split = SPLIT.get_or_init(|| Regex::new(r"[-/ ]+").unwrap());
    let known: Vec<Option<(i64, String)>> = ends.iter().map(|e| num(&e.des)).collect();
    // groups by the set of the two designators, in order of appearance
    let mut groups: Vec<(Vec<String>, Vec<(f64, f64)>)> = Vec::new();
    for (txt, x, z) in holds {
        let ds: Vec<String> = split.split(txt).filter(|d| num(d).is_some()).map(String::from).collect();
        if ds.len() == 2 {
            let mut key = ds.clone();
            key.sort();
            key.dedup();
            match groups.iter_mut().find(|g| g.0 == key) {
                Some(g) => g.1.push((*x, *z)),
                None => groups.push((key, vec![(*x, *z)])),
            }
        }
    }
    let mut out = Vec::new();
    for (key, pts) in groups {
        let ds = key.clone();
        if pts.len() < 4 || ds.iter().any(|d| known.contains(&num(d))) {
            continue;
        }
        let n = pts.len() as f64;
        let mx = dcs_core::pysum(pts.iter().map(|p| p.0)) / n;
        let mz = dcs_core::pysum(pts.iter().map(|p| p.1)) / n;
        let sxx: f64 = dcs_core::pysum(pts.iter().map(|p| (p.0 - mx).powf(2.0)));
        let szz: f64 = dcs_core::pysum(pts.iter().map(|p| (p.1 - mz).powf(2.0)));
        let sxz: f64 = dcs_core::pysum(pts.iter().map(|p| (p.0 - mx) * (p.1 - mz)));
        let mut hd = pmod((0.5 * (2.0 * sxz).atan2(sxx - szz)).to_degrees(), 360.0);
        let spread = pts
            .iter()
            .map(|p| ((p.0 - mx) * hd.to_radians().cos() + (p.1 - mz) * hd.to_radians().sin()).abs())
            .fold(f64::MIN, f64::max);
        if spread < 300.0 {
            continue;
        }
        if ends.iter().any(|e| (pmod(e.hd - hd + 90.0, 180.0) - 90.0).abs() <= 10.0) {
            continue;
        }
        let des = ds[0].clone();
        if (pmod(hd - num(&des).unwrap().0 as f64 * 10.0 + 180.0, 360.0) - 180.0).abs() > 90.0 {
            hd = pmod(hd + 180.0, 360.0);
        }
        let (ux, uz) = (hd.to_radians().cos(), hd.to_radians().sin());
        let objs = scene.query(mx - box_r, mz - box_r, mx + box_r, mz + box_r, Some(&is_runway_light));
        let mut rows: Vec<(i64, Vec<f64>)> = Vec::new();
        for o in &objs {
            if ["blue", "red", "green"].iter().any(|c| o.model.contains(c)) {
                continue;
            }
            let (dx, dz) = (o.x - mx, o.z - mz);
            let (s, t) = (dx * ux + dz * uz, -dx * uz + dz * ux);
            if s.abs() < 2.0 * spread && t.abs() < 200.0 {
                let k = round0(t / 2.5);
                match rows.iter_mut().find(|r| r.0 == k) {
                    Some(r) => r.1.push(s),
                    None => rows.push((k, vec![s])),
                }
            }
        }
        let get = |k: i64| rows.iter().find(|r| r.0 == k).map(|r| r.1.clone()).unwrap_or_default();
        let mut good: Vec<i64> = rows
            .iter()
            .filter(|(k, v0)| {
                let mut v = get(k - 1);
                v.extend(v0.iter().copied());
                v.extend(get(k + 1));
                v.len() >= 8 && {
                    let (mn, mx_) = v.iter().fold((f64::MAX, f64::MIN), |a, &x| (a.0.min(x), a.1.max(x)));
                    mx_ - mn >= spread
                }
            })
            .map(|r| r.0)
            .collect();
        good.sort();
        let mut pairs: Vec<(i64, i64, i64)> = Vec::new();
        for &a in &good {
            for &b in &good {
                let d = (b - a) as f64;
                if 25.0 / 2.5 <= d && d <= 75.0 / 2.5 {
                    pairs.push(((a + b).abs(), a, b));
                }
            }
        }
        let off = if let Some(&(_, a, b)) = pairs.iter().min() {
            (a + b) as f64 / 2.0 * 2.5
        } else {
            let lat: Vec<f64> = pts.iter().map(|p| -(p.0 - mx) * uz + (p.1 - mz) * ux).collect();
            let mut pos: Vec<f64> = lat.iter().copied().filter(|t| *t > 0.0).collect();
            let mut neg: Vec<f64> = lat.iter().copied().filter(|t| *t < 0.0).collect();
            pos.sort_by(|a, b| a.partial_cmp(b).unwrap());
            neg.sort_by(|a, b| a.partial_cmp(b).unwrap());
            if pos.len() < 2 || neg.len() < 2 {
                continue;
            }
            (pos[pos.len() / 2] + neg[neg.len() / 2]) / 2.0
        };
        out.push(End { des, x: mx - uz * off, z: mz + ux * off, hd, wn: Wnom::Holds });
    }
    out
}

pub struct Ctx<'a> {
    pub surface: &'a Surface,
    pub scene: &'a Scene,
}

fn local(tri: &[[(f64, f64); 3]], x0: f64, z0: f64, ux: f64, uz: f64) -> Vec<[(f64, f64); 3]> {
    tri.iter()
        .filter_map(|t3| {
            let p = t3.map(|q| ((q.0 - x0) * ux + (q.1 - z0) * uz, -(q.0 - x0) * uz + (q.1 - z0) * ux));
            (p.iter().map(|v| v.1.abs()).fold(f64::MAX, f64::min) < 120.0).then_some(p)
        })
        .collect()
}

fn inside(loc: &[[(f64, f64); 3]], s: f64, t: f64) -> bool {
    for [a, b, c] in loc {
        let d = (b.0 - a.0) * (c.1 - a.1) - (c.0 - a.0) * (b.1 - a.1);
        if d == 0.0 {
            continue;
        }
        let u = ((s - a.0) * (c.1 - a.1) - (c.0 - a.0) * (t - a.1)) / d;
        let v = ((b.0 - a.0) * (t - a.1) - (s - a.0) * (b.1 - a.1)) / d;
        if u >= -1e-6 && v >= -1e-6 && u + v <= 1.0 + 1e-6 {
            return true;
        }
    }
    false
}

pub fn check(ctx: &Ctx, terrain: &Path, name: &str, net: Option<&rn5::Network>, holds: &[(String, f64, f64)]) -> Vec<Check> {
    let rn4 = terrain.join("AirfieldsTaxiways").join(format!("{name}.rn4"));
    let raw = if rn4.exists() { rn5::rn4_ends(&rn4) } else { vec![] };
    let axes = net.map(network_ends).unwrap_or_default();
    let mut ends = if !raw.is_empty() { snap_ends(&raw, &axes, 250.0, 10.0) } else { axes };
    let extra = hold_axes(ctx.scene, holds, &ends, 3000.0);
    ends.extend(extra);
    let mut out = Vec::new();
    for e in ends {
        let (mut x0, mut z0) = (e.x, e.z);
        let mut a = e.hd.to_radians();
        let (mut ux, mut uz) = (a.cos(), a.sin());
        let bx = (x0 - 7000.0, z0 - 7000.0, x0 + 7000.0, z0 + 7000.0);
        let tri = ctx.surface.triangles(bx.0, bx.1, bx.2, bx.3, 32);
        let mut loc = local(&tri, x0, z0, ux, uz);
        let cov = |loc: &[[(f64, f64); 3]], s: f64| [-8.0, 0.0, 8.0].iter().filter(|t| inside(loc, s, **t)).count() >= 2;
        let from_holds = e.wn == Wnom::Holds;
        if !cov(&loc, 0.0) {
            out.push(Check {
                rwy: e.des.clone(),
                from_holds,
                error: Some("rn4 end not on runway pavement"),
                pave_len: 0,
                width: 0,
                usable: None,
                heading: 0.0,
                pave_a: (0.0, 0.0),
                pave_b: (0.0, 0.0),
                end_a: None,
                end_b: None,
                thr_a: None,
                thr_b: None,
            });
            continue;
        }
        let extent = |loc: &[[(f64, f64); 3]]| -> (i64, i64) {
            let mut p0 = 0i64;
            while p0 > -6000 && cov(loc, (p0 - 5) as f64) {
                p0 -= 5;
            }
            let mut p1 = 0i64;
            while p1 < 7000 && cov(loc, (p1 + 5) as f64) {
                p1 += 5;
            }
            (p0, p1)
        };
        let (mut p0, mut p1) = extent(&loc);
        for _ in 0..4 {
            let st: Vec<f64> = [0.1, 0.25, 0.4, 0.55, 0.7, 0.85].iter().map(|f| p0 as f64 + (p1 - p0) as f64 * f).collect();
            let mut cs: Vec<(f64, f64)> = Vec::new();
            for s in st {
                if !inside(&loc, s, 0.0) {
                    continue;
                }
                let (mut r, mut l) = (0i64, 0i64);
                while r < 90 && inside(&loc, s, (r + 1) as f64) {
                    r += 1;
                }
                while l < 90 && inside(&loc, s, -((l + 1) as f64)) {
                    l += 1;
                }
                if r < 90 && l < 90 {
                    cs.push((s, (r - l) as f64 / 2.0));
                }
            }
            if cs.len() < 3 {
                break;
            }
            let n = cs.len() as f64;
            let ms = dcs_core::pysum(cs.iter().map(|c| c.0)) / n;
            let mc = dcs_core::pysum(cs.iter().map(|c| c.1)) / n;
            let den: f64 = dcs_core::pysum(cs.iter().map(|c| (c.0 - ms).powf(2.0)));
            let k = dcs_core::pysum(cs.iter().map(|c| (c.0 - ms) * (c.1 - mc))) / if den != 0.0 { den } else { 1.0 };
            let off = mc - k * ms;
            if k.abs() < 1e-4 && off.abs() < 0.5 {
                break;
            }
            let ang = k.atan();
            x0 += -uz * off;
            z0 += ux * off;
            a += ang;
            ux = a.cos();
            uz = a.sin();
            loc = local(&tri, x0, z0, ux, uz);
            (p0, p1) = extent(&loc);
        }
        // width at mid runway
        let sm = (p0 + p1) as f64 / 2.0;
        let (mut wl, mut wr) = (0i64, 0i64);
        while wr < 80 && inside(&loc, sm, (wr + 1) as f64) {
            wr += 1;
        }
        while wl < 80 && inside(&loc, sm, -((wl + 1) as f64)) {
            wl += 1;
        }
        let mut width: f64 = (wl + wr).max(20) as f64;
        let objs = ctx.scene.query(bx.0, bx.1, bx.2, bx.3, Some(&is_runway_light));
        let (pf0, pf1) = (p0 as f64, p1 as f64);
        let light_rows = |w: f64| -> Vec<(f64, bool, bool)> {
            let mut pts = Vec::new();
            for o in &objs {
                let (dx, dz) = (o.x - x0, o.z - z0);
                let (s, t) = (dx * ux + dz * uz, -dx * uz + dz * ux);
                if pf0 - 30.0 <= s && s <= pf1 + 30.0 && t.abs() < w / 2.0 + 8.0 {
                    pts.push((s, t, o.model.clone()));
                }
            }
            let mut r_ = Vec::new();
            for r in rows_along(pts, 6.0) {
                let (mn, mx) = r.iter().fold((f64::MAX, f64::MIN), |a, q| (a.0.min(q.1), a.1.max(q.1)));
                if r.len() >= 6 && mx - mn >= 0.6 * w {
                    let n = r.len() as f64;
                    r_.push((
                        dcs_core::pysum(r.iter().map(|q| q.0)) / n,
                        r.iter().filter(|q| q.2.contains("green")).count() >= 3,
                        r.iter().filter(|q| q.2.contains("red")).count() >= 3,
                    ));
                }
            }
            r_
        };
        let mut rows = light_rows(width);
        if width > 120.0 {
            if let Wnom::Num(wn) = e.wn {
                if wn >= 30 {
                    let rn = light_rows(wn as f64);
                    if rn.iter().any(|r| r.2) {
                        width = wn as f64;
                        rows = rn;
                    }
                }
            }
        }
        if width > 120.0 {
            if let Some(we) = edge_light_width(&objs, x0, z0, ux, uz, pf0, pf1, 2.5) {
                let re_ = light_rows(we);
                if re_.iter().any(|r| r.2) {
                    width = we;
                    rows = re_;
                }
            }
        }
        if width > 120.0 && from_holds {
            width = 45.0;
            rows = light_rows(45.0);
        }
        let l = pf1 - pf0;
        let pick = |vals: &[f64], target: f64, lim: f64| -> Option<f64> {
            let mut best: Option<f64> = None;
            for &v in vals {
                if (v - target).abs() < lim && best.map_or(true, |b| (v - target).abs() < (b - target).abs()) {
                    best = Some(v);
                }
            }
            best
        };
        let reds: Vec<f64> = rows.iter().filter(|r| r.2).map(|r| r.0).collect();
        let greens: Vec<f64> = rows.iter().filter(|r| r.1).map(|r| r.0).collect();
        let (ea, eb) = (pick(&reds, pf0, 0.35 * l), pick(&reds, pf1, 0.35 * l));
        let (ta, tb) = (pick(&greens, pf0, 0.35 * l), pick(&greens, pf1, 0.35 * l));
        let q = |s: f64| (x0 + ux * s, z0 + uz * s);
        out.push(Check {
            rwy: e.des.clone(),
            from_holds,
            error: None,
            pave_len: round0(l),
            width: round0(width),
            usable: match (ea, eb) {
                (Some(a_), Some(b_)) => Some(round0(b_ - a_)),
                _ => None,
            },
            heading: pmod(a.to_degrees(), 360.0),
            pave_a: q(pf0),
            pave_b: q(pf1),
            end_a: ea.map(q),
            end_b: eb.map(q),
            thr_a: ta.map(q),
            thr_b: tb.map(q),
        });
    }
    out
}
