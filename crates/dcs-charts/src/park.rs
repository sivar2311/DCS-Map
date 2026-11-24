//! Parking position sheets: port of ParkChart and sheets() (render/park/chart.py).

use crate::chart::*;
use crate::placer::{Cand, Placer};
use crate::py::{pmod, round0};
use crate::svg::*;
use indexmap::IndexMap;
use serde_json::Value;

const MAX_ZOOM_S: f64 = (1000.0 / 0.2646) / 4000.0;
const INSET_MAX_FRAC: f64 = 0.5;
const INSET_ZOOM: [f64; 6] = [3.0, 2.4, 1.9, 1.5, 1.2, 1.0];
const INSET_MAX: usize = 2;
const NUM_SIZE: f64 = 7.5;
const NUM_SIZE_OV: f64 = 6.5;
const HALO: &str = "stroke=\"#fff\" stroke-width=\"2.4\" paint-order=\"stroke\" stroke-linejoin=\"round\"";

/// zlib.crc32
fn crc32(b: &[u8]) -> u32 {
    let mut c: u32 = 0xFFFF_FFFF;
    for &x in b {
        c ^= x as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 };
        }
    }
    !c
}

fn isdig(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_digit())
}

/// '01 - 05, 07, 09 - 12'
fn ranges(names: &[String]) -> String {
    let mut set: Vec<String> = names.to_vec();
    set.sort();
    set.dedup();
    let mut num: Vec<(u64, String)> = set.iter().filter(|n| isdig(n)).map(|n| (n.parse().unwrap_or(0), n.clone())).collect();
    num.sort();
    let other: Vec<String> = set.iter().filter(|n| !isdig(n)).cloned().collect();
    let mut out: Vec<String> = vec![];
    let mut i = 0;
    while i < num.len() {
        let mut j = i;
        while j + 1 < num.len() && num[j + 1].0 == num[j].0 + 1 {
            j += 1;
        }
        out.push(if i == j { num[i].1.clone() } else { format!("{} - {}", num[i].1, num[j].1) });
        i = j + 1;
    }
    out.extend(other);
    out.join(", ")
}

fn stand_kind(t: &str) -> &'static str {
    if t.contains("heli") {
        "heli"
    } else if t.contains("shelter") {
        "jet"
    } else {
        "both"
    }
}

fn wrap(v: &str, maxc: usize) -> Vec<String> {
    if v.is_empty() {
        return vec!["–".into()];
    }
    let (mut lines, mut cur) = (vec![], String::new());
    for part in v.split(", ") {
        let add = if cur.is_empty() { part.to_string() } else { format!("{cur}, {part}") };
        if add.chars().count() > maxc && !cur.is_empty() {
            lines.push(cur.clone() + ",");
            cur = part.to_string();
        } else {
            cur = add;
        }
    }
    lines.push(cur);
    lines
}

type St = (Value, f64, f64, f64);

impl Chart {
    /// PAR sheet: overview (focus empty) or detail sheet of the focus ramps
    pub fn new_par(af: &str, d: Value, preset: &Value, charted: Option<&[String]>, numbered: bool, page: u32) -> Chart {
        let mut c = Chart::new(af, d, preset, charted, numbered, Some(page));
        let pre = if numbered { format!("{}_", c.nm.number) } else { String::new() };
        c.filename = format!("{pre}PAR_{}_{}_P{page}", c.nm.code, c.nm.fname);
        c
    }

    pub fn stands(&self) -> Vec<Value> {
        let mut rw: Vec<(Pt, Pt, f64)> = vec![];
        for r in av(&self.d, "runway_geometry") {
            if !truthy(r.get("grass")) && truthy(r.get("pave_a_ll")) && truthy(r.get("pave_b_ll")) {
                let w = match fv(r, "width") {
                    Some(w) if w != 0.0 => w,
                    _ => 45.0,
                };
                rw.push((self.m(llp(&r["pave_a_ll"])), self.m(llp(&r["pave_b_ll"])), w / 2.0 + 3.0));
            }
        }
        let on_runway = |q: Pt| rw.iter().any(|(a, b, hw)| dseg(q, *a, *b) < *hw);
        av(&self.d, "nodes")
            .iter()
            .filter(|n| {
                let nm = sv(n, "name");
                sv(n, "type").starts_with("stand") && !nm.is_empty() && !nm.contains('#') && !on_runway(self.m((fv(n, "lat").unwrap(), fv(n, "lon").unwrap())))
            })
            .cloned()
            .collect()
    }

