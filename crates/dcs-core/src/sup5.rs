//! Read-only reader for the Mission Editor vector map (`map/<Map>.sup5`, landscape5::sup5File).
//! Port of `extract/map_sup5.py` (see AGENTS.md, "DCS file formats"):
//! block = f32[16] matrix (row 3 = translation), f32[6] bbox, field descriptors (P f32x3, TRI u32x3 or LINELIST u32x2),
//! then the properties 'Map4.0' <category> colorIndex <n> shaderDefine; one matrix block can hold several meshes.
//! Geometry is sorted into viewer layers and indexed on a coarse grid for tile queries.

use crate::surface::{descriptors_all, matrices};
use memmap2::Mmap;
use std::collections::HashMap;
use std::fs::File;

/// layers fed by the sup5 categories (drawing order bottom to top)
pub const LAYERS: [&str; 8] = ["roads", "rail", "water", "towns", "borders", "power", "mgrs", "lines"];

/// layer of a sup5 category (names differ per map)
pub fn layer_of(cat: &str) -> Option<&'static str> {
    Some(match cat {
        "Road" => "roads",
        "Rail" | "Railway" => "rail",
        "River" | "Lake" => "water",
        "Undef" => "borders",
        "MGRS" => "mgrs",
        "ELT" => "power",
        "Line" => "lines",
        "Town" => "towns",
        _ => return None,
    })
}

pub struct Shape {
    pub color: u32,
    /// LINELIST segments or TRI triangles, world (x north, z east)
    pub segs: Vec<[(f64, f64); 2]>,
    pub tris: Vec<[(f64, f64); 3]>,
    pub minx: f64,
    pub minz: f64,
    pub maxx: f64,
    pub maxz: f64,
}

pub const CELL: f64 = 20000.0;

#[derive(Default)]
pub struct Layer {
    pub shapes: Vec<Shape>,
    /// grid cell -> shape indices (a shape is listed in every cell its box touches)
    pub grid: HashMap<(i64, i64), Vec<usize>>,
    /// shapes too large for the grid
    pub big: Vec<usize>,
}

impl Layer {
    pub fn query(&self, minx: f64, minz: f64, maxx: f64, maxz: f64) -> Vec<usize> {
        let (gx0, gz0, gx1, gz1) = (
            (minx / CELL).floor() as i64,
            (minz / CELL).floor() as i64,
            (maxx / CELL).floor() as i64,
            (maxz / CELL).floor() as i64,
        );
        let mut out: Vec<usize> = self.big.clone();
        if (gx1 - gx0 + 1) * (gz1 - gz0 + 1) > 4000 {
            out.extend(0..self.shapes.len()); // whole map in view: every shape
        } else {
            for gx in gx0..=gx1 {
                for gz in gz0..=gz1 {
                    if let Some(v) = self.grid.get(&(gx, gz)) {
                        out.extend_from_slice(v);
                    }
                }
            }
        }
        out.sort_unstable();
        out.dedup();
        out.retain(|&i| {
            let s = &self.shapes[i];
            s.maxx >= minx && s.minx <= maxx && s.maxz >= minz && s.minz <= maxz
        });
        out
    }
}

fn u32le(m: &[u8], p: usize) -> u32 {
    u32::from_le_bytes(m[p..p + 4].try_into().unwrap())
}
fn f32le(m: &[u8], p: usize) -> f32 {
    f32::from_le_bytes(m[p..p + 4].try_into().unwrap())
}

