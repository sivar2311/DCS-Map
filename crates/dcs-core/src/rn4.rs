//! Road and rail network of `roads/<Map>.rn4` (landscape4::lRoadNetwork), read-only, geometry only.
//! Layout established on GermanyColdWar (2026-11-22):
//!   header      u32 2, u32 0x30, u64 file length, 16 bytes, str class name, u32 version (5),
//!               u32 n + n x str edge type names, then a half-edge table (u32 count, 32-byte records)
//!   edge        ... u32 0, u32 0x00063F80, u8 0, u8 0, u8 class (2 road, 1 rail), u8 edge type index,
//!               u32 node a, u32 node b, u32 0, u32 n, n x f64[3] points (x, height, z), u32 n,
//!               n x f64[3] tangents, then variable data (not needed here)
//! The edges are found by their marker and checked by the repeated point count; records with other
//! headers (a few hundred) are skipped.

use memmap2::Mmap;
use std::collections::HashMap;
use std::fs::File;

const MARKER: [u8; 8] = [0, 0, 0, 0, 0x80, 0x3F, 0x06, 0x00];
pub const CELL: f64 = 2000.0;

pub struct Road {
    /// index into `Network::types`
    pub kind: u8,
    /// 2 road, 1 rail
    pub class: u8,
    /// Node identifiers at the first and last geometry point.
    pub nodes: [u32; 2],
    /// (x north, z east)
    pub pts: Vec<(f64, f64)>,
    pub minx: f64,
    pub minz: f64,
    pub maxx: f64,
    pub maxz: f64,
}

#[derive(Default)]
pub struct Network {
    pub types: Vec<String>,
    pub roads: Vec<Road>,
    grid: HashMap<(i64, i64), Vec<u32>>,
}

fn u32le(m: &[u8], p: usize) -> u32 {
    u32::from_le_bytes(m[p..p + 4].try_into().unwrap())
}
fn f64le(m: &[u8], p: usize) -> f64 {
    f64::from_le_bytes(m[p..p + 8].try_into().unwrap())
}

fn types(m: &[u8]) -> Option<Vec<String>> {
    let mut o = memchr::memmem::find(&m[..4096.min(m.len())], b"lRoadNetwork")? + 12 + 4;
    let n = u32le(m, o) as usize;
    o += 4;
    let mut t = Vec::with_capacity(n);
    for _ in 0..n.min(256) {
        let k = u32le(m, o) as usize;
        t.push(String::from_utf8_lossy(m.get(o + 4..o + 4 + k)?).to_string());
        o += 4 + k;
    }
    Some(t)
}

pub fn read(path: &std::path::Path) -> std::io::Result<Network> {
    let f = File::open(path)?;
    let m = unsafe { Mmap::map(&f)? };
    let types = types(&m).unwrap_or_default();
    let mut net = Network { types, ..Default::default() };
    let finder = memchr::memmem::Finder::new(&MARKER);
    let mut from = 0usize;
    while let Some(i) = finder.find(&m[from..]) {
        let p = from + i;
        from = p + 1;
        let h = p + 8;
        if h + 20 > m.len() || m[h] != 0 || m[h + 1] != 0 || u32le(&m, h + 12) != 0 {
            continue;
        }
        let (class, kind) = (m[h + 2], m[h + 3]);
        let n = u32le(&m, h + 16) as usize;
        let q = h + 20;
        if !(2..=100_000).contains(&n) || q + 24 * n + 4 > m.len() || u32le(&m, q + 24 * n) as usize != n {
            continue;
        }
        let mut r = Road { kind, class, nodes: [u32le(&m, h + 4), u32le(&m, h + 8)],
            pts: Vec::with_capacity(n), minx: f64::MAX, minz: f64::MAX, maxx: f64::MIN, maxz: f64::MIN };
        let mut ok = true;
        for j in 0..n {
            let (x, z) = (f64le(&m, q + 24 * j), f64le(&m, q + 24 * j + 16));
            if !(x.abs() < 5e6 && z.abs() < 5e6) {
                ok = false;
                break;
            }
            r.minx = r.minx.min(x);
            r.minz = r.minz.min(z);
            r.maxx = r.maxx.max(x);
            r.maxz = r.maxz.max(z);
            r.pts.push((x, z));
        }
        if !ok {
            continue;
        }
        from = q + 24 * n;
        let idx = net.roads.len() as u32;
        let (gx0, gz0, gx1, gz1) =
            ((r.minx / CELL).floor() as i64, (r.minz / CELL).floor() as i64, (r.maxx / CELL).floor() as i64, (r.maxz / CELL).floor() as i64);
        for gx in gx0..=gx1 {
            for gz in gz0..=gz1 {
                net.grid.entry((gx, gz)).or_default().push(idx);
            }
        }
        net.roads.push(r);
    }
    Ok(net)
}

impl Network {
    pub fn type_name(&self, r: &Road) -> &str {
        self.types.get(r.kind as usize).map(|s| s.as_str()).unwrap_or("")
    }

    /// indices of the roads whose box touches the query box
    pub fn query(&self, minx: f64, minz: f64, maxx: f64, maxz: f64) -> Vec<usize> {
        let mut out = Vec::new();
        for gx in (minx / CELL).floor() as i64..=(maxx / CELL).floor() as i64 {
            for gz in (minz / CELL).floor() as i64..=(maxz / CELL).floor() as i64 {
                if let Some(v) = self.grid.get(&(gx, gz)) {
                    out.extend(v.iter().map(|&i| i as usize));
                }
            }
        }
        out.sort_unstable();
        out.dedup();
        out.retain(|&i| {
            let r = &self.roads[i];
            r.maxx >= minx && r.minx <= maxx && r.maxz >= minz && r.minz <= maxz
        });
        out
    }
}