    pub fn ramp_of(&self, n: &Value) -> String {
        let r = sv(n, "ramp");
        if !r.is_empty() {
            return r.into();
        }
        av(&self.d, "ramps").first().map(|r| sv(r, "name").to_string()).unwrap_or_else(|| "RAMP".into())
    }

    fn park(&mut self) -> Vec<String> {
        let HoldsLayout { bw, bh, .. } = self.holds_layout();
        let stands = self.stands();
        let focus = !self.focus.is_empty();
        let (mut g, mut pl, _rws) = if focus {
            let mut pts: Vec<Pt> = vec![];
            for n in stands.iter().filter(|n| self.focus.contains(&self.ramp_of(n))) {
                let (x, y) = self.m((fv(n, "lat").unwrap(), fv(n, "lon").unwrap()));
                for dx in [-60.0, 60.0] {
                    for dy in [-60.0, 60.0] {
                        pts.push((x + dx, y + dy));
                    }
                }
            }
            self.base_map_pts(0, 0, false, Some(&pts), Some(MAX_ZOOM_S))
        } else {
            let (bw, bh) = if self.map_bottom == MY1 { (bw, bh) } else { (0, 0) };
            let r = self.base_map_pts(bw, bh, false, None, None);
            self.base = r.0.clone();
            r
        };
        if !focus && self.map_bottom == MY1 {
            let (bx, by) = self.box_corner;
            pl.add([[(bx - 4) as f64, (by - 4) as f64, (bx + bw + 4) as f64, (by + bh + 4) as f64]], true);
        }
        let fs = if focus { NUM_SIZE } else { NUM_SIZE_OV };
        let mut s_: Vec<St> = vec![];
        for n in &stands {
            let (x, y) = self.plv(n);
            let (lx, hx, ly, hy) = ((MX0 - 10) as f64, (MX1 + 10) as f64, (MY0 - 10) as f64, (self.map_bottom + 10) as f64);
            if !(lx < x && x < hx && ly < y && y < hy) {
                continue;
            }
            s_.push((n.clone(), x, y, sv(n, "name").chars().count() as f64 * fs * 0.29));
        }
        let hh = fs * 0.36;
        let mut rotd: std::collections::HashMap<usize, f64> = Default::default();
        for (i, (_, x, y, _)) in s_.iter().enumerate() {
            let mut best: Option<(f64, f64, f64)> = None;
            for (j, (_, x2, y2, _)) in s_.iter().enumerate() {
                if j == i {
                    continue;
                }
                let t = ((x2 - x).hypot(y2 - y), *x2, *y2);
                if best.map_or(true, |b| t.partial_cmp(&b) == Some(std::cmp::Ordering::Less)) {
                    best = Some(t);
                }
            }
            if let Some((d_, x2, y2)) = best {
                if d_ < 40.0 {
                    let a = (y2 - y).atan2(x2 - x).to_degrees() + 90.0;
                    rotd.insert(i, pmod(a + 90.0, 180.0) - 90.0);
                }
            }
        }
        let mut dense: std::collections::BTreeSet<usize> = Default::default();
        for i in 0..s_.len() {
            let (_, x, y, hw) = &s_[i];
            for j in i + 1..s_.len() {
                let (_, x2, y2, hw2) = &s_[j];
                if rotd.contains_key(&i) && rotd.contains_key(&j) {
                    if (x - x2).hypot(y - y2) < 2.0 * hh + 0.5 {
                        dense.insert(i);
                        dense.insert(j);
                    }
                } else if (x - x2).abs() < hw + hw2 && (y - y2).abs() < 2.0 * hh {
                    dense.insert(i);
                    dense.insert(j);
                }
            }
        }
        let leader: std::collections::BTreeSet<usize> = if focus { dense.clone() } else { Default::default() };
        for i in dense.difference(&leader) {
            let r = self.ramp_of(&s_[*i].0);
            self.crowded.insert(r);
        }
        for (_, x, y, hw) in &s_ {
            pl.add([[x - hw - 1.0, y - hh - 1.0, x + hw + 1.0, y + hh + 1.0]], true);
        }
        for (name, x, y, rot, _) in &self.desig {
            g.push(tc(*x, *y, name, 16, "bold", "#000", Some(*rot)));
        }
        for (_, _, _, _, la, lo) in self.navaids() {
            let (x, y) = self.pl((la, lo));
            let (lx, hx, ly, hy) = ((MX0 + 10) as f64, (MX1 - 10) as f64, (MY0 + 10) as f64, (self.map_bottom - 10) as f64);
            if lx < x && x < hx && ly < y && y < hy {
                pl.add([[x - 7.0, y - 6.0, x + 7.0, y + 6.0]], true);
                g.push(format!(
                    "<g stroke=\"#000\" fill=\"none\"><polygon points=\"{},{} {},{} {},{} {},{} {},{} {},{}\"/><circle cx=\"{}\" cy=\"{}\" r=\"1.3\" fill=\"#000\"/></g>",
                    pyf(x - 6.0), pyf(y), pyf(x - 3.0), pyf(y - 5.0), pyf(x + 3.0), pyf(y - 5.0), pyf(x + 6.0), pyf(y), pyf(x + 3.0), pyf(y + 5.0), pyf(x - 3.0), pyf(y + 5.0), pyf(x), pyf(y)
                ));
            }
        }
        let twr = re(r"^kdp$|^rw_tower|tower_");
        let twp = av(&self.d, "buildings").iter().find(|b| twr.is_match(sv(b, "type")) && !sv(b, "type").contains("water")).map(|b| self.plv(b));
        if let Some(t) = twp {
            pl.add([[t.0 - 6.0, t.1 - 15.0, t.0 + 6.0, t.1 - 3.0]], true);
        }
        for (i, (n, x, y, hw)) in s_.iter().enumerate() {
            let r = self.ramp_of(n);
            let nm = sv(n, "name");
            if (self.detail.contains_key(&r) || self.insets.contains(&r)) && !focus {
                g.push(format!("<circle cx=\"{x:.1}\" cy=\"{y:.1}\" r=\"1.8\" fill=\"#333\"/>"));
            } else if leader.contains(&i) {
                g.push(format!("<circle cx=\"{x:.1}\" cy=\"{y:.1}\" r=\"1.6\" fill=\"#333\"/>"));
                let (w_, h_) = (2.0 * hw + 2.0, 2.0 * hh + 2.0);
                let mut cands: Vec<Cand<Pt>> = vec![];
                for rr in [9i64, 13, 18, 24, 31, 40] {
                    for k in 0..16 {
                        let a = (22.5 * k as f64).to_radians();
                        let rf = rr as f64;
                        let (cx, cy) = (x + a.cos() * (rf + w_ / 2.0 * a.cos().abs()), y + a.sin() * rf);
                        cands.push((vec![[cx - w_ / 2.0, cy - h_ / 2.0, cx + w_ / 2.0, cy + h_ / 2.0]], rf, (cx, cy)));
                    }
                }
                let Some(res) = pl.best(&cands) else {
                    self.crowded.insert(r);
                    continue;
                };
                g.push(
                    format!("<line x1=\"{x:.1}\" y1=\"{y:.1}\" x2=\"{:.1}\" y2=\"{:.1}\" stroke=\"#555\" stroke-width=\"0.5\"/>", res.0, res.1)
                        + &text(res.0, res.1 + fs * 0.35, nm, N::F(fs), "bold", "middle", "#000", None, HALO),
                );
            } else if let Some(rot) = rotd.get(&i) {
                g.push(text(*x, *y, nm, N::F(fs), "bold", "middle", "#000", Some(*rot), &format!("{HALO} dominant-baseline=\"central\"")));
            } else {
                g.push(text(*x, y + fs * 0.35, nm, N::F(fs), "bold", "middle", "#000", None, HALO));
            }
        }
        let place = |pl: &mut Placer, txt: &str, size_: f64, want: Pt, lines: f64| -> Option<Pt> {
            let maxd = 90.0;
            let (w_, h_) = (txt.chars().count() as f64 * size_ * 0.62, size_ * 1.15 * lines);
            let mut cands: Vec<Cand<Pt>> = vec![];
            for rr in [0.0, 10.0, 20.0, 32.0, 46.0, 62.0, maxd, maxd * 1.4, maxd * 1.8] {
                for k in 0..(if rr != 0.0 { 16 } else { 1 }) {
                    let a = (22.5 * k as f64).to_radians();
                    let (x_, y_) = (want.0 + rr * a.cos(), want.1 + rr * a.sin());
                    cands.push((vec![[x_ - w_ / 2.0, y_ - h_ / 2.0, x_ + w_ / 2.0, y_ + h_ / 2.0]], rr / 8.0, (x_, y_)));
                }
            }
            pl.best(&cands).or_else(|| pl.best_hard(&cands)).or_else(|| pl.least_bad(&cands))
        };
        let ramps = av(&self.d, "ramps").to_vec();
        for r in &ramps {
            let rn = sv(r, "name").to_string();
            if self.insets.contains(&rn) && !focus {
                continue;
            }
            let det = self.detail.get(&rn).copied();
            let want = self.plv(r);
            if ramps.len() == 1 && !(det.is_some() && !focus) {
                if self.deferred {
                    g.push(Self::par_seed(&rn, want));
                }
                continue;
            }
            if !((MX0 as f64) < want.0 && want.0 < MX1 as f64 && (MY0 as f64) < want.1 && want.1 < self.map_bottom as f64) {
                continue;
            }
            if let (Some(p), false) = (det, focus) {
                if let Some(res) = place(&mut pl, &rn, 9.5, (want.0, want.1 + 6.0), 2.2) {
                    g.push(self.par_auto(&rn, (res.0, res.1 - 6.0), tc(res.0, res.1 - 6.0, &rn, 9.5, "bold", "#000", None)) + &tc(res.0, res.1 + 7.0, &format!("see P{p}"), 8, "normal", "#000", None));
                }
            } else if let Some(res) = place(&mut pl, &rn, 9.5, want, 1.0) {
                g.push(self.par_auto(&rn, res, tc(res.0, res.1, &rn, 9.5, "bold", "#000", None)));
            }
        }
        if let Some(t) = twp {
            g.push(tc(t.0, t.1 - 9.0, "☆", 12, "normal", "#000", None));
            if let Some(res) = place(&mut pl, "TWR", 8.5, (t.0 - 22.0, t.1), 1.0) {
                g.push(tc(res.0, res.1, "TWR", 8.5, "normal", "#000", None));
            }
        }
        let na = self.north_arrow_spot(&pl);
        g.push(if self.deferred { crate::chart::north_arrow_tn(na.0, na.1) } else { self.north_arrow(na.0, na.1) });
        for r in self.insets.clone() {
            let sr: Vec<St> = s_.iter().filter(|q| self.ramp_of(&q.0) == r).cloned().collect();
            match self.inset(&r, &sr, &mut pl) {
                None => self.inset_failed = true,
                Some(ins) => g.extend(ins),
            }
        }
        let tail = g.split_off(2.min(g.len()));
        g.extend(self.frame_items.clone());
        g.extend(tail);
        g
    }

