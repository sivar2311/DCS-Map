//! Runway surface blocks of `surface/<Map>.surface5`, read-only: `Runway5.1` (pavement), `RunwayOnlay5.1`
//! (markings) and `OnlayMarks5.1` (tyre / rubber marks). Diffuse material
//! bindings can be inspected separately; the viewer still uses only the geometry.
//!
//! Layout (GermanyColdWar, 2026-11-23): a block is a category record
//!   `u32 2, str category, str name ("Runway"), u32 0, u32 material, u32 ?, u16 ?, f32[6] local box`
//! preceded by its field descriptors (same grammar as `surface::descriptors_all`); the descriptors of a block
//! lie between the previous category record and its own. The block translation is the last identity matrix
//! before it (`surface::matrices`). Positions: `parametricUVW` for `Runway5.1` (block-local metres),
//! `P` for the onlay blocks. Coarser terrain tiles repeat the same blocks; they are dropped by their world box.

use crate::surface::{descriptors_all, matrices, Field};
use crate::runway_material::MaterialTables;
use memmap2::Mmap;
use std::collections::{HashMap, HashSet};
use std::fs::File;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// `Runway5.1`
    Pavement,
    /// `RunwayOnlay5.1`
    Marking,
    /// `OnlayMarks5.1`
    Marks,
}

#[derive(Clone, Debug)]
pub struct Block {
    pub kind: Kind,
    pub material: u32,
    pub tx: f64,
    pub ty: f64,
    pub tz: f64,
    /// world box: min x, min z, max x, max z
    pub bbox: [f64; 4],
    pos: Field,
    tri: Field,
    uvw: Option<Field>,
    binding: Option<Field>,
    explicit: Option<(Field, Field, Vec<String>)>,
}

pub struct Runways {
    m: Mmap,
    b: usize,
    pub blocks: Vec<Block>,
    pub exports: RunwayExports,
}

/// Observed runway record families, not a claim that every record is decoded.
#[derive(Default, Debug)]
pub struct RunwayExports {
    pub modern: usize,
    pub legacy_parametric: usize,
    pub legacy_explicit: usize,
    pub splat_pavement: usize,
}

fn u32le(m: &[u8], p: usize) -> u32 {
    u32::from_le_bytes(m[p..p + 4].try_into().unwrap())
}
fn f32le(m: &[u8], p: usize) -> f32 {
    f32::from_le_bytes(m[p..p + 4].try_into().unwrap())
}

fn explicit_onlay(header: &[u8], mut p: usize) -> Option<(usize, Vec<String>)> {
    fn text<'a>(b: &'a [u8], p: &mut usize) -> Option<&'a str> {
        let n = u32::from_le_bytes(b.get(*p..*p+4)?.try_into().ok()?) as usize;
        if n > 4096 { return None; }
        *p += 4;
        let s = std::str::from_utf8(b.get(*p..*p+n)?).ok()?;
        *p += n;
        Some(s)
    }
    let count = u32::from_le_bytes(header.get(p..p+4)?.try_into().ok()?);
    if count > 64 { return None; }
    p += 4;
    let mut textures = None;
    for _ in 0..count {
        let key = text(header, &mut p)?;
        if header.get(p..p+8)? != [0,0,0,0,1,0,0,0] { return None; }
        p += 8;
        let value = text(header, &mut p)?;
        if key == "fabricTexture" {
            textures = Some(value.strip_prefix("!fabric:")?.split('|').map(str::to_owned).collect());
        }
    }
    if header.get(p..p+4)? != [255;4] { return None; }
    // The legacy property list replaces the first two words of the modern record.
    Some((p + 10, textures?))
}

