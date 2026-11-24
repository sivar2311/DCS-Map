//! Aerodrome chart sheets: port of BaseChart (render/common/base.py), GndChart and HoldsChart
//! (render/gnd/chart.py). Every float operation follows the Python order, so that the SVG comes out the same.

use crate::pilpoly::Mask;
use crate::placer::{hit_list, seg, text_boxes, Bx, Cand, Placer};
use crate::py::{pmod, round0, round_n};
use crate::select::{naming, Naming};
use crate::svg::*;
use dcs_core::pysum;
use indexmap::IndexMap;
use regex::Regex;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

pub(crate) type Pt = (f64, f64);

pub(crate) fn fv(v: &Value, k: &str) -> Option<f64> {
    v.get(k).and_then(|x| x.as_f64())
}
pub(crate) fn sv<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(|x| x.as_str()).unwrap_or("")
}
pub(crate) fn av<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    v.get(k).and_then(|x| x.as_array()).map(|a| a.as_slice()).unwrap_or(&[])
}
pub(crate) fn llp(v: &Value) -> Pt {
    (v[0].as_f64().unwrap_or(0.0), v[1].as_f64().unwrap_or(0.0))
}
pub(crate) fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64() != Some(0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Object(o)) => !o.is_empty(),
    }
}
pub(crate) fn hyp(a: Pt, b: Pt) -> f64 {
    (b.0 - a.0).hypot(b.1 - a.1)
}
pub(crate) fn plen(p: &[Pt]) -> f64 {
    pysum(p.windows(2).map(|w| hyp(w[0], w[1])))
}
pub(crate) fn dseg(p: Pt, a: Pt, b: Pt) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let mut l2 = dx * dx + dy * dy;
    if l2 == 0.0 {
        l2 = 1.0;
    }
    let t = (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / l2).min(1.0).max(0.0);
    (p.0 - a.0 - t * dx).hypot(p.1 - a.1 - t * dy)
}
pub(crate) fn dpoly(p: Pt, pp: &[Pt]) -> f64 {
    pp.windows(2).map(|w| dseg(p, w[0], w[1])).fold(f64::INFINITY, f64::min)
}
pub(crate) fn fmin<I: Iterator<Item = f64>>(it: I, default: f64) -> f64 {
    let mut m: Option<f64> = None;
    for v in it {
        if m.map_or(true, |x| v < x) {
            m = Some(v);
        }
    }
    m.unwrap_or(default)
}
pub(crate) fn crosses(p1: Pt, p2: Pt, a: Pt, b: Pt) -> bool {
    let o = |p: Pt, q: Pt, r: Pt| (q.0 - p.0) * (r.1 - p.1) - (q.1 - p.1) * (r.0 - p.0);
    o(p1, p2, a) * o(p1, p2, b) < 0.0 && o(a, b, p1) * o(a, b, p2) < 0.0
}
pub(crate) fn re(s: &str) -> Regex {
    Regex::new(s).unwrap()
}

#[derive(Clone, Debug)]
pub struct Rw {
    pub a: String,
    pub b: String,
    pub ea: Pt,
    pub eb: Pt,
    pub ta: Pt,
    pub tb: Pt,
    pub l: f64,
    pub da: f64,
    pub db: f64,
    pub hda: f64,
    pub hdb: f64,
    pub thr_a_ll: Pt,
    pub thr_b_ll: Pt,
}

pub struct Chart {
    pub af: String,
    pub d: Value,
    pub nm: Naming,
    pub numbered: bool,
    pub sheet: Option<u32>,
    pub total: Option<u32>,
    pub filename: String,
    pub magvar: Option<f64>,
    pub magyear: f64,
    pub holds_sheet: bool,
    /// map viewer: no variation drawn in; course numbers and the north arrow are placeholders (CRS_TOKEN, NA_TOKEN)
    pub deferred: bool,
    gnd_without_table: bool,
    pub(crate) map_bottom: i64,
    pub(crate) mlon: f64,
    pub(crate) cg: f64,
    pub(crate) sg: f64,
    pub s: f64,
    pub(crate) cx: f64,
    pub(crate) cy: f64,
    pub(crate) box_corner: (i64, i64),
    pub(crate) fit_ok: bool,
    pub(crate) fit_f: f64,
    pub scale_den: i64,
    pub(crate) desig: Vec<(String, f64, f64, f64, Bx)>,
    pub(crate) content_pts: Vec<Pt>,
    pub(crate) frame_items: Vec<String>,
    pub focus: Vec<String>,
    pub detail: IndexMap<String, u32>,
    pub insets: Vec<String>,
    pub inset_failed: bool,
    pub crowded: std::collections::BTreeSet<String>,
    pub(crate) base: Vec<String>,
}

pub struct HoldsLayout {
    pub holds: Vec<Value>,
    pub nrow: usize,
    pub cols: usize,
    pub bw: i64,
    pub bh: i64,
}

impl Chart {
    /// airfield (display name), its data, the map preset, airfields charted in the repository (chart numbers)
    pub fn new(af: &str, mut d: Value, preset: &Value, charted: Option<&[String]>, numbered: bool, page: Option<u32>) -> Chart {
        let nm = naming(af, &d, preset, charted);
        let mlon = 1852.0 * nm.lat0.to_radians().cos();
        let (cg, sg) = (nm.gamma.to_radians().cos(), nm.gamma.to_radians().sin());
        let pre = if numbered { format!("{}_", nm.number) } else { String::new() };
        let filename = format!("{pre}GND_{}_{}{}", nm.code, nm.fname, page.map(|p| format!("_P{p}")).unwrap_or_default());
        let mut c = Chart {
            af: af.into(),
            d: Value::Null,
            nm,
            numbered,
            sheet: page,
            total: None,
            filename,
            magvar: None,
            magyear: 0.0,
            holds_sheet: false,
            deferred: false,
            gnd_without_table: false,
            map_bottom: MY1,
            mlon,
            cg,
            sg,
            s: 1.0,
            cx: 0.0,
            cy: 0.0,
            box_corner: (MX0 + 10, MY0 + 10),
            fit_ok: false,
            fit_f: 0.0,
            scale_den: 0,
            desig: vec![],
            content_pts: vec![],
            frame_items: vec![],
            focus: vec![],
            detail: IndexMap::new(),
            insets: vec![],
            inset_failed: false,
            crowded: Default::default(),
            base: vec![],
        };
        // keep only pavement that belongs to this airfield: within 400 m of its taxi network
        let net: Vec<Pt> = av(&d, "network").iter().flat_map(|e| av(e, "ll").iter().map(|q| c.m(llp(q))).collect::<Vec<_>>()).collect();
        let mut grid: HashMap<(i64, i64), Vec<Pt>> = HashMap::new();
        for q in &net {
            grid.entry(((q.0 / 400.0).floor() as i64, (q.1 / 400.0).floor() as i64)).or_default().push(*q);
        }
        let fine: HashSet<(i64, i64)> = net.iter().map(|q| ((q.0 / 100.0).floor() as i64, (q.1 / 100.0).floor() as i64)).collect();
        let near = |q: Pt| -> bool {
            let (fx, fy) = ((q.0 / 100.0).floor() as i64, (q.1 / 100.0).floor() as i64);
            if (-1..=1).any(|i| (-1..=1).any(|j| fine.contains(&(fx + i, fy + j)))) {
                return true;
            }
            let (gx, gy) = ((q.0 / 400.0).floor() as i64, (q.1 / 400.0).floor() as i64);
            (-1..=1).any(|i| (-1..=1).any(|j| grid.get(&(gx + i, gy + j)).is_some_and(|v| v.iter().any(|r| (q.0 - r.0).hypot(q.1 - r.1) < 400.0))))
        };
        let pave: Vec<Value> = av(&d, "pavement").iter().filter(|t| near(c.m(llp(&t[0])))).cloned().collect();
        let bld: Vec<Value> = av(&d, "buildings").iter().filter(|b| near(c.m((fv(b, "lat").unwrap(), fv(b, "lon").unwrap())))).cloned().collect();
        d["pavement"] = Value::Array(pave);
        d["buildings"] = Value::Array(bld);
        c.d = d;
        c
    }

    /// magnetic variation (east positive) of the airfield for the decimal year
    pub fn set_magvar(&mut self, year: f64, models: Option<&[dcs_core::magvar::Model]>) {
        self.magyear = year;
        self.magvar = models.and_then(|m| dcs_core::magvar::declination(self.nm.lat0, self.nm.lon0, year, m, 0.0));
    }

    pub(crate) fn m(&self, q: Pt) -> Pt {
        let (lat, lon) = q;
        let e = (lon - self.nm.lon0) * 60.0 * self.mlon;
        let n = (lat - self.nm.lat0) * 60.0 * 1852.0;
        (e * self.cg + n * self.sg, -e * self.sg + n * self.cg)
    }
    pub(crate) fn ll(&self, x: f64, y: f64) -> Pt {
        let (e, n) = (x * self.cg - y * self.sg, x * self.sg + y * self.cg);
        (self.nm.lat0 + n / 1852.0 / 60.0, self.nm.lon0 + e / self.mlon / 60.0)
    }
    pub(crate) fn p(&self, q: Pt) -> Pt {
        (CX + (q.0 - self.cx) * self.s, CY - (q.1 - self.cy) * self.s)
    }
    pub(crate) fn pl(&self, q: Pt) -> Pt {
        self.p(self.m(q))
    }
    pub(crate) fn plv(&self, v: &Value) -> Pt {
        self.pl((fv(v, "lat").unwrap_or(0.0), fv(v, "lon").unwrap_or(0.0)))
    }
    pub(crate) fn inv(&self, px: f64, py: f64) -> Pt {
        self.ll(self.cx + (px - CX) / self.s, self.cy - (py - CY) / self.s)
    }