    fn inset(&self, ramp: &str, s_: &[St], pl: &mut Placer) -> Option<Vec<String>> {
        if s_.is_empty() {
            return None;
        }
        let (fs, hh) = (NUM_SIZE, NUM_SIZE * 0.36);
        let mut k = 2.0f64;
        for i in 0..s_.len() {
            let (n, x, y, _) = &s_[i];
            for (m, x2, y2, _) in &s_[i + 1..] {
                let hw_ = sv(n, "name").chars().count() as f64 * fs * 0.29;
                let hw2_ = sv(m, "name").chars().count() as f64 * fs * 0.29;
                let need = ((hw_ + hw2_ + 2.0) / (x - x2).abs().max(0.01)).min((2.0 * hh + 2.0) / (y - y2).abs().max(0.01));
                if need > k {
                    k = need;
                }
            }
        }
        let xs: Vec<f64> = s_.iter().map(|q| q.1).collect();
        let ys: Vec<f64> = s_.iter().map(|q| q.2).collect();
        let mn = |v: &[f64]| v.iter().copied().fold(f64::INFINITY, f64::min);
        let mx = |v: &[f64]| v.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let (x0, y0, x1, y1) = (mn(&xs) - 12.0, mn(&ys) - 12.0, mx(&xs) + 12.0, mx(&ys) + 12.0);
        let (cx_, cy_) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
        let mut res: Option<(i64, i64)> = None;
        let (mut w, mut h) = (0.0, 0.0);
        for f in INSET_ZOOM {
            let kk = (k * f).min(24.0);
            w = (x1 - x0) * kk + 30.0;
            h = (y1 - y0) * kk + 34.0;
            if w > (MX1 - MX0) as f64 * INSET_MAX_FRAC || h > (MY1 - MY0) as f64 * INSET_MAX_FRAC {
                continue;
            }
            let mut cands: Vec<Cand<(i64, i64)>> = vec![];
            let (ixe, iye) = ((MX1 as f64 - w - 8.0) as i64, (MY1 as f64 - h - 8.0) as i64);
            let mut ix = MX0 + 8;
            while ix < ixe {
                let mut iy = MY0 + 8;
                while iy < iye {
                    let (ixf, iyf) = (ix as f64, iy as f64);
                    cands.push((vec![[ixf - 3.0, iyf - 3.0, ixf + w + 3.0, iyf + h + 3.0]], (ixf + w / 2.0 - cx_).hypot(iyf + h / 2.0 - cy_) / 50.0, (ix, iy)));
                    iy += 10;
                }
                ix += 10;
            }
            res = pl.best(&cands);
            if res.is_some() {
                k = kk;
                break;
            }
        }
        let (ix, iy) = res?;
        let (ixf, iyf) = (ix as f64, iy as f64);
        let cid = format!("in{}", crc32(ramp.as_bytes()) % 100000);
        let (ox, oy) = (ixf + 15.0 - x0 * k, iyf + 24.0 - y0 * k);
        let mut o = vec![
            format!("<clipPath id=\"{cid}\"><rect x=\"{ix}\" y=\"{iy}\" width=\"{w:.1}\" height=\"{h:.1}\"/></clipPath>"),
            format!("<rect x=\"{x0:.1}\" y=\"{y0:.1}\" width=\"{:.1}\" height=\"{:.1}\" fill=\"none\" stroke=\"#000\" stroke-width=\"0.7\" stroke-dasharray=\"2,1.5\"/>", x1 - x0, y1 - y0),
            format!("<line x1=\"{:.1}\" y1=\"{:.1}\" x2=\"{:.1}\" y2=\"{:.1}\" stroke=\"#000\" stroke-width=\"0.5\" stroke-dasharray=\"2,1.5\"/>", (x0 + x1) / 2.0, (y0 + y1) / 2.0, ixf + w / 2.0, iyf + h / 2.0),
            format!("<g clip-path=\"url(#{cid})\"><rect x=\"{ix}\" y=\"{iy}\" width=\"{w:.1}\" height=\"{h:.1}\" fill=\"#fff\"/>"),
            format!("<g transform=\"translate({ox:.1} {oy:.1}) scale({k:.3})\">"),
        ];
        o.extend(self.base.iter().map(|b| b.replace("<polyline ", "<polyline vector-effect=\"non-scaling-stroke\" ").replace("<line ", "<line vector-effect=\"non-scaling-stroke\" ")));
        o.push("</g>".into());
        for (n, x, y, _) in s_ {
            o.push(text(x * k + ox, y * k + oy + fs * 0.35, sv(n, "name"), N::F(fs), "bold", "middle", "#000", None, HALO));
        }
        o.push("</g>".into());
        o.push(format!("<rect x=\"{ix}\" y=\"{iy}\" width=\"{w:.1}\" height=\"{h:.1}\" fill=\"none\" stroke=\"#000\" stroke-width=\"1\"/>"));
        let title = ta(ixf + 6.0, iyf + 14.0, ramp, 8.5, "bold", "start");
        o.push(self.par_auto(ramp, (ixf + 6.0 + ramp.chars().count() as f64 * 2.4, iyf + 11.0), title));
        pl.add([[ixf - 3.0, iyf - 3.0, ixf + w + 3.0, iyf + h + 3.0]], true);
        Some(o)
    }

