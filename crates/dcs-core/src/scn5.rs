//! Scenery instances (model, position, heading) of `Scenes/<terrain>.scn5` (landscape5::Scene5File), read-only.
//! Port of `extract/scn5_reader.py` (format after tritiumgg/dcs-terrain, MIT, docs/data/file-formats.md):
//!   header      u32 2, u32 0x30, u64 B (data base), 16 bytes, str class name
//!   body        u32 version, u32 M, M x str model names, u32 M, M x f32[6] model bbox, ...
//!   nodes       instancer nodes anchored on header at p: u32 2, u32 n, u32 nattr, nattr x field descriptor
//!               p-160 f64[16] node matrix (row 3 = translation), p-28 f32[6] world bbox
//!   descriptor  u32 1, str name, u16 fmt, u16 stride, u32 flag, u64 size, u48 offset (relative to B)
//!   attributes  P: f32 x,y,z (+ node translation); TYPE_OPTIONS (v9): low 16 bits model index;
//!               TYPE (v8): model index; AXIS (v9): 6 x u16, v=(u-32768)/32767, local X then Z axis;
//!               AXISX (v8): f32 x,z of local X axis

use memmap2::Mmap;
use serde::Serialize;
use std::collections::HashMap;
use std::fs::File;

#[derive(Clone, Copy, Debug)]
struct Attr {
    stride: usize,
    off: usize,
}

#[derive(Clone, Debug)]
pub struct SceneNode {
    n: usize,
    attrs: HashMap<String, Attr>,
    tx: f64,
    tz: f64,
    /// world bbox: min x, y, z, max x, y, z
    pub bbox: [f64; 6],
}

impl SceneNode {
    pub fn instance_count(&self) -> usize { self.n }
}

#[derive(Clone, Debug, Serialize)]
pub struct Instance {
    pub model: String,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub heading: Option<f64>,
}

pub struct Scene {
    m: Mmap,
    b: usize,
    pub version: u32,
    pub names: Vec<String>,
    /// model-local bounding box per model: min x, y, z, max x, y, z
    pub bbox: Vec<[f64; 6]>,
    nodes: Vec<SceneNode>,
}

fn u32le(m: &[u8], p: usize) -> u32 {
    u32::from_le_bytes(m[p..p + 4].try_into().unwrap())
}
fn u16le(m: &[u8], p: usize) -> u16 {
    u16::from_le_bytes(m[p..p + 2].try_into().unwrap())
}
fn f32le(m: &[u8], p: usize) -> f32 {
    f32::from_le_bytes(m[p..p + 4].try_into().unwrap())
}
fn f64le(m: &[u8], p: usize) -> f64 {
    f64::from_le_bytes(m[p..p + 8].try_into().unwrap())
}

impl Scene {
    pub fn open(path: &std::path::Path) -> std::io::Result<Scene> {
        let f = File::open(path)?;
        let m = unsafe { Mmap::map(&f)? };
        let b = u64::from_le_bytes(m[8..16].try_into().unwrap()) as usize;
        let head = &m[..4096.min(m.len())];
        let mut o = memchr::memmem::find(head, b"Scene5File").map(|p| p + 10).unwrap_or(0);
        let version = u32le(&m, o);
        o += 4;
        let count = u32le(&m, o) as usize;
        o += 4;
        let mut names = Vec::with_capacity(count);
        for _ in 0..count {
            let k = u32le(&m, o) as usize;
            o += 4;
            names.push(String::from_utf8_lossy(&m[o..o + k]).trim().to_string());
            o += k;
        }
        let m2 = u32le(&m, o) as usize;
        o += 4;
        let bbox: Vec<[f64; 6]> = (0..m2)
            .map(|i| {
                let mut b6 = [0f64; 6];
                for (k, v) in b6.iter_mut().enumerate() {
                    *v = f32le(&m, o + 24 * i + 4 * k) as f64;
                }
                b6
            })
            .collect();
        o += 24 * m2;
        let head_start = o;
        // instancer node headers
        let re = regex::bytes::Regex::new(
            r"(?s-u)\x02\x00\x00\x00(.{4})([\x01-\x08])\x00\x00\x00\x01\x00\x00\x00([\x01-\x28])\x00\x00\x00([A-Z][A-Z_]*)",
        )
        .unwrap();
        let mut nodes = Vec::new();
        for mt in re.find_iter(&m[head_start..b]) {
            if let Some(nd) = parse_node(&m, head_start + mt.start()) {
                if nd.attrs.contains_key("P") {
                    nodes.push(nd);
                }
            }
        }
        Ok(Scene { m, b, version, names, bbox, nodes })
    }

    pub fn nodes(&self) -> &[SceneNode] {
        &self.nodes
    }