/// `overrides`: "<category>:<colorIndex>" -> layer, from `me_map_layers` in presets/<Map>.json
/// (the meaning of a colour index differs per map, e.g. GermanyColdWar draws its borders as Road colour 12)
pub fn read(path: &str, overrides: &HashMap<String, String>) -> std::io::Result<HashMap<&'static str, Layer>> {
    let f = File::open(path)?;
    let m = unsafe { Mmap::map(&f)? };
    let b = u64::from_le_bytes(m[8..16].try_into().unwrap()) as usize;
    let mats = matrices(&m, b);
    let cat_re = regex::bytes::Regex::new(r"(?s-u)Map4\.0.\x00\x00\x00([A-Za-z]+)").unwrap();
    let col_re = regex::bytes::Regex::new(r"(?s-u)colorIndex\x00\x00\x00\x00\x01\x00\x00\x00.\x00\x00\x00([0-9]+)").unwrap();
    let mut layers: HashMap<&'static str, Layer> = HashMap::new();
    for (k, &p) in mats.iter().enumerate() {
        let base = p + 88;
        let end = if k + 1 < mats.len() { mats[k + 1] } else { b };
        let seg = &m[base..end];
        let (tx, tz) = (f32le(&m, p + 48) as f64, f32le(&m, p + 56) as f64);
        let mut start = 0usize;
        for c in cat_re.captures_iter(seg) {
            let whole = c.get(0).unwrap();
            let cat = String::from_utf8_lossy(&c[1]).to_string();
            // descriptors between the previous category and this one
            let fields: HashMap<String, crate::surface::Field> =
                descriptors_all(&m, base + start, base + whole.start(), 1).into_iter().collect();
            let color = col_re
                .captures(&seg[whole.end()..(whole.end() + 80).min(seg.len())])
                .and_then(|cc| String::from_utf8_lossy(&cc[1]).parse().ok())
                .unwrap_or(0);
            start = whole.end();
            let key = format!("{cat}:{color}");
            let Some(layer) = (match overrides.get(&key) {
                Some(o) => LAYERS.iter().copied().find(|l| l == o),
                None => layer_of(&cat),
            }) else {
                continue;
            };
            let Some(pf) = fields.get("P") else { continue };
            let nv = pf.size / pf.stride;
            let pts: Vec<(f64, f64)> = (0..nv)
                .map(|i| {
                    let q = b + pf.off + i * pf.stride;
                    (tx + f32le(&m, q) as f64, tz + f32le(&m, q + 8) as f64)
                })
                .collect();
            let mut sh = Shape { color, segs: vec![], tris: vec![], minx: f64::MAX, minz: f64::MAX, maxx: f64::MIN, maxz: f64::MIN };
            if let Some(t) = fields.get("TRI") {
                for i in 0..t.size / t.stride {
                    let q = b + t.off + i * t.stride;
                    let (a, c2, d) = (u32le(&m, q) as usize, u32le(&m, q + 4) as usize, u32le(&m, q + 8) as usize);
                    if a < nv && c2 < nv && d < nv {
                        sh.tris.push([pts[a], pts[c2], pts[d]]);
                    }
                }
            } else if let Some(t) = fields.get("LINELIST") {
                for i in 0..t.size / t.stride {
                    let q = b + t.off + i * t.stride;
                    let (a, c2) = (u32le(&m, q) as usize, u32le(&m, q + 4) as usize);
                    if a < nv && c2 < nv {
                        sh.segs.push([pts[a], pts[c2]]);
                    }
                }
            }
            if sh.segs.is_empty() && sh.tris.is_empty() {
                continue;
            }
            for &(x, z) in sh.segs.iter().flatten().chain(sh.tris.iter().flatten()) {
                sh.minx = sh.minx.min(x);
                sh.minz = sh.minz.min(z);
                sh.maxx = sh.maxx.max(x);
                sh.maxz = sh.maxz.max(z);
            }
            let l = layers.entry(layer).or_default();
            let i = l.shapes.len();
            let (gx0, gz0, gx1, gz1) = (
                (sh.minx / CELL).floor() as i64,
                (sh.minz / CELL).floor() as i64,
                (sh.maxx / CELL).floor() as i64,
                (sh.maxz / CELL).floor() as i64,
            );
            if (gx1 - gx0 + 1) * (gz1 - gz0 + 1) > 400 {
                l.big.push(i);
            } else {
                for gx in gx0..=gx1 {
                    for gz in gz0..=gz1 {
                        l.grid.entry((gx, gz)).or_default().push(i);
                    }
                }
            }
            l.shapes.push(sh);
        }
    }
    Ok(layers)
}

/// every mesh of the map by "<category>:<colorIndex>" -> [meshes, primitives] (meshes without points are
/// skipped, as in extract/map_sup5.py; for the reader check)
pub fn read_raw(path: &str) -> std::io::Result<std::collections::BTreeMap<String, [usize; 2]>> {
    let f = File::open(path)?;
    let m = unsafe { Mmap::map(&f)? };
    let b = u64::from_le_bytes(m[8..16].try_into().unwrap()) as usize;
    let mats = matrices(&m, b);
    let cat_re = regex::bytes::Regex::new(r"(?s-u)Map4\.0.\x00\x00\x00([A-Za-z]+)").unwrap();
    let col_re = regex::bytes::Regex::new(r"(?s-u)colorIndex\x00\x00\x00\x00\x01\x00\x00\x00.\x00\x00\x00([0-9]+)").unwrap();
    let mut out = std::collections::BTreeMap::new();
    for (k, &p) in mats.iter().enumerate() {
        let base = p + 88;
        let end = if k + 1 < mats.len() { mats[k + 1] } else { b };
        let seg = &m[base..end];
        let mut start = 0usize;
        for c in cat_re.captures_iter(seg) {
            let whole = c.get(0).unwrap();
            let cat = String::from_utf8_lossy(&c[1]).to_string();
            let fields: HashMap<String, crate::surface::Field> =
                descriptors_all(&m, base + start, base + whole.start(), 1).into_iter().collect();
            let color = col_re
                .captures(&seg[whole.end()..(whole.end() + 80).min(seg.len())])
                .map(|cc| String::from_utf8_lossy(&cc[1]).to_string())
                .unwrap_or_else(|| "None".into());
            start = whole.end();
            if !fields.contains_key("P") {
                continue;
            }
            let prims = ["LINELIST", "TRI"].iter().find_map(|n| fields.get(*n)).map_or(0, |t| t.size / t.stride);
            let e = out.entry(format!("{cat}:{color}")).or_insert([0, 0]);
            e[0] += 1;
            e[1] += prims;
        }
    }
    Ok(out)
}