    fn par_tables(&self) -> Vec<String> {
        let i = N::I;
        let mut t: Vec<String> = vec![];
        let y0 = self.map_bottom + 8;
        let y0f = y0 as f64;
        t.push(rect_box(i(30), i(y0), i(708), i(50)));
        for x in [330, 440, 530] {
            t.push(vline(i(x), i(y0), i(y0 + 50), N::F(0.6)));
        }
        let r = self.d.get("radio_mhz").cloned().unwrap_or(Value::Null);
        for (k, (h_, key)) in [("Tower VHF", "VHF_HI"), ("Tower UHF", "UHF"), ("VHF FM", "VHF_LOW")].iter().enumerate() {
            let cx_ = (80 + k as i64 * 100) as f64;
            let v = if truthy(r.get(*key)) { format!("{:.3}", fv(&r, key).unwrap()) } else { "—".into() };
            t.push(ta(cx_, y0f + 18.0, h_, 9, "normal", "middle") + &ta(cx_, y0f + 38.0, &v, 9, "normal", "middle"));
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
        if self.map_bottom != MY1 {
            return t;
        }
        let table_start = t.len();
        let stands = self.stands();
        let focus = !self.focus.is_empty();
        let mut rows: Vec<(String, String, String, String)> = vec![];
        for r in av(&self.d, "ramps") {
            let rn = sv(r, "name").to_string();
            let mine: Vec<&Value> = stands.iter().filter(|n| self.ramp_of(n) == rn).collect();
            if mine.is_empty() {
                continue;
            }
            let pick = |k: &[&str]| ranges(&mine.iter().filter(|n| k.contains(&stand_kind(sv(n, "type")))).map(|n| sv(n, "name").to_string()).collect::<Vec<_>>());
            let jet = pick(&["both", "jet"]);
            let heli = pick(&["both", "heli"]);
            let sh = match self.detail.get(&rn) {
                Some(p) => format!("P{p}"),
                None if !focus => format!("P{}", self.sheet.unwrap_or(0)),
                None => String::new(),
            };
            rows.push((rn, jet, heli, sh));
        }
        let y1 = 840i64;
        let (mut fs, mut lh, mut cells, mut nlines, mut h_) = (N::I(8), 12i64, vec![], vec![], 0i64);
        for (f, l, maxc) in [(N::I(8), 12i64, 52usize), (N::I(7), 10, 60), (N::F(6.5), 9, 66)] {
            cells = rows.iter().map(|(_, jet, heli, _)| vec![wrap(jet, maxc), wrap(heli, maxc)]).collect::<Vec<_>>();
            nlines = cells.iter().map(|c| c.iter().map(|x| x.len()).max().unwrap() as i64).collect::<Vec<_>>();
            h_ = 22 + l * nlines.iter().sum::<i64>() + 4;
            fs = f;
            lh = l;
            if y1 + h_ + 14 < 1000 {
                break;
            }
        }
        let cols = [(40.0, "RAMP"), (170.0, "AIRCRAFT"), (440.0, "HELICOPTER")];
        t.push(rect_box(i(30), i(y1), i(708), i(h_)));
        for (x, hd) in cols {
            t.push(ta(x, (y1 + 15) as f64, hd, 7.5, "bold", "start"));
        }
        let det = !self.detail.is_empty();
        if det {
            t.push(ta(726.0, (y1 + 15) as f64, "SHEET", 7.5, "bold", "end"));
        }
        for c in [160, 430] {
            t.push(vline(i(c), i(y1), i(y1 + h_), N::F(0.6)));
        }
        let mut yy = y1 + 30;
        for (((nm, _, _, sh), cl), nl) in rows.iter().zip(cells.iter()).zip(nlines.iter()) {
            t.push(text(40.0, yy as f64, nm, fs, "normal", "start", "#000", None, ""));
            for ((x, _), lines) in cols[1..].iter().zip(cl.iter()) {
                for (li, line) in lines.iter().enumerate() {
                    t.push(text(*x, (yy + li as i64 * lh) as f64, line, fs, "normal", "start", "#000", None, ""));
                }
            }
            if det {
                t.push(text(726.0, yy as f64, sh, fs, "normal", "end", "#000", None, ""));
            }
            if *nl > 1 {
                let yl = (yy + (nl - 1) * lh + 4) as f64;
                t.push(format!("<line x1=\"30\" y1=\"{yl:.1}\" x2=\"738\" y2=\"{yl:.1}\" stroke=\"#ccc\" stroke-width=\"0.4\"/>"));
            }
            yy += nl * lh;
        }
        if y1 + h_ + 14 < 985 {
            t.push(text(
                30.0,
                (y1 + h_ + 14) as f64,
                "Stand numbers as shown in DCS. Ramp names from the direction of the stands seen from the aerodrome centre.",
                N::F(7.5),
                "normal",
                "start",
                "#444",
                None,
                "",
            ));
        }
        if self.deferred {
            t.insert(table_start, "<!--PAR-AUTO-->".into());
            t.push("<!--/PAR-AUTO-->".into());
        }
        t
    }

    fn par_seed(name: &str, (x, y): Pt) -> String {
        let data = serde_json::to_string(&(name, x, y)).unwrap_or_default().replace("--", "\\u002d\\u002d");
        format!("<!--PAR-SEED:{data}-->")
    }

    fn par_auto(&self, name: &str, point: Pt, svg: String) -> String {
        if self.deferred {
            format!("{}<!--PAR-AUTO-->{svg}<!--/PAR-AUTO-->", Self::par_seed(name, point))
        } else {
            svg
        }
    }

    pub fn par_page(&mut self) -> String {
        let mut g = self.park();
        if self.deferred {
            // Chart projection is affine in geographic coordinates. Keep control points
            // in the cached base sheet so manual labels can be composed without rerendering.
            let (a, b) = self.inv(0.0, 0.0);
            let (c, d) = self.inv(100.0, 0.0);
            let (e, f) = self.inv(0.0, 100.0);
            g.push(format!("<!--PAR-GRID:{a},{b},{c},{d},{e},{f}--><!--PAR-LABELS-->"));
            if self.map_bottom != MY1 {
                g.push(format!("<!--PAR-BOTTOM:{}-->", self.map_bottom));
            }
            let layout = [&self.d["nodes"], &self.d["network"], &self.d["runway_geometry"]];
            let stamp = crc32(&serde_json::to_vec(&layout).unwrap_or_default());
            g.push(format!("<!--PAR-LAYOUT:{stamp:08x}-->"));
        }
        let tb = self.par_tables();
        self.page_frame("AIRCRAFT PARKING POSITIONS", &g, &tb, false)
    }

    pub(crate) fn par_page_without_table(&mut self) -> Option<String> {
        // Inset headings are anchored in the overview projection. Preserve that
        // projection so existing manual labels still align with their insets.
        if !self.insets.is_empty() {
            return None;
        }
        self.map_bottom = 932; // The info row ends at 990, before the footer.
        let svg = self.par_page();
        self.map_bottom = MY1;
        Some(svg)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn par_without_table_uses_taller_frame_and_keeps_stand_numbers() {
        let a = (45.0, 12.0);
        let b = (45.02, 12.001);
        let d = json!({
            "center": {"lat": 45.01, "lon": 12.0},
            "network": [{"ll": [a, b]}],
            "nodes": [{"lat": a.0, "lon": a.1, "type": "stand", "name": "42"}]
        });
        let mut chart = Chart::new_par("Test", d, &json!({}), None, false, 2);
        chart.deferred = true;
        let regular = chart.par_page();
        let scale = chart.s;
        let expanded = chart.par_page_without_table().unwrap();
        assert!(regular.contains(">HELICOPTER</text>"));
        assert!(!expanded.contains(">HELICOPTER</text>"));
        assert!(expanded.contains("<!--PAR-BOTTOM:932-->"));
        assert!(expanded.contains(">Tower VHF</text>"));
        assert!(expanded.contains(">42</text>"));
        assert!(chart.s > scale);
        let mid = (chart.pl(a).1 + chart.pl(b).1) / 2.0;
        assert!((mid - (MY0 + 932) as f64 / 2.0).abs() < 0.01);
        assert_eq!(chart.par_page(), regular);
    }
}

/// all PAR sheets of an airfield: overview, plus insets or detail sheets for crowded ramps
pub fn sheets(af: &str, d: &Value, preset: &Value, charted: Option<&[String]>, numbered: bool, first_page: u32) -> Vec<Chart> {
    let mk = || Chart::new_par(af, d.clone(), preset, charted, numbered, first_page);
    let mut ov = mk();
    if ov.stands().is_empty() {
        return vec![];
    }
    ov.par_page();
    if ov.crowded.is_empty() {
        return vec![mk()];
    }
    let crowded: Vec<String> = ov.crowded.iter().cloned().collect();
    if crowded.len() <= INSET_MAX {
        let mut ins = mk();
        ins.insets = crowded.clone();
        ins.par_page();
        if !ins.inset_failed {
            let mut c = mk();
            c.insets = crowded;
            return vec![c];
        }
    }
    let st = ov.stands();
    let mut pts: IndexMap<String, Vec<Pt>> = IndexMap::new();
    for r in av(&ov.d, "ramps") {
        let rn = sv(r, "name").to_string();
        if ov.crowded.contains(&rn) {
            let v: Vec<Pt> = st.iter().filter(|n| ov.ramp_of(n) == rn).map(|n| ov.m((fv(n, "lat").unwrap(), fv(n, "lon").unwrap()))).collect();
            pts.insert(rn, v);
        }
    }
    let mut names: Vec<String> = pts.keys().cloned().collect();
    names.sort_by_key(|r| std::cmp::Reverse(pts[r].len()));
    let scale = |group: &[String]| -> f64 {
        let p: Vec<Pt> = group.iter().flat_map(|k| pts[k].iter().copied()).collect();
        let w = p.iter().map(|q| q.0).fold(f64::NEG_INFINITY, f64::max) - p.iter().map(|q| q.0).fold(f64::INFINITY, f64::min) + 120.0;
        let h = p.iter().map(|q| q.1).fold(f64::NEG_INFINITY, f64::max) - p.iter().map(|q| q.1).fold(f64::INFINITY, f64::min) + 120.0;
        ((MX1 - MX0 - 120) as f64 / w).min((MY1 - MY0 - 120) as f64 / h).min(MAX_ZOOM_S)
    };
    let mut groups = vec![names.clone()];
    if names.len() > 1 && scale(&names) < (1000.0 / 0.2646) / 8000.0 {
        let mut best: Option<(f64, Vec<String>, Vec<String>)> = None;
        for mask in 1u64..(1u64 << (names.len() - 1)) {
            let a: Vec<String> = names.iter().enumerate().filter(|(k, _)| mask >> k & 1 == 1).map(|x| x.1.clone()).collect();
            let b: Vec<String> = names.iter().enumerate().filter(|(k, _)| mask >> k & 1 == 0).map(|x| x.1.clone()).collect();
            let sc = scale(&a).min(scale(&b));
            if best.as_ref().map_or(true, |x| sc > x.0) {
                best = Some((sc, a, b));
            }
        }
        let b = best.unwrap();
        groups = vec![b.1, b.2];
    }
    let mut detail: IndexMap<String, u32> = IndexMap::new();
    for (k, g) in groups.iter().enumerate() {
        for r in g {
            detail.insert(r.clone(), first_page + 1 + k as u32);
        }
    }
    let mut c = mk();
    c.detail = detail.clone();
    let mut out = vec![c];
    for (k, g) in groups.iter().enumerate() {
        let mut c = Chart::new_par(af, d.clone(), preset, charted, numbered, first_page + 1 + k as u32);
        c.focus = g.clone();
        c.detail = detail.clone();
        out.push(c);
    }
    out
}
