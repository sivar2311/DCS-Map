//! Magnetic declination (variation) exactly as DCS computes it: spherical harmonic synthesis of the IGRF model
//! that DCS ships in <DCS>/Data/MagVar/COF_IGRF/IGRF12.COF (geomag70 format, read-only).
//! Port of `extract/magvar.py` (checked against the official DCS Caucasus charts: Senaki 2010 -> 6.1 deg E).
//! Powers use `powf` like Python's `**` (C `pow`), loops run in the same order, so the sums match.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

type Coef = HashMap<(i32, i32), f64>;

#[derive(Clone, Debug)]
pub struct Model {
    pub epoch: f64,
    g: Coef,
    h: Coef,
    gd: Coef,
    hd: Coef,
}

/// IGRF coefficient file of the DCS installation the terrain folder belongs to (Mods/terrains/<Map>)
pub fn cof_path(terrain: &Path) -> Option<PathBuf> {
    let mut d = std::path::absolute(terrain).ok()?;
    for _ in 0..5 {
        let p = d.join("Data").join("MagVar").join("COF_IGRF").join("IGRF12.COF");
        if p.exists() {
            return Some(p);
        }
        d = d.parent()?.to_path_buf();
    }
    None
}

pub fn load(path: &Path) -> Option<Vec<Model>> {
    let txt = std::fs::read_to_string(path).ok()?;
    let mut models: Vec<Model> = Vec::new();
    for line in txt.lines() {
        let p: Vec<&str> = line.split_whitespace().collect();
        if p.is_empty() {
            continue;
        }
        if p.len() > 4 && p[1].contains('.') && !p[0].chars().all(|c| c.is_ascii_digit()) {
            models.push(Model { epoch: p[1].parse().ok()?, g: Coef::new(), h: Coef::new(), gd: Coef::new(), hd: Coef::new() });
        } else {
            let cur = models.last_mut()?;
            let (n, m): (i32, i32) = (p[0].parse().ok()?, p[1].parse().ok()?);
            cur.g.insert((n, m), p[2].parse().ok()?);
            cur.h.insert((n, m), p[3].parse().ok()?);
            cur.gd.insert((n, m), p[4].parse().ok()?);
            cur.hd.insert((n, m), p[5].parse().ok()?);
        }
    }
    Some(models)
}

fn coeffs(models: &[Model], year: f64) -> Option<(Coef, Coef, i32)> {
    let i = models.iter().enumerate().filter(|(_, mo)| mo.epoch <= year).map(|(k, _)| k).max()?;
    let a = &models[i];
    let (g, h): (Coef, Coef) = if i + 1 < models.len() {
        let b = &models[i + 1];
        let f = (year - a.epoch) / (b.epoch - a.epoch);
        let mut keys: Vec<(i32, i32)> = a.g.keys().chain(b.g.keys()).copied().collect();
        keys.sort();
        keys.dedup();
        let get = |c: &Coef, k: &(i32, i32)| c.get(k).copied().unwrap_or(0.0);
        let g = keys.iter().map(|k| (*k, get(&a.g, k) + f * (get(&b.g, k) - get(&a.g, k)))).collect();
        let h = keys.iter().map(|k| (*k, get(&a.h, k) + f * (get(&b.h, k) - get(&a.h, k)))).collect();
        (g, h)
    } else {
        let dt = year - a.epoch;
        let g = a.g.iter().map(|(k, v)| (*k, v + dt * a.gd.get(k).copied().unwrap_or(0.0))).collect();
        let h = a.h.iter().map(|(k, v)| (*k, v + dt * a.hd.get(k).copied().unwrap_or(0.0))).collect();
        (g, h)
    };
    let nmax = g.keys().map(|k: &(i32, i32)| k.0).max()?;
    Some((g, h, nmax))
}