    pub(crate) fn fit(&mut self, bw: i64, bh: i64) {
        let mut p: Vec<Pt> = av(&self.d, "pavement").iter().flat_map(|t| t.as_array().unwrap().iter().map(|q| self.m(llp(q))).collect::<Vec<_>>()).collect();
        if p.is_empty() {
            p = av(&self.d, "network").iter().flat_map(|e| av(e, "ll").iter().map(|q| self.m(llp(q))).collect::<Vec<_>>()).collect();
        }
        if p.is_empty() {
            let pads: Vec<Pt> = av(&self.d, "nodes")
                .iter()
                .filter(|n| sv(n, "type").starts_with("stand") && n.get("lat").is_some())
                .map(|n| self.m((fv(n, "lat").unwrap(), fv(n, "lon").unwrap())))
                .collect();
            if !pads.is_empty() {
                let mx_ = (pads.iter().map(|q| q.0).fold(f64::INFINITY, f64::min) + pads.iter().map(|q| q.0).fold(f64::NEG_INFINITY, f64::max)) / 2.0;
                let my_ = (pads.iter().map(|q| q.1).fold(f64::INFINITY, f64::min) + pads.iter().map(|q| q.1).fold(f64::NEG_INFINITY, f64::max)) / 2.0;
                p = pads.clone();
                for dx in [-200.0, 200.0] {
                    for dy in [-200.0, 200.0] {
                        p.push((mx_ + dx, my_ + dy));
                    }
                }
            }
        }
        if p.is_empty() {
            for dx in [-1500.0, 1500.0] {
                for dy in [-1500.0, 1500.0] {
                    p.push((dx, dy));
                }
            }
        }
        let expanded = self.map_bottom != MY1;
        let unboxed = (self.gnd_without_table || expanded) && bw == 0 && bh == 0;
        let step = if unboxed { 1 } else { (p.len() / 4000).max(1) };
        let mut p: Vec<Pt> = p.into_iter().step_by(step).collect();
        if expanded {
            p.extend(av(&self.d, "nodes").iter()
                .filter(|n| sv(n, "type").starts_with("stand"))
                .filter_map(|n| Some(self.m((fv(n, "lat")?, fv(n, "lon")?)))));
        } else if unboxed {
            p.extend(av(&self.d, "holds").iter()
                .filter_map(|h| Some(self.m((fv(h, "lat")?, fv(h, "lon")?)))));
        }
        for r in av(&self.d, "runway_geometry") {
            for k in ["end_a_ll", "end_b_ll"] {
                if truthy(r.get(k)) {
                    let e = self.m(llp(&r[k]));
                    for dx in [-80.0, 80.0] {
                        for dy in [-80.0, 80.0] {
                            p.push((e.0 + dx, e.1 + dy));
                        }
                    }
                }
            }
        }
        let x0 = p.iter().map(|q| q.0).fold(f64::INFINITY, f64::min);
        let x1 = p.iter().map(|q| q.0).fold(f64::NEG_INFINITY, f64::max);
        let y0 = p.iter().map(|q| q.1).fold(f64::INFINITY, f64::min);
        let y1 = p.iter().map(|q| q.1).fold(f64::NEG_INFINITY, f64::max);
        let s0 = ((MX1 - MX0 - 70) as f64 / (x1 - x0)).min((self.map_bottom - MY0 - 70) as f64 / (y1 - y0));
        if unboxed {
            self.s = s0;
            self.cx = (x0 + x1) / 2.0;
            self.cy = (y0 + y1) / 2.0;
            if expanded {
                self.cy += (self.map_bottom - MY1) as f64 / (2.0 * self.s);
            }
            self.scale_den = round0((1000.0 / 0.2646) / self.s / 500.0) * 500;
            self.fit_ok = true;
            self.fit_f = 1.0;
            return;
        }
        let mut align: Vec<(f64, f64)> = (0..11).flat_map(|ax| (0..11).map(move |ay| (ax as f64 / 10.0, ay as f64 / 10.0))).collect();
        align.sort_by(|a, b| {
            let ka = ((a.0 - 0.5).abs() + (a.1 - 0.5).abs(), (a.0 - 0.5).abs());
            let kb = ((b.0 - 0.5).abs() + (b.1 - 0.5).abs(), (b.0 - 0.5).abs());
            ka.partial_cmp(&kb).unwrap()
        });
        let mut best: Option<(f64, f64, f64, (i64, i64))> = None;
        'outer: for f in [1.0, 0.95, 0.9, 0.85, 0.8, 0.75, 0.7, 0.65, 0.6] {
            let s_ = s0 * f;
            for &(ax_, ay_) in &align {
                let (w, h) = ((x1 - x0) * s_, (y1 - y0) * s_);
                let left = (MX0 + 35) as f64 + ax_ * ((MX1 - MX0 - 70) as f64 - w);
                let top = (MY0 + 35) as f64 + ay_ * ((MY1 - MY0 - 70) as f64 - h);
                let cx = x0 + (CX - left) / s_;
                let cy = y1 - (CY - top) / s_;
                let pts: Vec<Pt> = p.iter().map(|q| (CX + (q.0 - cx) * s_, CY - (q.1 - cy) * s_)).collect();
                for c in [(MX0 + 10, MY0 + 10), (MX1 - 10 - bw, MY0 + 10), (MX0 + 10, MY1 - 10 - bh), (MX1 - 10 - bw, MY1 - 10 - bh)] {
                    let (c0, c1) = (c.0 as f64, c.1 as f64);
                    if !pts.iter().any(|q| c0 - 8.0 < q.0 && q.0 < c0 + bw as f64 + 8.0 && c1 - 8.0 < q.1 && q.1 < c1 + bh as f64 + 8.0) {
                        best = Some((s_, cx, cy, c));
                        break 'outer;
                    }
                }
            }
        }
        self.fit_ok = best.is_some();
        self.fit_f = best.map_or(0.0, |b| b.0 / s0);
        let b = best.unwrap_or((s0 * 0.6, (x0 + x1) / 2.0, (y0 + y1) / 2.0, (MX0 + 10, MY0 + 10)));
        (self.s, self.cx, self.cy, self.box_corner) = b;
        let den = 1.0 / (self.s / (1000.0 / 0.2646));
        self.scale_den = round0(den / 500.0) * 500;
    }

    // -------------------------------------------------------------- runways
    pub(crate) fn runway_fallback(&self) -> Vec<Value> {
        let mut res: Vec<(Pt, Value)> = vec![];
        for e in av(&self.d, "network") {
            let t = sv(e, "type");
            if !(t.starts_with("runway") || t == "vpp") {
                continue;
            }
            let ll = av(e, "ll");
            let (a, b) = (self.m(llp(&ll[0])), self.m(llp(&ll[ll.len() - 1])));
            let l = hyp(a, b);
            if l < 500.0 || res.iter().any(|r| (a.0 - r.0 .0).hypot(a.1 - r.0 .1) < 300.0) {
                continue;
            }
            let (ux, uy) = ((b.0 - a.0) / l, (b.1 - a.1) / l);
            let mut ss: Vec<f64> = vec![];
            for t in av(&self.d, "pavement") {
                for v in t.as_array().unwrap() {
                    let q = self.m(llp(v));
                    if (-(q.0 - a.0) * uy + (q.1 - a.1) * ux).abs() < 25.0 {
                        ss.push((q.0 - a.0) * ux + (q.1 - a.1) * uy);
                    }
                }
            }
            let (s0, s1) = if ss.is_empty() {
                (0.0, l)
            } else {
                (ss.iter().copied().fold(f64::INFINITY, f64::min), ss.iter().copied().fold(f64::NEG_INFINITY, f64::max))
            };
            let ea = (a.0 + ux * s0, a.1 + uy * s0);
            let eb = (a.0 + ux * s1, a.1 + uy * s1);
            let hd = pmod(ux.atan2(uy).to_degrees(), 360.0);
            let mut n1 = round0(hd / 10.0).rem_euclid(36);
            if n1 == 0 {
                n1 = 36;
            }
            let n2 = (n1 + 17).rem_euclid(36) + 1;
            let (la, lb) = (self.ll(ea.0, ea.1), self.ll(eb.0, eb.1));
            res.push((
                a,
                json!({"name_a": format!("{n1:02}"), "name_b": format!("{n2:02}"), "heading_grid": hd, "length": s1 - s0,
                       "end_a_ll": [la.0, la.1], "end_b_ll": [lb.0, lb.1]}),
            ));
        }
        res.into_iter().map(|r| r.1).collect()
    }

    pub fn runways(&mut self) -> Vec<Rw> {
        let mut out = vec![];
        let good = av(&self.d, "runway_geometry").iter().any(|r| truthy(r.get("end_a_ll")) && truthy(r.get("end_b_ll")));
        if !good {
            let known: Vec<Value> = av(&self.d, "runway_geometry").to_vec();
            let mut fb = self.runway_fallback();
            for f_ in fb.iter_mut() {
                for k in &known {
                    let (kh, fh) = (fv(k, "heading_grid").unwrap_or(0.0), fv(f_, "heading_grid").unwrap());
                    if (pmod((kh - fh) + 90.0, 180.0) - 90.0).abs() < 15.0 {
                        let same = (pmod((kh - fh) + 180.0, 360.0) - 180.0).abs() < 90.0;
                        let (na, nb) = (k["name_a"].clone(), k["name_b"].clone());
                        if same {
                            f_["name_a"] = na;
                            f_["name_b"] = nb;
                        } else {
                            f_["name_a"] = nb;
                            f_["name_b"] = na;
                        }
                    }
                }
            }
            self.d["runway_geometry"] = Value::Array(fb);
        }
        let terrain = sv(&self.d, "terrain").to_string();
        for r in av(&self.d, "runway_geometry") {
            if !(truthy(r.get("end_a_ll")) && truthy(r.get("end_b_ll"))) {
                continue;
            }
            let (ea, eb) = (self.pl(llp(&r["end_a_ll"])), self.pl(llp(&r["end_b_ll"])));
            let ta = if truthy(r.get("thr_a_ll")) { self.pl(llp(&r["thr_a_ll"])) } else { ea };
            let tb = if truthy(r.get("thr_b_ll")) { self.pl(llp(&r["thr_b_ll"])) } else { eb };
            let lpx = hyp(ea, eb);
            let l = match fv(r, "length") {
                Some(v) if v != 0.0 => v,
                _ => lpx / self.s,
            };
            if lpx < 1.0 {
                continue;
            }
            let k = l / lpx;
            let da = hyp(ea, ta) * k;
            let db = hyp(eb, tb) * k;
            let mut hd = pmod(fv(r, "heading_grid").unwrap_or(0.0), 360.0);
            if let Some(var) = self.magvar {
                hd = pmod(hd - var, 360.0);
            } else if !self.deferred && terrain == "Caucasus" {
                let (la1, lo1) = llp(&r["end_a_ll"]);
                let (la2, lo2) = llp(&r["end_b_ll"]);
                let tru = pmod(((lo2 - lo1) * la1.to_radians().cos()).atan2(la2 - la1).to_degrees(), 360.0);
                hd = pmod(tru - 6.0, 360.0);
            }
            let thr = |k: &str, e: &str| if truthy(r.get(k)) { llp(&r[k]) } else { llp(&r[e]) };
            out.push(Rw {
                a: sv(r, "name_a").into(),
                b: sv(r, "name_b").into(),
                ea,
                eb,
                ta,
                tb,
                l,
                da,
                db,
                hda: hd,
                hdb: pmod(hd + 180.0, 360.0),
                thr_a_ll: thr("thr_a_ll", "end_a_ll"),
                thr_b_ll: thr("thr_b_ll", "end_b_ll"),
            });
        }
        out
    }

    pub(crate) fn grass_field(&self) -> bool {
        let rg = av(&self.d, "runway_geometry");
        !rg.is_empty() && rg.iter().all(|r| truthy(r.get("grass")))
    }

    pub(crate) fn rwy_width(&self) -> i64 {
        let rx = re(r"^runway_(\d+)m");
        av(&self.d, "network").iter().filter_map(|e| rx.captures(sv(e, "type")).map(|c| c[1].parse::<i64>().unwrap())).max().unwrap_or(45)
    }

    /// (type, callsign, frequency, channel, lat, lon)
    pub(crate) fn navaids(&self) -> Vec<(String, String, String, String, f64, f64)> {
        let mut out = vec![];
        for b in av(&self.d, "beacons") {
            let t = sv(b, "type");
            let (la, lo) = (fv(b, "lat").unwrap_or(0.0), fv(b, "lon").unwrap_or(0.0));
            if ["VOR", "VOR_DME", "VORTAC", "TACAN", "AIRPORT_TACAN"].contains(&t) {
                let mut f = if truthy(b.get("freq_mhz")) { format!("{:.2}", fv(b, "freq_mhz").unwrap()) } else { String::new() };
                let ch = if truthy(b.get("channel")) { format!("{}X", fv(b, "channel").unwrap() as i64) } else { String::new() };
                if t.contains("TACAN") && !ch.is_empty() {
                    f = String::new();
                }
                out.push((t.replace('_', "/"), sv(b, "callsign").to_uppercase(), f, ch, la, lo));
            } else if t == "AIRPORT_HOMER" {
                out.push(("NDB".into(), sv(b, "callsign").to_uppercase(), format!("{:.0}", fv(b, "freq_hz").unwrap_or(0.0) / 1e3), String::new(), la, lo));
            }
        }
        out
    }

    pub(crate) fn frame_grid(&self) -> (Vec<String>, Vec<Bx>) {
        let mut o = vec![];
        let mut fb: Vec<Bx> = vec![];
        let span = (MX1 - MX0) as f64 / self.s;
        let stlon = if span < 6000.0 { 0.5 } else { 1.0 };
        let stlat = if span < 6000.0 { 0.25 } else { 0.5 };
        let scan = |pts: &[Pt], idx: usize, step: f64| -> Vec<(f64, f64, f64)> {
            let mut res = vec![];
            let mut prev: Option<f64> = None;
            for &(px, py) in pts {
                let q = self.inv(px, py);
                let v = (if idx == 0 { q.0 } else { q.1 }) * 60.0 / step;
                if let Some(pv) = prev {
                    if v.floor() != pv.floor() {
                        res.push((px, py, v.max(pv).floor() * step / 60.0));
                    }
                }
                prev = Some(v);
            }
            res
        };
        let xs: Vec<f64> = (0..(MX1 - MX0) * 2).map(|i| MX0 as f64 + i as f64 * 0.5).collect();
        let ys: Vec<f64> = (0..(self.map_bottom - MY0) * 2).map(|i| MY0 as f64 + i as f64 * 0.5).collect();
        let lab = |v: f64, w: usize| format!("{:0w$}°{:05.2}", v.abs().trunc() as i64, (v.abs() - v.abs().trunc()) * 60.0);
        let hitd = |b: &Bx| self.desig.iter().any(|d| hit_list(b, &[d.4]) > 0);
        for (ye, dy) in [(MY0, 1i64), (self.map_bottom, -1)] {
            let pts: Vec<Pt> = xs.iter().map(|&x| (x, ye as f64)).collect();
            for (x, _, v) in scan(&pts, 1, stlon) {
                let y = ye;
                o.push(format!("<line x1=\"{x:.1}\" y1=\"{y}\" x2=\"{x:.1}\" y2=\"{}\" stroke=\"#000\" stroke-width=\"0.8\"/>", y + 6 * dy));
                let bx_ = [x - 8.0, y.min(y + 58 * dy) as f64, x + 3.0, y.max(y + 58 * dy) as f64];
                if hitd(&bx_) {
                    continue;
                }
                o.push(text(x - 3.0, (y + 30 * dy) as f64, &lab(v, 3), N::I(7), "normal", "middle", "#000", Some(-90.0), ""));
                fb.push(bx_);
            }
        }
        for (xe, dx) in [(MX0, 1i64), (MX1, -1)] {
            let pts: Vec<Pt> = ys.iter().map(|&y| (xe as f64, y)).collect();
            for (_, y, v) in scan(&pts, 0, stlat) {
                let x = xe;
                o.push(format!("<line x1=\"{x}\" y1=\"{y:.1}\" x2=\"{}\" y2=\"{y:.1}\" stroke=\"#000\" stroke-width=\"0.8\"/>", x + 6 * dx));
                let bx_ = [x.min(x + 58 * dx) as f64, y - 10.0, x.max(x + 58 * dx) as f64, y + 1.0];
                if hitd(&bx_) {
                    continue;
                }
                o.push(ta((x + 8 * dx) as f64, y - 3.0, &lab(v, 2), 7, "normal", if dx > 0 { "start" } else { "end" }));
                fb.push(bx_);
            }
        }
        (o, fb)
    }

    pub(crate) fn north_arrow_spot(&self, pl: &Placer) -> (i64, i64) {
        let cell = 10i64;
        let (nx, ny) = (((MX1 - MX0) / cell + 1) as usize, ((self.map_bottom - MY0) / cell + 1) as usize);
        let mut occ = vec![vec![false; ny]; nx];
        let tr = |v: f64| v.trunc() as i64;
        for &(x, y) in &self.content_pts {
            let (i, j) = (tr((x - MX0 as f64) / cell as f64), tr((y - MY0 as f64) / cell as f64));
            if 0 <= i && (i as usize) < nx && 0 <= j && (j as usize) < ny {
                occ[i as usize][j as usize] = true;
            }
        }
        for b in pl.hard.v.iter().chain(pl.soft.v.iter()) {
            let i0 = tr((b[0] - MX0 as f64) / cell as f64).max(0);
            let i1 = (tr((b[2] - MX0 as f64) / cell as f64) + 1).min(nx as i64);
            let j0 = tr((b[1] - MY0 as f64) / cell as f64).max(0);
            let j1 = (tr((b[3] - MY0 as f64) / cell as f64) + 1).min(ny as i64);
            for i in i0..i1 {
                for j in j0..j1 {
                    occ[i as usize][j as usize] = true;
                }
            }
        }
        let mut dist: Vec<Vec<Option<i64>>> = vec![vec![None; ny]; nx];
        let mut q: Vec<(usize, usize)> = vec![];
        for i in 0..nx {
            for j in 0..ny {
                if occ[i][j] {
                    q.push((i, j));
                    dist[i][j] = Some(0);
                }
            }
        }
        let mut k = 0;
        while k < q.len() {
            let (i, j) = q[k];
            k += 1;
            for (di, dj) in [(1i64, 0i64), (-1, 0), (0, 1), (0, -1)] {
                let (a, b) = (i as i64 + di, j as i64 + dj);
                if 0 <= a && (a as usize) < nx && 0 <= b && (b as usize) < ny && dist[a as usize][b as usize].is_none() {
                    dist[a as usize][b as usize] = Some(dist[i][j].unwrap() + 1);
                    q.push((a as usize, b as usize));
                }
            }
        }
        let mut best: Option<((i64, f64), (i64, i64))> = None;
        let mut x = MX0 + 60;
        while x < MX1 - 70 {
            let mut y = MY0 + 100;
            while y < self.map_bottom - 35 {
                let mut cl = i64::MAX;
                for i in (x - 30 - MX0) / cell..=(x + 50 - MX0) / cell {
                    for j in (y - 75 - MY0) / cell..=(y + 5 - MY0) / cell {
                        if 0 <= i && (i as usize) < nx && 0 <= j && (j as usize) < ny {
                            cl = cl.min(dist[i as usize][j as usize].unwrap_or(99));
                        }
                    }
                }
                let key = (cl.min(8), -((x - MX1).abs() as f64) - (y - self.map_bottom).abs() as f64 * 0.5);
                if best.map_or(true, |b| key.0 > b.0 .0 || (key.0 == b.0 .0 && key.1 > b.0 .1)) {
                    best = Some((key, (x, y)));
                }
                y += cell;
            }
            x += cell;
        }
        best.unwrap().1
    }

    pub(crate) fn north_arrow(&self, x: i64, y: i64) -> String {
        north_arrow_svg(x, y, self.magvar, self.magyear.trunc() as i64)
    }

    pub fn holds_layout(&mut self) -> HoldsLayout {
        let mut holds: Vec<Value> = av(&self.d, "holds").to_vec();
        let key = |h: &Value| -> (u8, i64, String, String) {
            let t = sv(h, "taxiway");
            if !t.is_empty() && t.chars().all(|c| c.is_ascii_digit()) {
                (0, t.parse().unwrap_or(0), String::new(), sv(h, "runway").into())
            } else {
                (1, 0, t.into(), sv(h, "runway").into())
            }
        };
        holds.sort_by_key(key);
        let nrow = holds.len();
        let cols = if nrow <= 16 { 1 } else { 2 };
        let (mut bw, mut bh) = (if cols == 1 { 300 } else { 560 }, 40 + 13 * nrow.div_ceil(cols) as i64 + 36);
        self.holds_sheet = false;
        if nrow > 0 {
            self.fit(bw, bh);
            if !self.fit_ok || self.fit_f < 0.85 {
                self.holds_sheet = true;
                bw = 300;
                bh = 40 + 36;
            }
        }
        HoldsLayout { holds, nrow, cols, bw, bh }
    }

    pub(crate) fn fit_points(&mut self, pts: &[Pt], max_s: Option<f64>) {
        let x0 = pts.iter().map(|q| q.0).fold(f64::INFINITY, f64::min);
        let x1 = pts.iter().map(|q| q.0).fold(f64::NEG_INFINITY, f64::max);
        let y0 = pts.iter().map(|q| q.1).fold(f64::INFINITY, f64::min);
        let y1 = pts.iter().map(|q| q.1).fold(f64::NEG_INFINITY, f64::max);
        let mut s_ = ((MX1 - MX0 - 120) as f64 / (x1 - x0).max(1.0)).min((self.map_bottom - MY0 - 120) as f64 / (y1 - y0).max(1.0));
        if let Some(m) = max_s {
            s_ = s_.min(m);
        }
        (self.s, self.cx, self.cy, self.box_corner) = (s_, (x0 + x1) / 2.0, (y0 + y1) / 2.0, (MX0 + 10, MY0 + 10));
        if self.map_bottom != MY1 {
            self.cy += (self.map_bottom - MY1) as f64 / (2.0 * s_);
        }
        self.scale_den = round0(1.0 / (self.s / (1000.0 / 0.2646)) / 500.0) * 500;
    }

    pub(crate) fn base_map(&mut self, bw: i64, bh: i64, stands: bool) -> (Vec<String>, Placer, Vec<Rw>) {
        self.base_map_pts(bw, bh, stands, None, None)
    }

    pub(crate) fn base_map_pts(&mut self, bw: i64, bh: i64, stands: bool, pts: Option<&[Pt]>, max_s: Option<f64>) -> (Vec<String>, Placer, Vec<Rw>) {
        match pts {
            Some(p) if !p.is_empty() => self.fit_points(p, max_s),
            _ => self.fit(bw, bh),
        }
        let mut g: Vec<String> = vec![];
        let mut pl = Placer::default();
        let rd = 16.0;
        self.desig.clear();
        for r in self.runways() {
            for (name, e_, o_) in [(r.a.clone(), r.ea, r.eb), (r.b.clone(), r.eb, r.ea)] {
                let (ux, uy) = (e_.0 - o_.0, e_.1 - o_.1);
                let l = ux.hypot(uy);
                let (ux, uy) = (ux / l, uy / l);
                let (x, y) = (e_.0 + ux * (rd * 0.75 + 6.0), e_.1 + uy * (rd * 0.75 + 6.0));
                let mut rot = (-ux).atan2(uy).to_degrees();
                if !(-90.0..=90.0).contains(&rot) {
                    rot -= 180.0;
                }
                self.desig.push((name, x, y, rot, [x - rd * 0.8, y - rd * 0.8, x + rd * 0.8, y + rd * 0.8]));
            }
        }
        let (fg, fboxes) = self.frame_grid();
        pl.add(fboxes, true);
        pl.add(self.desig.iter().map(|d| d.4).collect::<Vec<_>>(), true);
        g.push("<defs><marker id=\"ah\" markerWidth=\"8\" markerHeight=\"6\" refX=\"7\" refY=\"3\" orient=\"auto\"><polygon points=\"0,0 8,3 0,6\" fill=\"#000\"/></marker></defs>".into());
        g.push(format!("<rect x=\"{MX0}\" y=\"{MY0}\" width=\"{}\" height=\"{}\" fill=\"#fff\"/>", MX1 - MX0, self.map_bottom - MY0));
        self.content_pts.clear();
        let grass = self.grass_field();
        let pave = if grass { "#dbe9c9" } else { "#bdbdbd" };
        let mut cp: Vec<Pt> = vec![];
        for t3 in av(&self.d, "pavement") {
            let p3: Vec<Pt> = t3.as_array().unwrap().iter().map(|q| self.pl(llp(q))).collect();
            g.push(polygon(&p3, &[("fill", pave), ("stroke", pave), ("stroke-width", "0.6")]));
            for i_ in 0..3 {
                let (a_, b_) = (p3[i_], p3[(i_ + 1) % 3]);
                let n_ = ((hyp(a_, b_) / 6.0) as i64).max(1);
                for k in 0..n_ {
                    cp.push((a_.0 + (b_.0 - a_.0) * k as f64 / n_ as f64, a_.1 + (b_.1 - a_.1) * k as f64 / n_ as f64));
                }
            }
        }
        for e in av(&self.d, "network") {
            if sv(e, "type").starts_with("runway") {
                continue;
            }
            let p: Vec<Pt> = av(e, "ll").iter().map(|q| self.pl(llp(q))).collect();
            g.push(polyline(&p, &[("stroke", "#7a7a7a"), ("stroke-width", "0.7")]));
            for w in p.windows(2) {
                let (a_, b_) = (w[0], w[1]);
                pl.add(seg(a_, b_, 3.0, 4.0), false);
                let n_ = ((hyp(a_, b_) / 6.0) as i64).max(1);
                for k in 0..=n_ {
                    cp.push((a_.0 + (b_.0 - a_.0) * k as f64 / n_ as f64, a_.1 + (b_.1 - a_.1) * k as f64 / n_ as f64));
                }
            }
        }
        let rws = self.runways();
        let rwpx = (self.rwy_width() as f64 * self.s).max(6.0);
        for r in &rws {
            if grass {
                let (ux, uy) = (r.eb.0 - r.ea.0, r.eb.1 - r.ea.1);
                let mut l = ux.hypot(uy);
                if l == 0.0 {
                    l = 1.0;
                }
                let (nx_, ny_) = (-uy / l * rwpx / 2.0, ux / l * rwpx / 2.0);
                let c = [(r.ea.0 + nx_, r.ea.1 + ny_), (r.eb.0 + nx_, r.eb.1 + ny_), (r.eb.0 - nx_, r.eb.1 - ny_), (r.ea.0 - nx_, r.ea.1 - ny_)];
                g.push(polygon(&c, &[("fill", "#a9cf8a"), ("stroke", "#2f6b1f"), ("stroke-width", "1.2"), ("stroke-dasharray", "5,3")]));
            } else {
                g.push(polyline(&[r.ea, r.eb], &[("stroke", "#000"), ("stroke-width", &format!("{rwpx:.1}"))]));
            }
            pl.add(seg(r.ea, r.eb, rwpx / 2.0 + 1.5, 3.0), true);
            for (t_, e_, o_) in [(r.ta, r.ea, r.eb), (r.tb, r.eb, r.ea)] {
                if hyp(e_, t_) > 2.0 {
                    let (ux, uy) = (o_.0 - e_.0, o_.1 - e_.1);
                    let l = ux.hypot(uy);
                    let (ux, uy) = (ux / l, uy / l);
                    g.push(format!(
                        "<line x1=\"{:.1}\" y1=\"{:.1}\" x2=\"{:.1}\" y2=\"{:.1}\" stroke=\"#fff\" stroke-width=\"2\"/>",
                        t_.0 - uy * rwpx / 2.0,
                        t_.1 + ux * rwpx / 2.0,
                        t_.0 + uy * rwpx / 2.0,
                        t_.1 - ux * rwpx / 2.0
                    ));
                }
            }
        }
        for bl in av(&self.d, "buildings") {
            let p: Vec<Pt> = av(bl, "ll").iter().map(|q| self.pl(llp(q))).collect();
            g.push(polygon(&p, &[("fill", "#000")]));
            pl.add(
                [[
                    p.iter().map(|q| q.0).fold(f64::INFINITY, f64::min),
                    p.iter().map(|q| q.1).fold(f64::INFINITY, f64::min),
                    p.iter().map(|q| q.0).fold(f64::NEG_INFINITY, f64::max),
                    p.iter().map(|q| q.1).fold(f64::NEG_INFINITY, f64::max),
                ]],
                true,
            );
        }
        let heliport = rws.is_empty() && !truthy(self.d.get("runway_geometry"));
        if stands {
            for n in av(&self.d, "nodes") {
                let ty = sv(n, "type");
                if heliport {
                    if ty.starts_with("stand") && n.get("lat").is_some() {
                        let (x, y) = self.plv(n);
                        g.push(format!("<circle cx=\"{x:.1}\" cy=\"{y:.1}\" r=\"9\" fill=\"#fff\" stroke=\"#000\" stroke-width=\"1.4\"/>") + &ta(x, y + 4.0, "H", 11, "bold", "middle"));
                        pl.add([[x - 11.0, y - 11.0, x + 11.0, y + 11.0]], true);
                        cp.push((x, y));
                        let nme = sv(n, "name");
                        if !nme.is_empty() {
                            let lx = x + 13.0;
                            g.push(ta(lx, y + 4.0, nme, 9, "bold", "start"));
                            pl.add([[lx - 1.0, y - 7.0, lx + (7 * nme.chars().count() as i64) as f64 + 2.0, y + 6.0]], true);
                        }
                    }
                } else if ty.starts_with("stand") {
                    let (x, y) = self.plv(n);
                    g.push(format!(
                        "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"4\" height=\"4\" fill=\"{}\"/>",
                        x - 2.0,
                        y - 2.0,
                        if ty.contains("shelter") { "#000" } else { "#555" }
                    ));
                    pl.add([[x - 3.0, y - 3.0, x + 3.0, y + 3.0]], false);
                }
            }
        }
        self.content_pts = cp;
        self.frame_items = fg;
        (g, pl, rws)
    }

    pub(crate) fn scale_bar(&self, xt: i64, y0: i64) -> Vec<String> {
        let mut t = vec![];
        let den = self.scale_den.to_string();
        let mut grp = String::new();
        for (i, c) in den.chars().enumerate() {
            if i > 0 && (den.len() - i) % 3 == 0 {
                grp.push('\'');
            }
            grp.push(c);
        }
        t.push(t_(xt as f64, (y0 + 12) as f64, &format!("Scale 1:{grp}"), N::F(7.5)));
        let mut step: i64 = if self.s > 0.15 { 100 } else if self.s > 0.08 { 200 } else { 500 };
        let heli = !truthy(self.d.get("runway_geometry"));
        while heli && step > 10 && (3 * step) as f64 * self.s > 175.0 {
            step = match step {
                100 => 50,
                50 => 20,
                20 => 10,
                _ => 10,
            };
        }
        let x0 = xt + 10;
        let n = 3i64;
        t.push(hline(N::I(x0), N::F(x0 as f64 + (n * step) as f64 * self.s), N::I(y0 + 30), N::F(0.8)));
        for i in 0..=n {
            let xx = x0 as f64 + (i * step) as f64 * self.s;
            t.push(vline(N::F(xx), N::I(y0 + 27), N::I(y0 + 30), N::F(0.6)) + &ta(xx, (y0 + 24) as f64, &(i * step).to_string(), 7, "normal", "middle"));
        }
        t.push(t_(x0 as f64 + (n * step) as f64 * self.s + 8.0, (y0 + 28) as f64, "[m]", N::I(7)));
        let mut fstep: i64 = if self.s > 0.08 { 500 } else { 1000 };
        while heli && fstep > 50 && fstep as f64 * 0.3048 * self.s > 175.0 {
            fstep = match fstep {
                500 => 200,
                200 => 100,
                100 => 50,
                _ => 50,
            };
        }
        let nf = (((n * step) as f64 / 0.3048 / fstep as f64) as i64).max(1);
        t.push(hline(N::I(x0), N::F(x0 as f64 + (nf * fstep) as f64 * 0.3048 * self.s), N::I(y0 + 34), N::F(0.8)));
        for i in 0..=nf {
            let xx = x0 as f64 + (i * fstep) as f64 * 0.3048 * self.s;
            t.push(vline(N::F(xx), N::I(y0 + 34), N::I(y0 + 37), N::F(0.6)) + &ta(xx, (y0 + 46) as f64, &(i * fstep).to_string(), 7, "normal", "middle"));
        }
        t.push(t_(x0 as f64 + (nf * fstep) as f64 * 0.3048 * self.s + 8.0, (y0 + 46) as f64, "[ft]", N::I(7)));
        t
    }

    pub(crate) fn header(&self) -> String {
        let mut h = String::from("GND");
        if self.numbered {
            h += &format!(" {}", self.nm.number);
        }
        if let (Some(s), Some(t)) = (self.sheet, self.total) {
            if s > 0 && t > 1 {
                h += &format!(" · P{s}/{t}");
            }
        }
        h
    }

    pub fn page_frame(&self, title: &str, layers: &[String], tables: &[String], terps: bool) -> String {
        let map = format!("DCS {}", sv(&self.d, "terrain"));
        let name = &self.nm.name;
        let mut o: Vec<String> = vec![
            format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{W}\" height=\"{H}\" viewBox=\"0 0 {W} {H}\">"),
            format!("<rect width=\"{W}\" height=\"{H}\" fill=\"#fff\"/>"),
            if terps { t_(30.0, 22.0, "TERPS", N::I(13)) } else { String::new() },
            t_(30.0, 42.0, title, N::I(13)),
            ta(384.0, 16.0, &self.header(), 7, "normal", "middle"),
            ta(738.0, 42.0, name, 13, "normal", "end"),
            format!("<clipPath id=\"mc\"><rect x=\"{MX0}\" y=\"{MY0}\" width=\"{}\" height=\"{}\"/></clipPath>", MX1 - MX0, self.map_bottom - MY0),
            "<g clip-path=\"url(#mc)\">".into(),
        ];
        o.extend(layers.iter().cloned());
        o.push("</g>".into());
        o.push(format!("<rect x=\"{MX0}\" y=\"{MY0}\" width=\"{}\" height=\"{}\" fill=\"none\" stroke=\"#000\" stroke-width=\"1.2\"/>", MX1 - MX0, self.map_bottom - MY0));
        o.extend(tables.iter().cloned());
        o.push(ta(30.0, 1010.0, title, 19, "bold", "start"));
        o.push(ta(738.0, 1010.0, name, if name.chars().count() < 34 { 19 } else { 15 }, "bold", "end"));
        o.push(text(754.0, 200.0, "Ground Chart for Digital Combat Simulator", N::I(8), "normal", "start", "#444", Some(90.0), ""));
        o.push(text(754.0, 860.0, &format!("generated from DCS terrain data - {map}"), N::I(7), "normal", "middle", "#444", Some(-90.0), ""));
        o.push("</svg>".into());
        o.join("\n")
    }

    // ================================================================ GND
    pub(crate) fn ils(&self, rws: &[Rw]) -> std::collections::BTreeMap<String, (String, String, bool)> {
        let mut res = std::collections::BTreeMap::new();
        for b in av(&self.d, "beacons") {
            if sv(b, "type") != "ILS_LOCALIZER" {
                continue;
            }
            let lp = self.plv(b);
            let mut best: Option<(f64, String)> = None;
            for r in rws {
                for (name, far) in [(&r.a, r.tb), (&r.b, r.ta)] {
                    let d_ = hyp(lp, far);
                    if best.as_ref().map_or(true, |x| d_ < x.0) {
                        best = Some((d_, name.clone()));
                    }
                }
            }
            if let Some((_, n)) = best {
                let cs = sv(b, "callsign");
                let gs = av(&self.d, "beacons").iter().any(|x| sv(x, "type") == "ILS_GLIDESLOPE" && sv(x, "callsign") == cs);
                res.insert(n, (format!("{:.2}", fv(b, "freq_mhz").unwrap_or(0.0)), cs.to_string(), gs));
            }
        }
        res
    }

    pub(crate) fn taxiway_anchors(&self) -> IndexMap<String, Vec<Pt>> {
        let mut a: IndexMap<String, Vec<Pt>> = IndexMap::new();
        let ll = |s: &Value| (fv(s, "lat").unwrap_or(0.0), fv(s, "lon").unwrap_or(0.0));
        for s in av(&self.d, "signs") {
            let loc = if !sv(s, "location").is_empty() {
                sv(s, "location")
            } else if sv(s, "kind") == "location" {
                sv(s, "taxiway")
            } else {
                ""
            };
            if !loc.is_empty() {
                a.entry(loc.into()).or_default().push(ll(s));
            }
        }
        for h in av(&self.d, "holds") {
            if !sv(h, "taxiway").is_empty() {
                a.entry(sv(h, "taxiway").into()).or_default().push(ll(h));
            }
        }
        let mut dirpos: IndexMap<String, Vec<Pt>> = IndexMap::new();
        for s_ in av(&self.d, "signs") {
            if sv(s_, "kind") != "direction" {
                continue;
            }
            for t in dir_tokens(sv(s_, "text")) {
                dirpos.entry(t).or_default().push(self.m(ll(s_)));
            }
        }
        let known: Vec<Vec<Pt>> = a.values().filter(|v| !v.is_empty()).map(|v| v.iter().map(|q| self.m(*q)).collect()).collect();
        let mut edges: Vec<(Pt, Pt)> = vec![];
        for e in av(&self.d, "network") {
            let ty = sv(e, "type");
            if ty.starts_with("runway") || ty.ends_with("22m") {
                continue;
            }
            let lls = av(e, "ll");
            let p: Vec<Pt> = lls.iter().map(|q| self.m(llp(q))).collect();
            let mid = p[p.len() / 2];
            if plen(&p) > 40.0 {
                edges.push((mid, llp(&lls[p.len() / 2])));
            }
        }
        let mut taken: Vec<Pt> = known.iter().flatten().copied().collect();
        for (t, ps) in &dirpos {
            let letters_af = a.keys().filter(|k| k.chars().all(|c| c.is_alphabetic()) && !k.is_empty()).count()
                >= a.keys().filter(|k| k.chars().all(|c| c.is_ascii_digit()) && !k.is_empty()).count();
            let isdig = !t.is_empty() && t.chars().all(|c| c.is_ascii_digit());
            if a.contains_key(t) || t.chars().count() > 2 || t.starts_with('0') || isdig == letters_af || (isdig && ps.len() < 2) {
                continue;
            }
            let mut best: Option<(f64, Pt, Pt)> = None;
            for &(mid, ll) in &edges {
                if taken.iter().any(|q| hyp(mid, *q) < 120.0) {
                    continue;
                }
                let d_ = ps.iter().map(|q| hyp(mid, *q)).fold(f64::INFINITY, f64::min);
                if d_ < 250.0 && best.map_or(true, |b| d_ < b.0) {
                    best = Some((d_, ll, mid));
                }
            }
            if let Some((_, ll, mid)) = best {
                a.insert(t.clone(), vec![ll]);
                taken.push(mid);
            }
        }
        a
    }

    pub fn gnd(&mut self) -> (Vec<String>, Vec<Rw>) {
        let HoldsLayout { holds, nrow, cols, bw, bh } = self.holds_layout();
        let (mut g, mut pl, rws) = if self.gnd_without_table {
            self.base_map(0, 0, true)
        } else {
            self.base_map(bw, bh, true)
        };
        let fg = std::mem::take(&mut self.frame_items);
        let rd = 16i64;
        let rwpx = (self.rwy_width() as f64 * self.s).max(6.0);
        let s = self.s;

        let (bx, by) = self.box_corner;
        if !self.gnd_without_table {
            pl.add([[(bx - 4) as f64, (by - 4) as f64, (bx + bw + 4) as f64, (by + bh + 4) as f64]], true);
        }
        let na = self.north_arrow_spot(&pl);
        pl.add([[(na.0 - 30) as f64, (na.1 - 75) as f64, (na.0 + 50) as f64, (na.1 + 5) as f64]], true);

        // hold crosses
        let mut hp: Vec<(String, f64, f64, Value)> = vec![];
        for (i, h) in holds.iter().enumerate() {
            let (x, y) = self.plv(h);
            pl.add([[x - 5.0, y - 5.0, x + 5.0, y + 5.0]], true);
            g.push(self.gnd_optional("POINT", format!(
                "<g stroke=\"#000\" stroke-width=\"1.6\"><line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\"/><line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\"/></g><circle cx=\"{}\" cy=\"{}\" r=\"3\" fill=\"none\" stroke=\"#d00\" stroke-dasharray=\"1.5,1\"/>",
                pyf(x - 4.0), pyf(y - 4.0), pyf(x + 4.0), pyf(y + 4.0), pyf(x - 4.0), pyf(y + 4.0), pyf(x + 4.0), pyf(y - 4.0), pyf(x), pyf(y)
            )));
            hp.push((format!("P{}", i + 1), x, y, h.clone()));
        }
        // navaid symbols
        let mut navs: Vec<(String, f64, f64)> = vec![];
        for (t, cs, f, ch, la, lo) in self.navaids() {
            let (x, y) = self.pl((la, lo));
            let (lx, hx, ly, hy) = ((MX0 + 10) as f64, (MX1 - 10) as f64, (MY0 + 10) as f64, (MY1 - 10) as f64);
            if !(lx < x && x < hx && ly < y && y < hy) {
                continue;
            }
            pl.add([[x - 7.0, y - 6.0, x + 7.0, y + 6.0]], true);
            g.push(format!(
                "<g stroke=\"#000\" fill=\"none\"><polygon points=\"{},{} {},{} {},{} {},{} {},{} {},{}\"/><circle cx=\"{}\" cy=\"{}\" r=\"1.3\" fill=\"#000\"/></g>",
                pyf(x - 6.0), pyf(y), pyf(x - 3.0), pyf(y - 5.0), pyf(x + 3.0), pyf(y - 5.0), pyf(x + 6.0), pyf(y), pyf(x + 3.0), pyf(y + 5.0), pyf(x - 3.0), pyf(y + 5.0), pyf(x), pyf(y)
            ));
            navs.push((format!("{t} {cs} {}", if f.is_empty() { &ch } else { &f }), x, y));
        }
        // ARP
        let (ax, ay) = self.pl((self.nm.lat0, self.nm.lon0));
        pl.add([[ax - 6.0, ay - 6.0, ax + 6.0, ay + 6.0]], true);
        g.push(format!(
            "<circle cx=\"{}\" cy=\"{}\" r=\"5\" fill=\"#fff\" stroke=\"#000\"/><line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"#000\"/><line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"#000\"/>",
            pyf(ax), pyf(ay), pyf(ax - 5.0), pyf(ay), pyf(ax + 5.0), pyf(ay), pyf(ax), pyf(ay - 5.0), pyf(ax), pyf(ay + 5.0)
        ));
        // tower
        let twr = re(r"^kdp$|^rw_tower|tower_");
        let twp = av(&self.d, "buildings").iter().find(|b| twr.is_match(sv(b, "type")) && !sv(b, "type").contains("water")).map(|b| self.plv(b));

        for (name, x, y, rot, _) in &self.desig {
            g.push(tc(*x, *y, name, rd, "bold", "#000", Some(*rot)));
        }

        // heading arrows
        for r in &rws {
            for (_name, t_, o_, hd) in [(&r.a, r.ta, r.tb, r.hda), (&r.b, r.tb, r.ta, r.hdb)] {
                let (ux, uy) = (o_.0 - t_.0, o_.1 - t_.1);
                let l = ux.hypot(uy);
                let (ux, uy) = (ux / l, uy / l);
                let (nx, ny) = (-uy, ux);
                let mut cands: Vec<Cand<(Pt, Pt, Pt)>> = vec![];
                for side in [-1i64, 1] {
                    for dd in [14i64, 19, 25, 32, 40, 48] {
                        for s0 in [0i64, 12, 25, 40, 58, 80, 105] {
                            for lp in [50i64, 42, 34, 28] {
                                let (sd, ddf, s0f, lpf) = (side as f64, dd as f64, s0 as f64, lp as f64);
                                let p0 = (t_.0 + ux * s0f + nx * sd * ddf, t_.1 + uy * s0f + ny * sd * ddf);
                                let p1 = (p0.0 + ux * lpf, p0.1 + uy * lpf);
                                let tcp = (p0.0 + ux * lpf / 2.0 + nx * sd * 16.0, p0.1 + uy * lpf / 2.0 + ny * sd * 16.0);
                                let mut b = seg(p0, (p1.0 + ux * 9.0, p1.1 + uy * 9.0), 4.0, 3.0);
                                b.push([tcp.0 - 16.0, tcp.1 - 8.0, tcp.0 + 16.0, tcp.1 + 8.0]);
                                cands.push((b, ddf / 6.0 + s0f / 9.0 + (50 - lp) as f64 / 4.0, (p0, p1, tcp)));
                            }
                        }
                    }
                }
                if let Some((p0, p1, tcp)) = pl.best(&cands) {
                    let (hx_, hy_) = (p1.0 + ux * 6.0, p1.1 + uy * 6.0);
                    let mut c = round0(hd).rem_euclid(360);
                    if c == 0 {
                        c = 360;
                    }
                    g.push(format!(
                        "<line x1=\"{:.1}\" y1=\"{:.1}\" x2=\"{:.1}\" y2=\"{:.1}\" stroke=\"#000\" stroke-width=\"1.8\"/><polygon points=\"{hx_:.1},{hy_:.1} {:.1},{:.1} {:.1},{:.1}\" fill=\"#000\"/>",
                        p0.0, p0.1, p1.0 - ux * 4.0, p1.1 - uy * 4.0,
                        hx_ - ux * 11.0 - uy * 5.0, hy_ - uy * 11.0 + ux * 5.0, hx_ - ux * 11.0 + uy * 5.0, hy_ - uy * 11.0 - ux * 5.0
                    ) + &tc(tcp.0, tcp.1, &if self.deferred { format!("{CRS_TOKEN}{hd:?}}}}}") } else { format!("{c:03}°") }, 11, "bold", "#000", None));
                }
            }
        }

        // taxiway letters
        let anchors = self.taxiway_anchors();
        struct Ed {
            p: Vec<Pt>,
            k0: (u64, u64),
            k1: (u64, u64),
            ty: String,
        }
        let key = |q: Pt| (round_n(q.0, 4).to_bits(), round_n(q.1, 4).to_bits());
        let mut deg: HashMap<(u64, u64), i64> = HashMap::new();
        let mut rwax: Vec<f64> = vec![];
        let net = av(&self.d, "network").to_vec();
        for e in &net {
            let ty = sv(e, "type");
            if ty.starts_with("runway") || ty == "vpp" {
                let ll = av(e, "ll");
                let (a_, b_) = (self.m(llp(&ll[0])), self.m(llp(&ll[ll.len() - 1])));
                if hyp(a_, b_) > 800.0 {
                    rwax.push(pmod((b_.0 - a_.0).atan2(b_.1 - a_.1).to_degrees(), 180.0));
                }
            }
        }
        let mut ee: Vec<Ed> = vec![];
        for e in &net {
            let ty = sv(e, "type");
            let ll = av(e, "ll");
            if ty.starts_with("runway") || ty == "vpp" {
                let (a_, b_) = (self.m(llp(&ll[0])), self.m(llp(&ll[ll.len() - 1])));
                let ang = pmod((b_.0 - a_.0).atan2(b_.1 - a_.1).to_degrees(), 180.0);
                if rwax.iter().any(|r| (pmod(ang - r + 90.0, 180.0) - 90.0).abs() < 12.0) || rwax.is_empty() {
                    continue;
                }
            }
            let (k0, k1) = (key(llp(&ll[0])), key(llp(&ll[ll.len() - 1])));
            *deg.entry(k0).or_insert(0) += 1;
            *deg.entry(k1).or_insert(0) += 1;
            ee.push(Ed { p: ll.iter().map(|q| self.pl(llp(q))).collect(), k0, k1, ty: ty.into() });
        }
        let dg = |k: &(u64, u64)| *deg.get(k).unwrap_or(&0);
        ee.retain(|e| !((dg(&e.k0) == 1 || dg(&e.k1) == 1) && plen(&e.p) / s < 90.0));
        let e = &ee;
        let end_dir = |e: &Ed, k: (u64, u64)| -> Pt {
            let p: Vec<Pt> = if e.k1 == k { e.p.clone() } else { e.p.iter().rev().copied().collect() };
            let (a, b) = (p[p.len() - 2], p[p.len() - 1]);
            let mut l = hyp(a, b);
            if l == 0.0 {
                l = 1.0;
            }
            ((b.0 - a.0) / l, (b.1 - a.1) / l)
        };
        let ll_of = |h: &Value| (fv(h, "lat").unwrap_or(0.0), fv(h, "lon").unwrap_or(0.0));
        let mut holdset: Vec<(String, Pt)> = av(&self.d, "holds").iter().filter(|h| !sv(h, "taxiway").is_empty()).map(|h| (sv(h, "taxiway").to_string(), ll_of(h))).collect();
        holdset.sort_by(|a, b| a.partial_cmp(b).unwrap());
        holdset.dedup();
        let in_hs = |l: &str, q: Pt| holdset.iter().any(|h| h.0 == l && h.1 == q);
        let mut ordered: Vec<(String, Pt)> = holdset.clone();
        for (l, lls) in &anchors {
            for q in lls {
                if !in_hs(l, *q) {
                    ordered.push((l.clone(), *q));
                }
            }
        }
        let mut facing: HashMap<(String, u64, u64), Pt> = HashMap::new();
        for s_ in av(&self.d, "signs") {
            if !sv(s_, "location").is_empty() {
                if let Some(h) = fv(s_, "heading") {
                    let h_ = h.to_radians();
                    let q = ll_of(s_);
                    facing.insert((sv(s_, "location").into(), q.0.to_bits(), q.1.to_bits()), (h_.sin(), -h_.cos()));
                }
            }
        }
        let seg_dir = |pp: &[Pt], p: Pt| -> Pt {
            let mut best: Option<(f64, Pt)> = None;
            for w in pp.windows(2) {
                let d_ = dseg(p, w[0], w[1]);
                if best.map_or(true, |b| d_ < b.0) {
                    let mut l = hyp(w[0], w[1]);
                    if l == 0.0 {
                        l = 1.0;
                    }
                    best = Some((d_, ((w[1].0 - w[0].0) / l, (w[1].1 - w[0].1) / l)));
                }
            }
            best.unwrap().1
        };
        let mut seed: IndexMap<usize, String> = IndexMap::new();
        let mut seedpos: HashMap<usize, Pt> = HashMap::new();
        for (letter, ll) in &ordered {
            let p = self.pl(*ll);
            if e.is_empty() {
                break;
            }
            let fvv = facing.get(&(letter.clone(), ll.0.to_bits(), ll.1.to_bits())).copied();
            let mut order_: Vec<usize> = (0..e.len()).collect();
            let keys: Vec<f64> = (0..e.len())
                .map(|j| match fvv {
                    Some(fv_) => {
                        let dv = seg_dir(&e[j].p, p);
                        dpoly(p, &e[j].p) * (1.0 + 3.0 * (1.0 - (dv.0 * fv_.0 + dv.1 * fv_.1).abs()))
                    }
                    None => dpoly(p, &e[j].p),
                })
                .collect();
            order_.sort_by(|a, b| keys[*a].partial_cmp(&keys[*b]).unwrap());
            for &i in order_.iter().take(4) {
                if dpoly(p, &e[i].p) > 12f64.max(60.0 * s) {
                    break;
                }
                if !seed.contains_key(&i) {
                    seed.insert(i, letter.clone());
                    seedpos.insert(i, p);
                    break;
                }
                if seed[&i] == *letter {
                    break;
                }
                if fvv.is_some() && hyp(seedpos[&i], p) > 100.0 * s {
                    seed.insert(i, letter.clone());
                    seedpos.insert(i, p);
                    break;
                }
            }
        }
        let mut name: IndexMap<usize, String> = seed.clone();
        for (i, letter) in seed.iter() {
            for start in [e[*i].k0, e[*i].k1] {
                let (mut cur, mut k) = (*i, start);
                for _ in 0..60 {
                    if dg(&k) < 2 {
                        break;
                    }
                    let dv = end_dir(&e[cur], k);
                    let mut best: Option<(f64, usize)> = None;
                    for (j, ej) in e.iter().enumerate() {
                        if j == cur || (k != ej.k0 && k != ej.k1) {
                            continue;
                        }
                        let p: Vec<Pt> = if ej.k0 == k { ej.p.clone() } else { ej.p.iter().rev().copied().collect() };
                        let (a, b) = (p[0], p[3.min(p.len() - 1)]);
                        let mut l = hyp(a, b);
                        if l == 0.0 {
                            l = 1.0;
                        }
                        let cosang = (dv.0 * (b.0 - a.0) + dv.1 * (b.1 - a.1)) / l;
                        if cosang > 0.87 && best.map_or(true, |x| cosang > x.0) {
                            best = Some((cosang, j));
                        }
                    }
                    let Some((_, bj)) = best else { break };
                    if name.contains_key(&bj) {
                        break;
                    }
                    cur = bj;
                    name.insert(cur, letter.clone());
                    k = if e[cur].k0 == k { e[cur].k1 } else { e[cur].k0 };
                }
            }
        }
        // hold labels
        for (k_, x, y, _) in &hp {
            let w_ = 5.0 + 4.2 * k_.chars().count() as f64;
            let mut cands: Vec<Cand<Pt>> = vec![];
            for (i, (dx, dy)) in [(-1i64, 0i64), (1, 0), (0, -1), (0, 1), (-1, -1), (1, -1), (-1, 1), (1, 1)].iter().enumerate() {
                for rr in [7i64, 10, 13, 17] {
                    let cx_ = x + *dx as f64 * (rr as f64 + w_ / 2.0 * dx.abs() as f64);
                    let cy_ = y + (dy * rr) as f64;
                    cands.push((vec![[cx_ - w_ / 2.0, cy_ - 4.5, cx_ + w_ / 2.0, cy_ + 4.5]], i as f64 * 0.3 + rr as f64, (cx_, cy_)));
                }
            }
            if let Some(r) = pl.best_hard(&cands) {
                g.push(self.gnd_optional("POINT", tc(r.0, r.1, k_, 6.5, "normal", "#d00", None)));
            }
        }
        let holdletters: HashSet<String> = av(&self.d, "holds").iter().map(|h| sv(h, "taxiway").to_string()).collect();
        let mut vals: Vec<String> = name.values().cloned().collect();
        vals.sort();
        vals.dedup();
        for l_ in &vals {
            let tot = pysum(name.iter().filter(|(_, n)| *n == l_).map(|(j, _)| plen(&e[*j].p)));
            if holdletters.contains(l_) && tot < 25.0 {
                name.retain(|_, n| n != l_);
            }
        }
        let mut named_: HashSet<String> = HashSet::new();
        let mut allpills: Vec<Pt> = vec![];
        let mut holdpills: HashMap<String, Vec<Pt>> = HashMap::new();
        let rwsegs: Vec<(Pt, Pt)> = rws.iter().map(|r| (r.ea, r.eb)).collect();
        let eseg11: Vec<(Pt, Pt, f64, f64, f64, f64)> = e
            .iter()
            .flat_map(|e_| e_.p.windows(2).map(|w| (w[0], w[1], w[0].0.min(w[1].0) - 11.0, w[0].1.min(w[1].1) - 11.0, w[0].0.max(w[1].0) + 11.0, w[0].1.max(w[1].1) + 11.0)).collect::<Vec<_>>())
            .collect();
        let narrow = re(r"_(1\d|2[0-4])m");
        let segl: Vec<(Pt, Pt, usize, bool)> = e.iter().enumerate().flat_map(|(j, e_)| { let w = !narrow.is_match(&e_.ty); e_.p.windows(2).map(move |q| (q[0], q[1], j, w)).collect::<Vec<_>>() }).collect();
        const CELL: f64 = 50.0;
        const NEAR: f64 = 100.0;
        let mut sgrid: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
        for (si, sg) in segl.iter().enumerate() {
            let ((ax_, ay_), (bx_, by_)) = (sg.0, sg.1);
            for gx in (ax_.min(bx_) / CELL).floor() as i64..=(ax_.max(bx_) / CELL).floor() as i64 {
                for gy in (ay_.min(by_) / CELL).floor() as i64..=(ay_.max(by_) / CELL).floor() as i64 {
                    sgrid.entry((gx, gy)).or_default().push(si);
                }
            }
        }
        let segs_near = |x_: f64, y_: f64| -> Vec<usize> {
            let mut out = vec![];
            for gx in ((x_ - NEAR) / CELL).floor() as i64..=((x_ + NEAR) / CELL).floor() as i64 {
                for gy in ((y_ - NEAR) / CELL).floor() as i64..=((y_ + NEAR) / CELL).floor() as i64 {
                    if let Some(v) = sgrid.get(&(gx, gy)) {
                        out.extend_from_slice(v);
                    }
                }
            }
            out
        };
        let dsq = |x_: f64, y_: f64, a: Pt, b: Pt| -> f64 {
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let mut l2 = dx * dx + dy * dy;
            if l2 == 0.0 {
                l2 = 1.0;
            }
            let mut t = ((x_ - a.0) * dx + (y_ - a.1) * dy) / l2;
            t = if t < 0.0 { 0.0 } else if t > 1.0 { 1.0 } else { t };
            (x_ - a.0 - t * dx).hypot(y_ - a.1 - t * dy)
        };
        let d_taxi = |x_: f64, y_: f64, wide: bool| -> f64 {
            let mut m_ = 99.0;
            for si in segs_near(x_, y_) {
                let sg = &segl[si];
                if wide && !sg.3 {
                    continue;
                }
                let d = dsq(x_, y_, sg.0, sg.1);
                if d < m_ {
                    m_ = d;
                }
            }
            m_
        };
        let clear_for = |x_: f64, y_: f64, own: &HashSet<usize>| -> bool {
            let (mut d_own, mut d_oth, mut d_w) = (99.0, 99.0, 99.0);
            for si in segs_near(x_, y_) {
                let sg = &segl[si];
                let d = dsq(x_, y_, sg.0, sg.1);
                if own.contains(&sg.2) {
                    if d < d_own {
                        d_own = d;
                    }
                } else if d < d_oth {
                    d_oth = d;
                }
                if sg.3 && d < d_w {
                    d_w = d;
                }
            }
            for (a, b) in &rwsegs {
                let v = dseg((x_, y_), *a, *b) - rwpx / 2.0;
                if v < d_oth {
                    d_oth = v;
                }
            }
            if d_w < 9.0 + 4f64.max(30.0 * s) {
                return false;
            }
            d_oth - d_own >= 9.0
        };
        let own_edges = |name: &IndexMap<usize, String>, letter: &str, near: Pt| -> HashSet<usize> {
            let mut o: HashSet<usize> = name.iter().filter(|(_, n)| *n == letter).map(|(j, _)| *j).collect();
            for (j, e_) in e.iter().enumerate() {
                if !name.contains_key(&j) && dpoly(near, &e_.p) < 35.0 {
                    o.insert(j);
                }
            }
            o
        };
        let mut endpos: HashMap<(u64, u64), Vec<usize>> = HashMap::new();
        for (i_, e_) in e.iter().enumerate() {
            endpos.entry(e_.k0).or_default().push(i_);
            endpos.entry(e_.k1).or_default().push(i_);
        }
        let rwdist = |q: Pt| -> f64 {
            if rwsegs.is_empty() {
                0.0
            } else {
                fmin(rwsegs.iter().map(|(a, b)| dseg(q, *a, *b)), 99.0)
            }
        };
        let rwmin = |q: Pt| fmin(rwsegs.iter().map(|(a, b)| dseg(q, *a, *b) - rwpx / 2.0), 99.0);
        let mid_of = |path: &[Pt]| -> (Pt, Pt) {
            let tot = plen(path);
            let mut acc = 0.0;
            for w in path.windows(2) {
                let (a, b) = (w[0], w[1]);
                let l = hyp(a, b);
                if acc + l >= tot / 2.0 && l > 0.0 {
                    let t = (tot / 2.0 - acc) / l;
                    return ((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t), ((b.0 - a.0) / l, (b.1 - a.1) / l));
                }
                acc += l;
            }
            (path[path.len() - 1], (1.0, 0.0))
        };
        let place_beside = |pl: &mut Placer, allpills: &[Pt], letter: &str, path: &[Pt]| -> Option<Pt> {
            let ((mx, my), (ux, uy)) = mid_of(path);
            let (nx_, ny_) = (-uy, ux);
            let w_ = 8.0 + letter.chars().count() as f64 * 6.2;
            let mut cands: Vec<Cand<Pt>> = vec![];
            for sl in [0i64, 4, -4, 8, -8] {
                for off in [15i64, -15, 18, -18, 22, -22] {
                    let (slf, of) = (sl as f64, off as f64);
                    let (x_, y_) = (mx + ux * slf + nx_ * of, my + uy * slf + ny_ * of);
                    if allpills.iter().any(|m_| hyp((x_, y_), *m_) < 24.0) {
                        continue;
                    }
                    if rwsegs.iter().map(|(a, b)| dseg((x_, y_), *a, *b) - rwpx / 2.0).fold(f64::INFINITY, f64::min) < 8.0
                        || rwsegs.iter().any(|(a, b)| crosses((mx, my), (x_, y_), *a, *b))
                    {
                        continue;
                    }
                    if d_taxi(x_, y_, false) < 10.0 {
                        continue;
                    }
                    let tow = rwdist((x_, y_)) < rwdist((mx, my));
                    if tow && rwdist((x_, y_)) - rwpx / 2.0 < 30.0 {
                        continue;
                    }
                    cands.push((
                        vec![[x_ - w_ / 2.0 - 1.0, y_ - 8.0, x_ + w_ / 2.0 + 1.0, y_ + 8.0]],
                        sl.abs() as f64 / 2.0 + (off.abs() - 15).abs() as f64 / 3.0 + if tow { 6.0 } else { 0.0 },
                        (x_, y_),
                    ));
                }
            }
            pl.best(&cands).or_else(|| pl.best_hard(&cands))
        };
        // pavement mask
        let mut mask = Mask::new(W as i32, H as i32);
        for t3 in av(&self.d, "pavement") {
            let p: Vec<Pt> = t3.as_array().unwrap().iter().map(|q| self.pl(llp(q))).collect();
            mask.polygon(&p);
        }
        let inside = |q: Pt| 0.0 <= q.0 && q.0 < W as f64 && 0.0 <= q.1 && q.1 < H as f64 && mask.get(q.0 as i32, q.1 as i32) > 0;
        let trace_stub = |hpx: Pt, nrm: Pt, rw_dir: Pt| -> Option<Vec<Pt>> {
            let mut best_: Option<(f64, Vec<Pt>)> = None;
            let base = nrm.1.atan2(nrm.0);
            for da in (-75i64..76).step_by(5) {
                let a_ = base + (da as f64).to_radians();
                let (ux, uy) = (a_.cos(), a_.sin());
                if (ux * rw_dir.0 + uy * rw_dir.1).abs() > 0.9 {
                    continue;
                }
                let mut l_ = 0i64;
                let mut hit = false;
                for st in (4i64..200).step_by(2) {
                    let q = (hpx.0 + ux * st as f64, hpx.1 + uy * st as f64);
                    if !inside(q) {
                        break;
                    }
                    l_ = st;
                    if st > 12 && e.iter().flat_map(|e_| e_.p.windows(2).map(move |w| dseg(q, w[0], w[1]))).fold(f64::INFINITY, f64::min) < 4.0 {
                        hit = true;
                        break;
                    }
                }
                let score = l_ as f64 + if hit { 1000.0 } else { 0.0 } - da.abs() as f64 * 0.3;
                if best_.as_ref().map_or(true, |b| score > b.0) {
                    best_ = Some((score, vec![hpx, (hpx.0 + ux * l_ as f64, hpx.1 + uy * l_ as f64)]));
                }
            }
            best_.and_then(|b| if plen(&b.1) > 10.0 { Some(b.1) } else { None })
        };
        for (l_, ll_) in &ordered {
            if !in_hs(l_, *ll_) {
                continue;
            }
            let hpx = self.pl(*ll_);
            if holdpills.get(l_).is_some_and(|v| v.iter().any(|m_| hyp(hpx, *m_) < 150.0)) {
                continue;
            }
            if rws.is_empty() {
                continue;
            }
            let rr_ = crate::py::min_by_key(&rws, |r| dseg(hpx, r.ea, r.eb)).unwrap();
            let (rdx, rdy) = (rr_.eb.0 - rr_.ea.0, rr_.eb.1 - rr_.ea.1);
            let rl = rdx.hypot(rdy);
            let (rdx, rdy) = (rdx / rl, rdy / rl);
            let mut nrm = (-rdy, rdx);
            if (hpx.0 - rr_.ea.0) * nrm.0 + (hpx.1 - rr_.ea.1) * nrm.1 < 0.0 {
                nrm = (-nrm.0, -nrm.1);
            }
            let mut best: Option<(f64, usize)> = None;
            for (i_, e_) in e.iter().enumerate() {
                let d_ = dpoly(hpx, &e_.p);
                if d_ < 20.0 && best.map_or(true, |b| d_ < b.0) {
                    best = Some((d_, i_));
                }
            }
            let mut stubpath = None;
            if let Some((_, bi)) = best {
                let p0 = &e[bi].p;
                let idx: Vec<usize> = (0..p0.len() - 1).collect();
                let j_ = *crate::py::min_by_key(&idx, |j| dseg(hpx, p0[*j], p0[*j + 1])).unwrap();
                let (ex, ey) = (p0[j_ + 1].0 - p0[j_].0, p0[j_ + 1].1 - p0[j_].1);
                let mut el = ex.hypot(ey);
                if el == 0.0 {
                    el = 1.0;
                }
                if (ex / el * rdx + ey / el * rdy).abs() > 0.85 {
                    best = None;
                }
            }
            if best.map_or(true, |b| b.0 > 8.0) {
                stubpath = trace_stub(hpx, nrm, (rdx, rdy));
            }
            if let Some(sp) = stubpath {
                if let Some(res) = place_beside(&mut pl, &allpills, l_, &sp) {
                    g.push(pill(res.0, res.1, l_));
                    named_.insert(l_.clone());
                    allpills.push(res);
                    holdpills.entry(l_.clone()).or_default().push(res);
                }
                continue;
            }
            let Some((_, i_)) = best else { continue };
            let mut p_ = e[i_].p.clone();
            let mut kend;
            if rwdist(p_[0]) > rwdist(p_[p_.len() - 1]) {
                p_.reverse();
                kend = e[i_].k0;
            } else {
                kend = e[i_].k1;
            }
            let idx: Vec<usize> = (0..p_.len()).collect();
            let j0 = *crate::py::min_by_key(&idx, |j| hyp(p_[*j], hpx)).unwrap();
            let mut path: Vec<Pt> = vec![hpx];
            path.extend_from_slice(&p_[j0 + 1..]);
            let mut cur = i_;
            for _ in 0..20 {
                let ep = endpos.get(&kend).cloned().unwrap_or_default();
                if ep.len() != 2 {
                    break;
                }
                let nxt_: Vec<usize> = ep.into_iter().filter(|k| *k != cur).collect();
                if nxt_.is_empty() {
                    break;
                }
                let nxt = nxt_[0];
                let mut q_ = e[nxt].p.clone();
                if e[nxt].k1 == kend {
                    q_.reverse();
                    kend = e[nxt].k0;
                } else {
                    kend = e[nxt].k1;
                }
                path.extend_from_slice(&q_[1..]);
                cur = nxt;
            }
            if plen(&path) < 15.0 {
                continue;
            }
            if let Some(res) = place_beside(&mut pl, &allpills, l_, &path) {
                g.push(pill(res.0, res.1, l_));
                named_.insert(l_.clone());
                allpills.push(res);
                holdpills.entry(l_.clone()).or_default().push(res);
            }
        }

        // label beside the longest straight section of each taxiway
        let straights = |p: &[Pt]| -> Vec<(Pt, Pt)> {
            let mut runs: Vec<Vec<Pt>> = vec![];
            let mut cur = vec![p[0]];
            for &q in &p[1..] {
                cur.push(q);
                if cur.len() >= 3 {
                    let (a, b, c) = (cur[0], cur[cur.len() - 2], cur[cur.len() - 1]);
                    let h1 = (b.1 - a.1).atan2(b.0 - a.0);
                    let h2 = (c.1 - b.1).atan2(c.0 - b.0);
                    if (pmod(h2 - h1 + std::f64::consts::PI, 2.0 * std::f64::consts::PI) - std::f64::consts::PI).abs() > 12f64.to_radians() {
                        runs.push(cur[..cur.len() - 1].to_vec());
                        cur = vec![b, c];
                    }
                }
            }
            runs.push(cur);
            runs.into_iter().filter(|r| r.len() >= 2).map(|r| (r[0], r[r.len() - 1])).collect()
        };
        let mut letters: Vec<String> = name.values().cloned().collect();
        letters.sort();
        letters.dedup();
        letters.sort_by_key(|k| k.chars().count());
        for letter in &letters {
            let total = pysum(name.iter().filter(|(_, n)| *n == letter).map(|(j, _)| plen(&e[*j].p))) / s;
            if named_.contains(letter) && total < 1600.0 {
                continue;
            }
            let mut segs: Vec<(Pt, Pt)> = vec![];
            for (j, n) in &name {
                if n == letter {
                    segs.extend(straights(&e[*j].p));
                }
            }
            segs.sort_by(|a, b| (-hyp(a.0, a.1)).partial_cmp(&-hyp(b.0, b.1)).unwrap());
            let mut want = if total > 1600.0 { 2 } else { 1 };
            let w_ = 8.0 + letter.chars().count() as f64 * 6.2;
            let mut mine: Vec<Pt> = holdpills.get(letter).cloned().unwrap_or_default();
            want += mine.len();
            for (a, b) in &segs {
                if mine.len() >= want {
                    break;
                }
                let l_ = hyp(*a, *b);
                if l_ < 12.0 || mine.iter().any(|m_| dseg(*m_, *a, *b) < 150.0) {
                    continue;
                }
                let (ux, uy) = ((b.0 - a.0) / l_, (b.1 - a.1) / l_);
                let (nx_, ny_) = (-uy, ux);
                let mut cands: Vec<Cand<Pt>> = vec![];
                for f_ in [0.5, 0.46, 0.54] {
                    for off in [15i64, -15, 18, -18, 22, -22] {
                        let of = off as f64;
                        let (x_, y_) = (a.0 + ux * l_ * f_ + nx_ * of, a.1 + uy * l_ * f_ + ny_ * of);
                        if allpills.iter().any(|m_| hyp((x_, y_), *m_) < 30.0) {
                            continue;
                        }
                        if rwmin((x_, y_)) < 8.0 {
                            continue;
                        }
                        let mid_ = (a.0 + ux * l_ * f_, a.1 + uy * l_ * f_);
                        if rwsegs.iter().any(|(p_, q_)| crosses(mid_, (x_, y_), *p_, *q_)) {
                            continue;
                        }
                        if eseg11.iter().any(|&(p_, q_, bx0, by0, bx1, by1)| bx0 < x_ && x_ < bx1 && by0 < y_ && y_ < by1 && dseg((x_, y_), p_, q_) < 11.0) {
                            continue;
                        }
                        let towards = fmin(rwsegs.iter().map(|(p_, q_)| dseg((x_, y_), *p_, *q_)), 99.0) < fmin(rwsegs.iter().map(|(p_, q_)| dseg(mid_, *p_, *q_)), 99.0);
                        cands.push((
                            vec![[x_ - w_ / 2.0 - 1.0, y_ - 8.0, x_ + w_ / 2.0 + 1.0, y_ + 8.0]],
                            (f_ - 0.5f64).abs() * 20.0 + (off.abs() - 15).abs() as f64 / 3.0 + if towards { 3.0 } else { 0.0 },
                            (x_, y_),
                        ));
                    }
                }
                if let Some(res) = pl.best(&cands).or_else(|| pl.best_hard(&cands)) {
                    g.push(pill(res.0, res.1, letter));
                    mine.push(res);
                    allpills.push(res);
                    named_.insert(letter.clone());
                }
            }
        }

        for (l_, ll_) in &ordered {
            if !in_hs(l_, *ll_) || named_.contains(l_) {
                continue;
            }
            let hpx = self.pl(*ll_);
            if holdpills.get(l_).is_some_and(|v| v.iter().any(|m_| hyp(hpx, *m_) < 150.0)) {
                continue;
            }
            let own = own_edges(&name, l_, hpx);
            let mut best_r: Option<(f64, &Rw)> = None;
            for r in &rws {
                let d_ = dseg(hpx, r.ea, r.eb);
                if best_r.map_or(true, |b| d_ < b.0) {
                    best_r = Some((d_, r));
                }
            }
            let Some((_, r)) = best_r else { continue };
            let (ux, uy) = (r.eb.0 - r.ea.0, r.eb.1 - r.ea.1);
            let l = ux.hypot(uy);
            let (ux, uy) = (ux / l, uy / l);
            let (mut nx, mut ny) = (-uy, ux);
            if (hpx.0 - r.ea.0) * nx + (hpx.1 - r.ea.1) * ny < 0.0 {
                nx = -nx;
                ny = -ny;
            }
            let w_ = 8.0 + l_.chars().count() as f64 * 6.2;
            let mut dirv = (nx, ny);
            let mut bestd = 25.0;
            let ownpts: Vec<Pt> = name
                .iter()
                .filter(|(_, n)| *n == l_)
                .flat_map(|(j, _)| e[*j].p.iter().copied())
                .filter(|q| {
                    let d = hyp(*q, hpx);
                    12.0 < d && d < 90.0
                })
                .collect();
            if !ownpts.is_empty() {
                let far_ = *crate::py::max_by_key(&ownpts, |q| fmin(rwsegs.iter().map(|(a, b)| dseg(*q, *a, *b)), 99.0)).unwrap();
                let (vx, vy) = (far_.0 - hpx.0, far_.1 - hpx.1);
                let lv = vx.hypot(vy);
                dirv = (vx / lv, vy / lv);
                bestd = -1.0;
            }
            if bestd > 0.0 {
                for e_ in e.iter() {
                    let p_ = &e_.p;
                    let dd_ = dpoly(hpx, p_);
                    if dd_ < bestd {
                        let ends = [p_[0], p_[p_.len() - 1]];
                        let far_ = *crate::py::max_by_key(&ends, |q| fmin(rwsegs.iter().map(|(a, b)| dseg(*q, *a, *b)), 99.0)).unwrap();
                        let (vx, vy) = (far_.0 - hpx.0, far_.1 - hpx.1);
                        let lv = vx.hypot(vy);
                        if lv > 8.0 && vx * nx + vy * ny > 0.0 {
                            bestd = dd_;
                            dirv = (vx / lv, vy / lv);
                        }
                    }
                }
            }
            let (px_, py_) = (-dirv.1, dirv.0);
            let mut cands: Vec<Cand<Pt>> = vec![];
            for d_ in (18i64..46).step_by(2) {
                for lat in [0i64, 8, -8, 12, -12, 16, -16] {
                    let (df, lf) = (d_ as f64, lat as f64);
                    let (x_, y_) = (hpx.0 + dirv.0 * df + px_ * lf, hpx.1 + dirv.1 * df + py_ * lf);
                    if allpills.iter().any(|m_| hyp((x_, y_), *m_) < 20.0) {
                        continue;
                    }
                    if rwsegs.iter().map(|(a, b)| dseg((x_, y_), *a, *b) - rwpx / 2.0).fold(f64::INFINITY, f64::min) < 8.0
                        || rwsegs.iter().any(|(a, b)| crosses(hpx, (x_, y_), *a, *b))
                    {
                        continue;
                    }
                    if d_taxi(x_, y_, true) < 7.0 {
                        continue;
                    }
                    cands.push((vec![[x_ - w_ / 2.0 - 1.0, y_ - 8.0, x_ + w_ / 2.0 + 1.0, y_ + 8.0]], (d_ - 26).abs() as f64 / 3.0 + lat.abs() as f64 / 4.0, (x_, y_)));
                }
            }
            if let Some(res) = pl.best_hard(&cands) {
                g.push(pill(res.0, res.1, l_));
                named_.insert(l_.clone());
                allpills.push(res);
                holdpills.entry(l_.clone()).or_default().push(res);
                continue;
            }
            let mut cands: Vec<Cand<Pt>> = vec![];
            for e_ in e.iter() {
                for w in e_.p.windows(2) {
                    let (a, b) = (w[0], w[1]);
                    let l = hyp(a, b);
                    if l == 0.0 || dseg(hpx, a, b) > 40.0 {
                        continue;
                    }
                    let (nx2, ny2) = (-(b.1 - a.1) / l, (b.0 - a.0) / l);
                    for t in (0..=(l as i64)).step_by(2) {
                        let tf = t as f64;
                        let q = (a.0 + (b.0 - a.0) * tf / l, a.1 + (b.1 - a.1) * tf / l);
                        for off in [15i64, -15, 18, -18, 22, -22] {
                            let of = off as f64;
                            let (x_, y_) = (q.0 + nx2 * of, q.1 + ny2 * of);
                            let dh = (x_ - hpx.0).hypot(y_ - hpx.1);
                            if !(11.0..=34.0).contains(&dh) {
                                continue;
                            }
                            let far = (x_ - hpx.0) * nx + (y_ - hpx.1) * ny < 0.0;
                            if rwsegs.iter().any(|(a2, b2)| crosses(hpx, (x_, y_), *a2, *b2)) {
                                continue;
                            }
                            if allpills.iter().any(|m_| hyp((x_, y_), *m_) < 20.0) {
                                continue;
                            }
                            if !clear_for(x_, y_, &own) {
                                continue;
                            }
                            cands.push((
                                vec![[x_ - w_ / 2.0 - 1.0, y_ - 8.0, x_ + w_ / 2.0 + 1.0, y_ + 8.0]],
                                (dh - 17.0).abs() + (off.abs() - 15).abs() as f64 + if far { 4.0 } else { 0.0 },
                                (x_, y_),
                            ));
                        }
                    }
                }
            }
            let mut res = pl.best_hard(&cands);
            if res.is_none() {
                let mut cands: Vec<Cand<Pt>> = vec![];
                for rr in (16i64..70).step_by(3) {
                    for k in 0..24i64 {
                        let a_ = ((15 * k) as f64).to_radians();
                        let (x_, y_) = (hpx.0 + rr as f64 * a_.cos(), hpx.1 + rr as f64 * a_.sin());
                        let side = (x_ - hpx.0) * nx + (y_ - hpx.1) * ny;
                        if allpills.iter().any(|m_| hyp((x_, y_), *m_) < 22.0) {
                            continue;
                        }
                        if d_taxi(x_, y_, false) < 6.0 {
                            continue;
                        }
                        if rwmin((x_, y_)) < 10.0 {
                            continue;
                        }
                        if rwsegs.iter().any(|(a, b)| crosses(hpx, (x_, y_), *a, *b)) {
                            continue;
                        }
                        cands.push((vec![[x_ - w_ / 2.0 - 1.0, y_ - 8.0, x_ + w_ / 2.0 + 1.0, y_ + 8.0]], rr as f64 + if side < 0.0 { 6.0 } else { 0.0 }, (x_, y_)));
                    }
                }
                res = pl.best_hard(&cands);
            }
            if let Some(res) = res {
                g.push(pill(res.0, res.1, l_));
                named_.insert(l_.clone());
                allpills.push(res);
                holdpills.entry(l_.clone()).or_default().push(res);
            }
        }

        // runway length text
        let wm = self.rwy_width() as f64;
        for r in &rws {
            let txt = format!("{:.0} x {:.0} [m] / {:.0} x {:.0} [ft]", r.l, wm, r.l / 0.3048, wm / 0.3048);
            let (ux, uy) = (r.eb.0 - r.ea.0, r.eb.1 - r.ea.1);
            let l = ux.hypot(uy);
            let (ux, uy) = (ux / l, uy / l);
            let mut rot = uy.atan2(ux).to_degrees();
            rot = if rot > 90.0 { rot - 180.0 } else if rot < -90.0 { rot + 180.0 } else { rot };
            let mut cands: Vec<Cand<(f64, f64, f64)>> = vec![];
            for side in [-1i64, 1] {
                for dd in [14i64, 18, 24, 30] {
                    for f_ in [0.5, 0.4, 0.6, 0.3, 0.7] {
                        let x = r.ea.0 + ux * l * f_ - uy * side as f64 * dd as f64;
                        let y = r.ea.1 + uy * l * f_ + ux * side as f64 * dd as f64;
                        cands.push((text_boxes(x, y, txt.chars().count() as f64 * 5.6, 11.0, rot), dd as f64 / 5.0 + (f_ - 0.5f64).abs() * 8.0, (x, y, rot)));
                    }
                }
            }
            if let Some(res) = pl.best(&cands) {
                g.push(tc(res.0, res.1, &txt, 10, "normal", "#000", Some(res.2)));
            }
        }

        // free text
        let place = |pl: &mut Placer, g: &mut Vec<String>, txt: &str, size: f64, want: Pt| {
            let maxd = 70i64;
            let (w_, h_) = (txt.chars().count() as f64 * size * 0.58, size * 1.1);
            let mut cands: Vec<Cand<Pt>> = vec![];
            for rr in [0i64, 8, 16, 26, 38, 52, maxd] {
                for k in 0..(if rr != 0 { 12 } else { 1 }) {
                    let a = ((30 * k) as f64).to_radians();
                    let (x, y) = (want.0 + rr as f64 * a.cos(), want.1 + rr as f64 * a.sin());
                    cands.push((vec![[x - w_ / 2.0, y - h_ / 2.0, x + w_ / 2.0, y + h_ / 2.0]], rr as f64 / 8.0, (x, y)));
                }
            }
            if let Some(res) = pl.best(&cands) {
                g.push(tc(res.0, res.1, txt, size, "normal", "#000", None));
            }
        };
        if let Some(twp) = twp {
            g.push(tc(twp.0, twp.1 - 9.0, "☆", 12, "normal", "#000", None));
            place(&mut pl, &mut g, "TWR", 8.5, (twp.0 - 22.0, twp.1));
        }
        for (txt, x, y) in &navs {
            place(&mut pl, &mut g, txt, 8.5, (*x, *y - 14.0));
        }
        for (rx, lbl) in [(r"airport_part|terminal", "Terminal"), (r"hangar|hungar", "Hangars")] {
            let rx = re(rx);
            let sel: Vec<Pt> = av(&self.d, "buildings").iter().filter(|b| rx.is_match(sv(b, "type"))).map(|b| self.plv(b)).collect();
            if !sel.is_empty() {
                let n = sel.len() as f64;
                place(&mut pl, &mut g, lbl, 8.5, (pysum(sel.iter().map(|q| q.0)) / n, pysum(sel.iter().map(|q| q.1)) / n));
            }
        }
        if let Some(el) = self.nm.elev_m {
            let ft = round0(el / 0.3048);
            let mut cands: Vec<Cand<(i64, i64)>> = vec![];
            let mut x = MX0 + 40;
            while x < MX1 - 40 {
                let mut y = MY0 + 40;
                while y < MY1 - 60 {
                    cands.push((vec![[(x - 20) as f64, (y - 10) as f64, (x + 20) as f64, (y + 32) as f64]], (x as f64 - CX).abs() / 200.0, (x, y)));
                    y += 30;
                }
                x += 30;
            }
            if let Some((x, y)) = pl.best(&cands) {
                let (x, y) = (x as f64, y as f64);
                g.push(
                    ta(x, y, "ELEV", 9.5, "normal", "middle")
                        + &ta(x, y + 13.0, &ft.to_string(), 10, "bold", "middle")
                        + &t_(x + 14.0, y + 13.0, "[ft]", N::I(8))
                        + &ta(x, y + 26.0, &round0(el).to_string(), 10, "bold", "middle")
                        + &t_(x + 10.0, y + 26.0, "[m]", N::I(8)),
                );
            }
        }

        // coordinates box
        let coordinates = g.len();
        g.push(format!("<rect x=\"{bx}\" y=\"{by}\" width=\"{bw}\" height=\"{bh}\" fill=\"#fff\" stroke=\"#999\"/>"));
        g.push(ta((bx + 10) as f64, (by + 18) as f64, "Coordinates:", 10, "bold", "start"));
        let mut per = if nrow > 0 { nrow.div_ceil(cols) } else { 0 };
        if self.holds_sheet {
            per = 1;
            hp.clear();
            g.push(t_((bx + 10) as f64, (by + 34) as f64, &format!("{nrow} hold positions: see P{}", self.sheet.unwrap_or(1) + 1), N::F(8.5)));
        }
        for (i, (k_, _, _, h)) in hp.iter().enumerate() {
            let (cx_, row) = if per > 0 { (bx + 10 + (i / per) as i64 * 270, (i % per) as i64) } else { (bx + 10, 0) };
            let yy = (by + 34 + row * 13) as f64;
            let (la, lo) = fmt_ll(fv(h, "lat").unwrap(), fv(h, "lon").unwrap());
            let cx_ = cx_ as f64;
            g.push(
                t_(cx_, yy, k_, N::F(8.5))
                    + &t_(cx_ + 24.0, yy, &la, N::I(8))
                    + &t_(cx_ + 94.0, yy, &lo, N::I(8))
                    + &t_(cx_ + 166.0, yy, &format!("TWY {} - RWY {}", sv(h, "taxiway"), sv(h, "runway")), N::I(8)),
            );
        }
        let yn = (by + 34 + per as i64 * 13 + 6) as f64;
        if nrow > 0 || truthy(self.d.get("signs")) {
            g.push(t_((bx + 10) as f64, yn, "Hold positions from DCS holding signs.", N::F(8.5)));
            g.push(t_((bx + 10) as f64, yn + 13.0, "TWY letters from DCS location / holding signs.", N::F(8.5)));
        } else {
            g.push(t_((bx + 10) as f64, yn, "No taxiway signs in DCS at this airfield:", N::F(8.5)));
            g.push(t_((bx + 10) as f64, yn + 13.0, "no TWY letters and hold positions.", N::F(8.5)));
        }
        if self.gnd_without_table {
            g.truncate(coordinates);
        } else if self.deferred && nrow > 0 {
            g.insert(coordinates, "<!--GND-TABLE-->".into());
            g.push("<!--/GND-TABLE-->".into());
        }
        g.push(if self.deferred { format!("{NA_TOKEN}{}:{}-->", na.0, na.1) } else { self.north_arrow(na.0, na.1) });
        let tail = g.split_off(2.min(g.len()));
        g.extend(fg);
        g.extend(tail);
        (g, rws)
    }

    fn gnd_optional(&self, kind: &str, svg: String) -> String {
        if self.deferred { format!("<!--GND-{kind}-->{svg}<!--/GND-{kind}-->") } else { svg }
    }

    pub(crate) fn tables(&self, rws: &[Rw]) -> Vec<String> {
        let mut t: Vec<String> = vec![];
        let y0 = 780i64;
        let ils = self.ils(rws);
        let i = N::I;
        t.push(rect_box(i(30), i(y0), i(708), i(50)));
        for x in [330, 440, 530] {
            t.push(vline(i(x), i(y0), i(y0 + 50), N::F(0.6)));
        }
        let y0f = y0 as f64;
        t.push(t_(45.0, y0f + 12.0, "RWY", i(8)) + &t_(90.0, y0f + 12.0, "ILS", i(8)) + &t_(150.0, y0f + 12.0, "IDENT", i(8)) + &t_(215.0, y0f + 12.0, "GP", i(8)));
        t.push(hline(i(30), i(330), i(y0 + 16), N::F(0.4)));
        if ils.is_empty() {
            t.push(ta(180.0, y0f + 36.0, "no ILS", 9, "normal", "middle"));
        }
        let rowsz = i(14).min(N::F(30.0 / ils.len().max(1) as f64));
        for (k, (rw, (f_, id_, gs))) in ils.iter().enumerate() {
            let yy = y0f + 25.0 + k as f64 * rowsz.f();
            let sz = i(9).min(N::F(rowsz.f() * 0.85));
            t.push(text(45.0, yy, rw, sz, "bold", "start", "#000", None, "") + &t_(90.0, yy, f_, sz) + &t_(150.0, yy, id_, sz) + &t_(215.0, yy, if *gs { "GS" } else { "LOC" }, sz));
        }
        let (la, lo) = fmt_ll(self.nm.lat0, self.nm.lon0);
        t.push(ta(385.0, y0f + 14.0, "ARP", 10, "normal", "middle") + &ta(385.0, y0f + 30.0, &la, 9, "normal", "middle") + &ta(385.0, y0f + 44.0, &lo, 9, "normal", "middle"));
        if let Some(el) = self.nm.elev_m {
            t.push(
                ta(485.0, y0f + 14.0, "ELEV", 10, "normal", "middle")
                    + &ta(485.0, y0f + 30.0, &format!("{} [ft]", round0(el / 0.3048)), 10, "bold", "middle")
                    + &ta(485.0, y0f + 44.0, &format!("{} [m]", round0(el)), 10, "bold", "middle"),
            );
        }
        t.extend(self.scale_bar(545, y0));

        // declared distances
        let y1 = 840i64;
        let mut ends: Vec<(String, f64, f64, Pt)> = vec![];
        for r in rws {
            ends.push((r.a.clone(), r.l, r.l - r.da, r.thr_a_ll));
            ends.push((r.b.clone(), r.l, r.l - r.db, r.thr_b_ll));
        }
        ends.sort_by(|a, b| a.0.cmp(&b.0));
        let nr = ends.len().max(1);
        let rh = i(15).min(N::F(62.0 / nr as f64));
        let cols = [30i64, 130, 240, 350, 460, 570, 738];
        let heads = ["RWY", "TORA", "TODA", "ASDA", "LDA", "PSN THR"];
        t.push(rect_box(i(30), i(y1), i(708), i(82)));
        for c in &cols[1..cols.len() - 1] {
            t.push(vline(i(*c), i(y1), i(y1 + 82), N::F(0.6)));
        }
        t.push(hline(i(30), i(738), i(y1 + 20), i(1)));
        for (k, h_) in heads.iter().enumerate() {
            t.push(ta((cols[k] + cols[k + 1]) as f64 / 2.0, (y1 + 14) as f64, h_, 10, "normal", "middle"));
        }
        for (k, (nm, tora, lda, thr)) in ends.iter().enumerate() {
            let yy = (y1 + 20) as f64 + rh.f() * (k as f64 + 0.5) + 3.0;
            let sz = N::F(8.5).min(N::F(rh.f() * 0.7));
            t.push(text(80.0, yy, nm, sz.add(i(1)), "bold", "middle", "#000", None, ""));
            for (j, v) in [tora, tora, tora, lda].iter().enumerate() {
                t.push(text((cols[j + 1] + cols[j + 2]) as f64 / 2.0, yy, &format!("{:.0} [ft] {:.0} [m]", *v / 0.3048, v), sz, "normal", "middle", "#000", None, ""));
            }
            let (la, lo) = fmt_ll(thr.0, thr.1);
            let cut = |s: &str| {
                let c: Vec<char> = s.chars().collect();
                format!("{}{}", c[..c.len() - 2].iter().collect::<String>(), c[c.len() - 1])
            };
            t.push(text(654.0, yy, &format!("{} {}", cut(&la), cut(&lo)), i(7).min(sz), "normal", "middle", "#000", None, ""));
        }

        // frequencies
        let y2 = 932i64;
        let r = self.d.get("radio_mhz").cloned().unwrap_or(Value::Null);
        let navs = self.navaids();
        let heads = ["Tower VHF", "Tower UHF", "VHF FM", "HF", "NAVAIDS"];
        let fq = |k: &str| if truthy(r.get(k)) { format!("{:.3}", fv(&r, k).unwrap_or(0.0)) } else { "—".into() };
        let nv: Vec<String> = navs.iter().take(3).map(|(t_, cs, f, ch, _, _)| format!("{t_} {cs} {}", if f.is_empty() { ch } else { f })).collect();
        let vals = [fq("VHF_HI"), fq("UHF"), fq("VHF_LOW"), fq("HF"), if nv.is_empty() { "—".into() } else { nv.join(", ") }];
        let cols = [30i64, 130, 230, 330, 430, 738];
        t.push(rect_box(i(30), i(y2), i(708), i(40)));
        t.push(hline(i(30), i(738), i(y2 + 20), N::F(0.6)));
        for c in &cols[1..cols.len() - 1] {
            t.push(vline(i(*c), i(y2), i(y2 + 40), N::F(0.6)));
        }
        for (k, (h_, v)) in heads.iter().zip(vals.iter()).enumerate() {
            let cx_ = (cols[k] + cols[k + 1]) as f64 / 2.0;
            t.push(ta(cx_, (y2 + 14) as f64, h_, 9, "normal", "middle") + &ta(cx_, (y2 + 34) as f64, v, if k < 4 { 8.5 } else { 7.5 }, "normal", "middle"));
        }
        t
    }

    /// Viewer version of GND P1 without the optional holding-point table.
    pub(crate) fn gnd_page_without_table(&mut self) -> Option<String> {
        if av(&self.d, "holds").is_empty() {
            return None;
        }
        self.gnd_without_table = true;
        let svg = self.gnd_page();
        self.gnd_without_table = false;
        Some(svg)
    }

    /// the GND sheet
    pub fn gnd_page(&mut self) -> String {
        let (g, rws) = self.gnd();
        let title = if truthy(self.d.get("runway_geometry")) { "AERODROME CHART" } else { "HELIPORT CHART" };
        let tb = self.tables(&rws);
        self.page_frame(title, &g, &tb, true)
    }

    /// the hold position sheet (holds that do not fit beside the map)
    pub fn holds_page(&mut self) -> String {
        let hl = self.holds_layout();
        let mut g = vec![
            format!("<rect x=\"{MX0}\" y=\"{MY0}\" width=\"{}\" height=\"{}\" fill=\"#fff\"/>", MX1 - MX0, MY1 - MY0),
            ta((MX0 + 14) as f64, (MY0 + 24) as f64, "Coordinates:", 11, "bold", "start"),
        ];
        let n = hl.holds.len();
        let cols = if n <= 50 { 1 } else { 2 };
        let per = n.div_ceil(cols).max(1);
        let dy = N::I(15).min(N::F((MY1 - MY0 - 90) as f64 / per as f64));
        for (k, h) in hl.holds.iter().enumerate() {
            let cx_ = (MX0 + 14 + (k / per) as i64 * 350) as f64;
            let yy = (MY0 + 46) as f64 + (k % per) as f64 * dy.f();
            let (la, lo) = fmt_ll(fv(h, "lat").unwrap(), fv(h, "lon").unwrap());
            g.push(
                t_(cx_, yy, &format!("P{}", k + 1), N::I(9))
                    + &t_(cx_ + 30.0, yy, &la, N::F(8.5))
                    + &t_(cx_ + 108.0, yy, &lo, N::F(8.5))
                    + &t_(cx_ + 188.0, yy, &format!("TWY {} - RWY {}", sv(h, "taxiway"), sv(h, "runway")), N::F(8.5)),
            );
        }
        let yn = (MY0 + 46) as f64 + per as f64 * dy.f() + 8.0;
        g.push(t_((MX0 + 14) as f64, yn, "Hold positions from DCS holding signs; positions P1, P2 ... as on P1.", N::F(8.5)));
        self.page_frame("HOLD POSITIONS", &g, &[], true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn gnd_without_table_recenters_airfield_and_keeps_optional_points() {
        let a = (33.80, 35.48);
        let b = (33.83, 35.49);
        let holds: Vec<_> = (0..18).map(|i| json!({
            "lat": a.0 + (b.0 - a.0) * i as f64 / 17.0,
            "lon": a.1 + (b.1 - a.1) * i as f64 / 17.0,
            "taxiway": "A",
            "runway": "03",
        })).collect();
        let d = json!({
            "center": {"lat": 33.815, "lon": 35.485},
            "network": [{"ll": [a, b]}],
            "holds": holds,
        });
        let mut chart = Chart::new("Test", d, &json!({}), None, false, Some(1));
        chart.deferred = true;
        let regular = chart.gnd_page();
        let scale = chart.s;
        let expanded = chart.gnd_page_without_table().unwrap();

        assert!(regular.contains("<!--GND-TABLE-->"));
        assert!(!expanded.contains("Coordinates:"));
        assert_eq!(expanded.matches("r=\"3\" fill=\"none\" stroke=\"#d00\"").count(), 18);
        assert!(expanded.contains("<!--GND-POINT-->"));
        assert!(expanded.contains("Tower VHF"));
        let (a, b) = (chart.pl(a), chart.pl(b));
        assert!(((a.0 + b.0) / 2.0 - CX).abs() < 0.01);
        assert!(((a.1 + b.1) / 2.0 - CY).abs() < 0.01);
        assert!(chart.s >= scale);
        assert_eq!(chart.gnd_page(), regular);
    }
}

/// north arrow: TN up and, with a known variation v (east positive), the MN arrow and 'VAR x.x° E (year)'
pub fn north_arrow_svg(x: i64, y: i64, v: Option<f64>, year: i64) -> String {
    let mut o = north_arrow_base(x, y);
    let (xf, yf) = (x as f64, y as f64);
    let Some(v) = v else {
        return o + &ta(xf, yf - 55.0, "N", 8, "normal", "middle") + &text(xf + 6.0, yf - 8.0, "DCS grid, VAR 0°", N::I(6), "normal", "start", "#000", Some(-90.0), "");
    };
    // MN drawn exaggerated, as on the DCS charts: max(12, min(35, abs(v) * 3))
    let a = (35f64.min(v.abs() * 3.0)).max(12.0).copysign(v).to_radians();
    let (mx, my) = (xf + 46.0 * a.sin(), yf - 46.0 * a.cos());
    let (hx, hy) = (xf + 50.0 * a.sin(), yf - 50.0 * a.cos());
    o += &format!(
        "<line x1=\"{x}\" y1=\"{y}\" x2=\"{mx:.1}\" y2=\"{my:.1}\" stroke=\"#000\"/><polygon points=\"{hx:.1},{hy:.1} {:.1},{:.1} {:.1},{:.1}\" fill=\"#000\"/>",
        mx - 3.0 * a.cos(),
        my - 3.0 * a.sin() + 2.0,
        mx + 3.0 * a.cos(),
        my + 3.0 * a.sin() + 2.0
    );
    let txt = format!("VAR {:.1}° {} ({})", v.abs(), if v >= 0.0 { 'E' } else { 'W' }, year);
    let side: i64 = if v >= 0.0 { 1 } else { -1 };
    let sf = side as f64;
    let tx = xf + 22.0 * a.sin() + (side * 5) as f64 * a.cos();
    let ty = yf - 22.0 * a.cos() + (side * 5) as f64 * a.sin();
    o + &ta((x - side * 2) as f64, yf - 55.0, "TN", 7.5, "normal", if side > 0 { "end" } else { "start" })
        + &ta(hx + sf * 4.0, hy, "MN", 7.5, "normal", if side > 0 { "start" } else { "end" })
        + &text(tx, ty, &txt, N::I(6), "normal", "middle", "#000", Some(a.to_degrees() - 90.0), "")
}

fn north_arrow_base(x: i64, y: i64) -> String {
    format!(
        "<g stroke=\"#000\" fill=\"none\"><line x1=\"{x}\" y1=\"{y}\" x2=\"{x}\" y2=\"{}\"/><polygon points=\"{x},{} {},{} {},{}\" fill=\"#000\"/></g>",
        y - 48,
        y - 52,
        x - 3,
        y - 44,
        x + 3,
        y - 44
    )
}

/// north arrow without variation: the arrow and 'N' (PAR sheets of the map viewer)
pub fn north_arrow_tn(x: i64, y: i64) -> String {
    north_arrow_base(x, y) + &ta(x as f64, y as f64 - 55.0, "N", 8, "normal", "middle")
}

/// placeholders of the map viewer (variation set in when a sheet is shown or saved, dcs_charts::output::apply_var)
pub const CRS_TOKEN: &str = "{{CRS:";
pub const NA_TOKEN: &str = "<!--NA:";

/// T with a Python number size (no conversion)
pub(crate) fn t_(x: f64, y: f64, s: &str, size: N) -> String {
    text(x, y, s, size, "normal", "start", "#000", None, "")
}

/// tokens of a direction board: re.findall(r'[A-Z]|\d{1,2}(?!\d)', re.sub(r'(?<=\d)(?=\d{3})', ' ', text))
fn dir_tokens(text: &str) -> Vec<String> {
    let c: Vec<char> = text.chars().collect();
    let dig = |i: usize| i < c.len() && c[i].is_ascii_digit();
    let mut s: Vec<char> = vec![];
    for i in 0..=c.len() {
        if i > 0 && dig(i - 1) && dig(i) && dig(i + 1) && dig(i + 2) {
            s.push(' ');
        }
        if i < c.len() {
            s.push(c[i]);
        }
    }
    let d = |i: usize| i < s.len() && s[i].is_ascii_digit();
    let mut out = vec![];
    let mut i = 0;
    while i < s.len() {
        if s[i].is_ascii_uppercase() {
            out.push(s[i].to_string());
            i += 1;
        } else if d(i) {
            if d(i + 1) && !d(i + 2) {
                out.push(s[i..i + 2].iter().collect());
                i += 2;
            } else if !d(i + 1) {
                out.push(s[i].to_string());
                i += 1;
            } else {
                i += 1;
            }
        } else {
            i += 1;
        }
    }
    out
}