    pub fn instances(&self, nd: &SceneNode) -> Vec<Instance> {
        let (m, b, a, n) = (&self.m[..], self.b, &nd.attrs, nd.n);
        let p = a["P"];
        let pts: Vec<(f32, f32, f32)> = (0..n)
            .map(|i| {
                let q = b + p.off + i * p.stride;
                (f32le(m, q), f32le(m, q + 4), f32le(m, q + 8))
            })
            .collect();
        let types: Vec<Option<usize>> = if let Some(t) = a.get("TYPE_OPTIONS") {
            (0..n).map(|i| Some((u32le(m, b + t.off + i * t.stride) & 0xFFFF) as usize)).collect()
        } else if let Some(t) = a.get("TYPE") {
            (0..n).map(|i| Some(u32le(m, b + t.off + i * t.stride) as usize)).collect()
        } else {
            vec![None; n]
        };
        let heads: Vec<Option<f64>> = if let Some(t) = a.get("AXIS") {
            (0..n)
                .map(|i| {
                    let q = b + t.off + i * t.stride;
                    let xx = (u16le(m, q) as f64 - 32768.0) / 32767.0;
                    let xz = (u16le(m, q + 4) as f64 - 32768.0) / 32767.0;
                    Some(xz.atan2(xx).to_degrees().rem_euclid(360.0))
                })
                .collect()
        } else if let Some(t) = a.get("AXISX") {
            (0..n)
                .map(|i| {
                    let q = b + t.off + i * t.stride;
                    let (x, z) = (f32le(m, q) as f64, f32le(m, q + 4) as f64);
                    Some(z.atan2(x).to_degrees().rem_euclid(360.0))
                })
                .collect()
        } else {
            vec![None; n]
        };
        (0..n)
            .map(|i| Instance {
                model: match types[i] {
                    Some(t) if t < self.names.len() => self.names[t].clone(),
                    Some(t) => t.to_string(),
                    None => "None".into(),
                },
                x: pts[i].0 as f64 + nd.tx,
                y: pts[i].1 as f64,
                z: pts[i].2 as f64 + nd.tz,
                heading: heads[i],
            })
            .collect()
    }

    /// every instance inside the box as (model index, x, z, heading), without model name strings (tile drawing)
    pub fn query_idx(&self, minx: f64, minz: f64, maxx: f64, maxz: f64) -> Vec<(usize, f64, f64, Option<f64>)> {
        let mut res = Vec::new();
        let m = &self.m[..];
        for nd in &self.nodes {
            let bb = nd.bbox;
            if bb[3] < minx || bb[0] > maxx || bb[5] < minz || bb[2] > maxz {
                continue;
            }
            let (a, b) = (&nd.attrs, self.b);
            let p = a["P"];
            let ty = a.get("TYPE_OPTIONS").map(|t| (t, 0xFFFFu32)).or_else(|| a.get("TYPE").map(|t| (t, u32::MAX)));
            let Some((ty, mask)) = ty else { continue };
            for i in 0..nd.n {
                let q = b + p.off + i * p.stride;
                let (x, z) = (f32le(m, q) as f64 + nd.tx, f32le(m, q + 8) as f64 + nd.tz);
                if x < minx || x > maxx || z < minz || z > maxz {
                    continue;
                }
                let t = (u32le(m, b + ty.off + i * ty.stride) & mask) as usize;
                let hd = if let Some(t) = a.get("AXIS") {
                    let q = b + t.off + i * t.stride;
                    let xx = (u16le(m, q) as f64 - 32768.0) / 32767.0;
                    let xz = (u16le(m, q + 4) as f64 - 32768.0) / 32767.0;
                    Some(xz.atan2(xx).to_degrees())
                } else {
                    a.get("AXISX").map(|t| {
                        let q = b + t.off + i * t.stride;
                        (f32le(m, q + 4) as f64).atan2(f32le(m, q) as f64).to_degrees()
                    })
                };
                res.push((t, x, z, hd));
            }
        }
        res
    }

    /// every instance inside the box (optionally filtered by model name)
    pub fn query(&self, minx: f64, minz: f64, maxx: f64, maxz: f64, filter: Option<&dyn Fn(&str) -> bool>) -> Vec<Instance> {
        let mut res = Vec::new();
        for nd in &self.nodes {
            let bb = nd.bbox;
            if bb[3] < minx || bb[0] > maxx || bb[5] < minz || bb[2] > maxz {
                continue;
            }
            for it in self.instances(nd) {
                if minx <= it.x && it.x <= maxx && minz <= it.z && it.z <= maxz && filter.map_or(true, |f| f(&it.model)) {
                    res.push(it);
                }
            }
        }
        res
    }
}

fn parse_node(m: &[u8], p: usize) -> Option<SceneNode> {
    let n = u32le(m, p + 4) as usize;
    let nattr = u32le(m, p + 8);
    if n == 0 || !(1..=8).contains(&nattr) || p < 160 {
        return None;
    }
    let mut q = p + 12;
    let mut attrs = HashMap::new();
    for _ in 0..nattr {
        if u32le(m, q) != 1 {
            return None;
        }
        let l = u32le(m, q + 4) as usize;
        if !(1..=40).contains(&l) {
            return None;
        }
        let name: String = m[q + 8..q + 8 + l].iter().map(|&c| c as char).collect();
        q += 8 + l;
        let stride = u16le(m, q + 2) as usize;
        let mut ob = [0u8; 8];
        ob[..6].copy_from_slice(&m[q + 16..q + 22]);
        let off = u64::from_le_bytes(ob) as usize;
        q += 22;
        attrs.insert(name, Attr { stride, off });
    }
    let tx = f64le(m, p - 160 + 8 * 12);
    let tz = f64le(m, p - 160 + 8 * 14);
    let mut bbox = [0f64; 6];
    for (k, v) in bbox.iter_mut().enumerate() {
        *v = f32le(m, p - 28 + 4 * k) as f64;
    }
    Some(SceneNode { n, attrs, tx, tz, bbox })
}