/// declination in degrees, east positive
pub fn declination(lat: f64, lon: f64, year: f64, models: &[Model], alt_km: f64) -> Option<f64> {
    let (g, h, nn) = coeffs(models, year)?;
    // geodetic -> geocentric (WGS84)
    let (a, b) = (6378.137f64, 6356.7523142f64);
    let (lt, ln) = (lat.to_radians(), lon.to_radians());
    let (c2, s2) = (lt.cos().powf(2.0), lt.sin().powf(2.0));
    let rho = (a * a * c2 + b * b * s2).sqrt();
    let r = (alt_km.powf(2.0) + 2.0 * alt_km * rho + (a.powf(4.0) * c2 + b.powf(4.0) * s2) / rho.powf(2.0)).sqrt();
    let cd = (alt_km + rho) / r;
    let sd = (a * a - b * b) / rho * lt.cos() * lt.sin() / r;
    let slat_gc = lt.sin() * cd - lt.cos() * sd;
    let theta = slat_gc.clamp(-1.0, 1.0).acos(); // geocentric colatitude
    let (ct, st) = (theta.cos(), theta.sin());
    // Schmidt semi-normalised associated Legendre functions and derivatives
    let mut p: HashMap<(i32, i32), f64> = HashMap::from([((0, 0), 1.0)]);
    let mut dp: HashMap<(i32, i32), f64> = HashMap::from([((0, 0), 0.0)]);
    for n in 1..=nn {
        for m in 0..=n {
            if n == m {
                let k = if n > 1 { (1.0 - 1.0 / (2.0 * n as f64)).sqrt() } else { 1.0 };
                let (p1, dp1) = (p[&(n - 1, m - 1)], dp[&(n - 1, m - 1)]);
                p.insert((n, m), k * st * p1);
                dp.insert((n, m), k * (st * dp1 + ct * p1));
            } else {
                let (nf, mf) = (n as f64, m as f64);
                let a_ = (2.0 * nf - 1.0) / (nf * nf - mf * mf).sqrt();
                let b_ = if n > 1 { (((nf - 1.0).powf(2.0) - mf * mf) / (nf * nf - mf * mf)).sqrt() } else { 0.0 };
                let p2 = p.get(&(n - 2, m)).copied().unwrap_or(0.0);
                let dp2 = dp.get(&(n - 2, m)).copied().unwrap_or(0.0);
                let (p1, dp1) = (p[&(n - 1, m)], dp[&(n - 1, m)]);
                p.insert((n, m), a_ * ct * p1 - b_ * p2);
                dp.insert((n, m), a_ * (ct * dp1 - st * p1) - b_ * dp2);
            }
        }
    }
    let (mut bt, mut bp) = (0.0f64, 0.0f64);
    let a_ref = 6371.2f64;
    for n in 1..=nn {
        let f = (a_ref / r).powf((n + 2) as f64);
        for m in 0..=n {
            let gg = g.get(&(n, m)).copied().unwrap_or(0.0);
            let hh = h.get(&(n, m)).copied().unwrap_or(0.0);
            let (cm, sm) = ((m as f64 * ln).cos(), (m as f64 * ln).sin());
            bt += -f * (gg * cm + hh * sm) * dp[&(n, m)];
            bp += f * m as f64 * (gg * sm - hh * cm) * p[&(n, m)] / if st != 0.0 { st } else { 1e-12 };
        }
    }
    let (x, y) = (-bt, bp); // north, east (geocentric; the rotation does not change D)
    Some(y.atan2(x).to_degrees())
}

/// '1999-06-01' -> 1999.41
pub fn decimal_year(date: &str) -> Option<f64> {
    let v: Vec<f64> = date.split('-').map(|s| s.trim().parse::<f64>()).collect::<Result<_, _>>().ok()?;
    let (y, m, d) = (*v.first()?, *v.get(1)?, *v.get(2)?);
    Some(y + ((m - 1.0) * 30.44 + d - 1.0) / 365.25)
}
