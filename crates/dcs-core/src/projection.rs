//! DCS map grid <-> WGS84 lat/lon. Port of `extract/projection.py`:
//! DCS uses a transverse mercator grid per map, x (north) = s*N + x0, z (east) = s*E + z0,
//! fitted on all beacons of `beacons.lua`.
//! Powers use `powf` (C `pow`) like Python's `**`, so that lat/lon match Python to the last bit.

use serde::Serialize;

pub fn tm(lat: f64, lon: f64, lon0: f64) -> (f64, f64) {
    let a = 6378137.0;
    let f = 1.0 / 298.257223563;
    let e2: f64 = f * (2.0 - f);
    let ep2 = e2 / (1.0 - e2);
    let p = lat.to_radians();
    let l = (lon - lon0).to_radians();
    let n = a / (1.0 - e2 * p.sin().powf(2.0)).sqrt();
    let t = p.tan().powf(2.0);
    let c = ep2 * p.cos().powf(2.0);
    let aa = p.cos() * l;
    let m = a
        * ((1.0 - e2 / 4.0 - 3.0 * e2.powf(2.0) / 64.0 - 5.0 * e2.powf(3.0) / 256.0) * p
            - (3.0 * e2 / 8.0 + 3.0 * e2.powf(2.0) / 32.0 + 45.0 * e2.powf(3.0) / 1024.0) * (2.0 * p).sin()
            + (15.0 * e2.powf(2.0) / 256.0 + 45.0 * e2.powf(3.0) / 1024.0) * (4.0 * p).sin()
            - (35.0 * e2.powf(3.0) / 3072.0) * (6.0 * p).sin());
    let e = n * (aa + (1.0 - t + c) * aa.powf(3.0) / 6.0 + (5.0 - 18.0 * t + t * t + 72.0 * c - 58.0 * ep2) * aa.powf(5.0) / 120.0);
    let nn = m
        + n * p.tan()
            * (aa * aa / 2.0
                + (5.0 - t + 9.0 * c + 4.0 * c * c) * aa.powf(4.0) / 24.0
                + (61.0 - 58.0 * t + t * t + 600.0 * c - 330.0 * ep2) * aa.powf(6.0) / 720.0);
    (e, nn)
}

#[derive(Clone, Debug, Serialize)]
pub struct Projection {
    pub lon0: f64,
    pub scale: f64,
    pub mn: f64,
    pub me: f64,
    pub mx: f64,
    pub mz: f64,
    pub lat_c: f64,
    pub error_m: f64,
}

/// (x, z, lat, lon) of every beacon in beacons.lua
pub fn beacon_samples(terrain: &str) -> Vec<(f64, f64, f64, f64)> {
    let txt = std::fs::read(std::path::Path::new(terrain).join("beacons.lua")).unwrap_or_default();
    let txt = String::from_utf8_lossy(&txt);
    let re = regex::Regex::new(
        r"(?s)position\s*=\s*\{\s*([-\d.]+),\s*[-\d.]+,\s*([-\d.]+).*?latitude\s*=\s*([-\d.]+),\s*longitude\s*=\s*([-\d.]+)",
    )
    .unwrap();
    re.captures_iter(&txt)
        .filter_map(|c| {
            Some((c[1].parse().ok()?, c[2].parse().ok()?, c[3].parse().ok()?, c[4].parse().ok()?))
        })
        .collect()
}

impl Projection {
    pub fn fit(samples: &[(f64, f64, f64, f64)]) -> Option<Projection> {
        if samples.len() < 3 {
            return None;
        }
        let fit = |lon0: f64| {
            let p: Vec<((f64, f64), f64, f64)> = samples.iter().map(|&(x, z, la, lo)| (tm(la, lo, lon0), x, z)).collect();
            let n = p.len() as f64;
            let mn = crate::pysum(p.iter().map(|q| q.0 .1)) / n;
            let me = crate::pysum(p.iter().map(|q| q.0 .0)) / n;
            let mx = crate::pysum(p.iter().map(|q| q.1)) / n;
            let mz = crate::pysum(p.iter().map(|q| q.2)) / n;
            let sc = crate::pysum(p.iter().map(|q| (q.0 .1 - mn) * (q.1 - mx) + (q.0 .0 - me) * (q.2 - mz)))
                / crate::pysum(p.iter().map(|q| (q.0 .1 - mn).powf(2.0) + (q.0 .0 - me).powf(2.0)));
            let mut r: Vec<f64> = p
                .iter()
                .map(|q| (sc * (q.0 .1 - mn) + mx - q.1).hypot(sc * (q.0 .0 - me) + mz - q.2))
                .collect();
            r.sort_by(|a, b| a.partial_cmp(b).unwrap());
            (r, (lon0, sc, mn, me, mx, mz))
        };
        let med = |l: f64| {
            let r = fit(l).0;
            r[samples.len() / 2]
        };
        let pick = |c: Vec<f64>| c.into_iter().min_by(|a, b| med(*a).partial_cmp(&med(*b)).unwrap()).unwrap();
        let mut lo = pick((-60..=60).map(|k| (k * 3) as f64).collect());
        for st in [1.0, 0.1, 0.01, 0.001] {
            lo = pick((-15..=15).map(|k| lo + k as f64 * st).collect());
        }
        let (r, (lon0, sc, mn, me, mx, mz)) = fit(lo);
        let lat_c = crate::pysum(samples.iter().map(|q| q.2)) / samples.len() as f64;
        Some(Projection { lon0, scale: sc, mn, me, mx, mz, lat_c, error_m: r[(r.len() as f64 * 0.95) as usize] })
    }

    pub fn from_ll(&self, lat: f64, lon: f64) -> (f64, f64) {
        let (e, n) = tm(lat, lon, self.lon0);
        (self.scale * (n - self.mn) + self.mx, self.scale * (e - self.me) + self.mz)
    }

    pub fn to_ll(&self, x: f64, z: f64) -> (f64, f64) {
        let n_ = (x - self.mx) / self.scale + self.mn;
        let e_ = (z - self.mz) / self.scale + self.me;
        let (mut la, mut lo) = (self.lat_c, self.lon0);
        for _ in 0..6 {
            let d = 1e-5;
            let (e0, n0) = tm(la, lo, self.lon0);
            let (e1, n1) = tm(la + d, lo, self.lon0);
            let (e2, n2) = tm(la, lo + d, self.lon0);
            let (a11, a12, a21, a22) = ((e1 - e0) / d, (e2 - e0) / d, (n1 - n0) / d, (n2 - n0) / d);
            let det = a11 * a22 - a12 * a21;
            let (de, dn) = (e_ - e0, n_ - n0);
            la += (a22 * de - a12 * dn) / det;
            lo += (-a21 * de + a11 * dn) / det;
        }
        (la, lo)
    }
}
