//! Placer: greedy label placement without overlaps (port of render/common/placer.py).
//! Hard boxes must not be hit, soft boxes only cost. Candidates: (boxes, extra cost, payload).

use crate::svg::{MX0, MX1, MY0, MY1};
use std::collections::HashMap;

pub type Bx = [f64; 4];
pub type Cand<T> = (Vec<Bx>, f64, T);

/// boxes with a grid index (same counts as a linear scan)
#[derive(Default, Clone)]
pub struct BoxList {
    pub v: Vec<Bx>,
    grid: HashMap<(i64, i64), Vec<usize>>,
    big: Vec<usize>,
    n: usize,
}

const CELL: f64 = 32.0;

#[inline]
fn ov(b: &Bx, c: &Bx) -> bool {
    b[0] < c[2] && c[0] < b[2] && b[1] < c[3] && c[1] < b[3]
}

impl BoxList {
    pub fn extend(&mut self, b: impl IntoIterator<Item = Bx>) {
        self.v.extend(b);
    }
    fn sync(&mut self) {
        for i in self.n..self.v.len() {
            let c = self.v[i];
            let (gx0, gy0, gx1, gy1) =
                ((c[0] / CELL).floor() as i64, (c[1] / CELL).floor() as i64, (c[2] / CELL).floor() as i64, (c[3] / CELL).floor() as i64);
            if (gx1 - gx0 + 1) * (gy1 - gy0 + 1) > 64 {
                self.big.push(i);
                continue;
            }
            for gx in gx0..=gx1 {
                for gy in gy0..=gy1 {
                    self.grid.entry((gx, gy)).or_default().push(i);
                }
            }
        }
        self.n = self.v.len();
    }
    pub fn hits(&mut self, b: &Bx) -> usize {
        self.sync();
        let (gx0, gy0, gx1, gy1) = ((b[0] / CELL).floor() as i64, (b[1] / CELL).floor() as i64, (b[2] / CELL).floor() as i64, (b[3] / CELL).floor() as i64);
        let mut seen: Vec<usize> = self.big.clone();
        for gx in gx0..=gx1 {
            for gy in gy0..=gy1 {
                if let Some(v) = self.grid.get(&(gx, gy)) {
                    seen.extend_from_slice(v);
                }
            }
        }
        seen.sort_unstable();
        seen.dedup();
        seen.iter().filter(|&&i| ov(b, &self.v[i])).count()
    }
}

pub fn hit_list(b: &Bx, l: &[Bx]) -> usize {
    l.iter().filter(|c| ov(b, c)).count()
}

pub struct Placer {
    pub hard: BoxList,
    pub soft: BoxList,
    pub f: Bx,
}

impl Default for Placer {
    fn default() -> Self {
        Placer { hard: BoxList::default(), soft: BoxList::default(), f: [MX0 as f64, MY0 as f64, MX1 as f64, MY1 as f64] }
    }
}

pub fn seg(p: (f64, f64), q: (f64, f64), r: f64, step: f64) -> Vec<Bx> {
    let l = (q.0 - p.0).hypot(q.1 - p.1);
    let n = ((l / step) as i64).max(1);
    (0..=n)
        .map(|i| {
            let (x, y) = (p.0 + (q.0 - p.0) * i as f64 / n as f64, p.1 + (q.1 - p.1) * i as f64 / n as f64);
            [x - r, y - r, x + r, y + r]
        })
        .collect()
}

pub fn text_boxes(x: f64, y: f64, w: f64, h: f64, rot: f64) -> Vec<Bx> {
    let a = rot.to_radians();
    let u = (a.cos(), a.sin());
    seg((x - u.0 * w / 2.0, y - u.1 * w / 2.0), (x + u.0 * w / 2.0, y + u.1 * w / 2.0), h / 2.0, (h / 2.0).max(2.0))
}

impl Placer {
    pub fn add(&mut self, b: impl IntoIterator<Item = Bx>, hard: bool) {
        if hard {
            self.hard.extend(b)
        } else {
            self.soft.extend(b)
        }
    }
    fn out(&self, b: &Bx) -> bool {
        b[0] < self.f[0] + 2.0 || b[1] < self.f[1] + 2.0 || b[2] > self.f[2] - 2.0 || b[3] > self.f[3] - 2.0
    }
    pub fn cost(&mut self, boxes: &[Bx]) -> Option<usize> {
        for b in boxes {
            if self.out(b) || self.hard.hits(b) > 0 {
                return None;
            }
        }
        Some(boxes.iter().map(|b| self.soft.hits(b)).sum())
    }
    fn take<T: Clone>(&mut self, best: Option<(f64, usize)>, cands: &[Cand<T>]) -> Option<T> {
        let (_, i) = best?;
        self.add(cands[i].0.iter().copied(), true);
        Some(cands[i].2.clone())
    }
    pub fn best<T: Clone>(&mut self, cands: &[Cand<T>]) -> Option<T> {
        let mut best: Option<(f64, usize)> = None;
        for (i, (b, e, _)) in cands.iter().enumerate() {
            if let Some(c) = self.cost(b) {
                let s = c as f64 + e;
                if best.map_or(true, |x| s < x.0) {
                    best = Some((s, i));
                }
            }
        }
        self.take(best, cands)
    }
    pub fn best_hard<T: Clone>(&mut self, cands: &[Cand<T>]) -> Option<T> {
        let mut best: Option<(f64, usize)> = None;
        for (i, (b, e, _)) in cands.iter().enumerate() {
            let mut ok = true;
            for x in b {
                if self.out(x) || self.hard.hits(x) > 0 {
                    ok = false;
                    break;
                }
            }
            if ok && best.map_or(true, |x| *e < x.0) {
                best = Some((*e, i));
            }
        }
        self.take(best, cands)
    }
    pub fn least_bad<T: Clone>(&mut self, cands: &[Cand<T>]) -> Option<T> {
        let mut best: Option<(f64, usize)> = None;
        for (i, (b, e, _)) in cands.iter().enumerate() {
            if b.iter().any(|x| self.out(x)) {
                continue;
            }
            let h: usize = b.iter().map(|x| self.hard.hits(x)).sum();
            let s: usize = b.iter().map(|x| self.soft.hits(x)).sum();
            let sc = (h * 20 + s) as f64 + e;
            if best.map_or(true, |x| sc < x.0) {
                best = Some((sc, i));
            }
        }
        self.take(best, cands)
    }
}