impl Runways {
    pub fn open(path: &std::path::Path) -> std::io::Result<Runways> {
        let f = File::open(path)?;
        let m = unsafe { Mmap::map(&f)? };
        let bad = || std::io::Error::new(std::io::ErrorKind::InvalidData, "invalid surface5 header");
        let header_end = u64::from_le_bytes(m.get(8..16).ok_or_else(bad)?.try_into().unwrap());
        let b = usize::try_from(header_end).map_err(|_| bad())?;
        if !(16..=m.len()).contains(&b) { return Err(bad()); }
        let mats = matrices(&m, b);
        // every category record of the header (block boundaries)
        let rx = regex::bytes::Regex::new(r"(?s-u)\x02\x00\x00\x00([\x04-\x30])\x00\x00\x00([A-Za-z]+[0-9]\.[0-9])([\x02-\x30])\x00\x00\x00([A-Za-z_]+)").unwrap();
        let mut blocks = Vec::new();
        let mut exports = RunwayExports::default();
        let mut seen = HashSet::new();
        let mut prev_end = 0usize;
        for c in rx.captures_iter(&m[..b]) {
            let all = c.get(0).unwrap();
            let (l1, l2) = (c[1][0] as usize, c[3][0] as usize);
            if l1 != c[2].len() || l2 != c[4].len() {
                continue;
            }
            let start = prev_end;
            prev_end = all.end();
            if &c[4] != b"Runway" { continue; }
            let is_explicit = &c[2] == b"RunwayOnlay5.0";
            let kind = match &c[2] {
                b"Runway5.1" => { exports.modern += 1; Kind::Pavement }
                b"RunwayOnlay5.1" => { exports.modern += 1; Kind::Marking }
                b"OnlayMarks5.1" => Kind::Marks,
                b"OldRunway5.1" => {
                    exports.legacy_parametric += 1;
                    Kind::Pavement
                }
                b"OldRunwayOnlay5.1" => {
                    exports.legacy_parametric += 1;
                    Kind::Marking
                }
                b"RunwayOnlay5.0" => {
                    exports.legacy_explicit += 1;
                    Kind::Marking
                }
                b"Runway5.0" => {
                    exports.legacy_explicit += 1;
                    continue;
                }
                // The splat layer paints the whole airfield area and relies on its
                // mask/blend textures; its triangles are no pavement footprint.
                b"SplatmapUnique5.1" => {
                    exports.splat_pavement += 1;
                    continue;
                }
                _ => continue,
            };
            if kind == Kind::Marks { exports.modern += 1; }
            let p = all.end();
            if p + 38 > b {
                continue;
            }
            let (box_start, explicit_textures) = if is_explicit {
                let Some((at, textures)) = explicit_onlay(&m[..b], p) else { continue; };
                (at, Some(textures))
            } else { (p + 14, None) };
            if box_start + 24 > b { continue; }
            let material = if is_explicit { 0 } else { u32le(&m, p + 4) };
            let fields: HashMap<String, Field> = descriptors_all(&m, start, all.start(), 1).into_iter().collect();
            let pos_name = if kind == Kind::Pavement { "parametricUVW" } else { "P" };
            let k = mats.partition_point(|&q| q < all.start());
            if k == 0 {
                continue;
            }
            let mp = mats[k - 1];
            let (Some(pos), Some(tri)) = (fields.get(pos_name).copied(), fields.get("TRI").copied()) else { continue };
            let valid = |f: Field, stride| f.stride == stride && f.size > 0 && f.size % stride == 0
                && b.checked_add(f.off).and_then(|p| p.checked_add(f.size)).is_some_and(|p| p <= m.len());
            if !valid(pos, 12) || !valid(tri, 12) { continue; }
            let (tx, ty, tz) = (f32le(&m, mp + 48) as f64, f32le(&m, mp + 52) as f64, f32le(&m, mp + 56) as f64);
            let bx: Vec<f64> = (0..6).map(|i| f32le(&m, box_start + 4 * i) as f64).collect();
            if !bx.iter().all(|v| v.is_finite()) || bx[0] > bx[3] || bx[2] > bx[5] { continue; }
            let bbox = [tx + bx[0], tz + bx[2], tx + bx[3], tz + bx[5]];
            // the same block repeated for a coarser tile: same kind, box and size
            let key = (kind, (bbox[0] * 10.0) as i64, (bbox[1] * 10.0) as i64, (bbox[2] * 10.0) as i64, (bbox[3] * 10.0) as i64, pos.size, tri.size);
            if !seen.insert(key) {
                continue;
            }
            let nv = pos.size / 12;
            let stream = |name, stride| fields.get(name).copied().filter(|&f| valid(f, stride) && f.size == nv * stride);
            let explicit = explicit_textures.and_then(|names| {
                Some((stream("fabricUV", 8)?, stream("fabricTextureIndex", 4)?, names))
            });
            if is_explicit && explicit.is_none() { continue; }
            blocks.push(Block { kind, material, tx, ty, tz, bbox, pos, tri, explicit,
                uvw: stream("parametricUVW", 12), binding: stream("materialParamsIndex", 4) });
        }
        Ok(Runways { m, b, blocks, exports })
    }

    pub fn material_tables(&self) -> std::io::Result<MaterialTables> {
        MaterialTables::parse(&self.m[..self.b])
    }

    pub fn vertex_count(&self, block: &Block) -> usize { block.pos.size / 12 }

    /// Binding ID, DDS basename, selected manifold and interpolant at a vertex.
    pub fn diffuse_vertex<'a>(&self, tables: &'a MaterialTables, block: &'a Block, vertex: usize)
        -> Option<(u32, &'a str, u32, [f64; 2])>
    {
        if vertex >= self.vertex_count(block) { return None; }
        if let Some((uv, index, names)) = &block.explicit {
            let id = u32le(&self.m, self.b + index.off + 4 * vertex);
            let name = names.get(id as usize)?;
            let p = self.b + uv.off + 8 * vertex;
            let uv = [f32le(&self.m, p) as f64, f32le(&self.m, p + 4) as f64];
            return uv.iter().all(|x| x.is_finite()).then_some((id, name.as_str(), 0, uv));
        }
        let index = block.binding?;
        let uvw = block.uvw?;
        let id = u32le(&self.m, self.b + index.off + 4 * vertex);
        let (texture, manifold, matrix) = tables.diffuse(&self.m[..self.b], id)?;
        let p = self.b + uvw.off + 12 * vertex;
        let v = [f32le(&self.m, p) as f64, f32le(&self.m, p + 4) as f64,
                 f32le(&self.m, p + 8) as f64, 1.];
        let uv = std::array::from_fn(|i| (0..4).map(|j| v[j] * matrix[4 * j + i]).sum());
        uv.iter().all(|x: &f64| x.is_finite()).then_some((id, texture, manifold, uv))
    }

    /// world triangles [(x, z); 3] of a block
    pub fn triangles(&self, bl: &Block, mut f: impl FnMut([(f64, f64); 3])) {
        self.indexed_triangles(bl, |_, p| f(p));
    }

    pub fn indexed_triangles(&self, bl: &Block, mut f: impl FnMut([usize; 3], [(f64, f64); 3])) {
        let (m, b) = (&self.m[..], self.b);
        let nv = self.vertex_count(bl);
        let pt = |i: usize| {
            let q = b + bl.pos.off + 12 * i;
            (bl.tx + f32le(m, q) as f64, bl.tz + f32le(m, q + 8) as f64)
        };
        for t in 0..bl.tri.size / 12 {
            let q = b + bl.tri.off + 12 * t;
            let (i, j, k) = (u32le(m, q) as usize, u32le(m, q + 4) as usize, u32le(m, q + 8) as usize);
            if i < nv && j < nv && k < nv {
                f([i, j, k], [pt(i), pt(j), pt(k)]);
            }
        }
    }
}
