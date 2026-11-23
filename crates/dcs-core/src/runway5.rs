//! Runway surface blocks of `surface/<Map>.surface5`, read-only: `Runway5.1` (pavement), `RunwayOnlay5.1`
//! (markings) and `OnlayMarks5.1` (tyre / rubber marks). Geometry only; textures and U/V are not decoded yet
//! (see docs/airfield-surfaces.md, docs/handover.md).
//!
//! Layout (GermanyColdWar, 2026-11-23): a block is a category record
//!   `u32 2, str category, str name ("Runway"), u32 0, u32 material, u32 ?, u16 ?, f32[6] local box`
//! preceded by its field descriptors (same grammar as `surface::descriptors_all`); the descriptors of a block
//! lie between the previous category record and its own. The block translation is the last identity matrix
//! before it (`surface::matrices`). Positions: `parametricUVW` for `Runway5.1` (block-local metres),
//! `P` for the onlay blocks. Coarser terrain tiles repeat the same blocks; they are dropped by their world box.

use crate::surface::{descriptors_all, matrices, Field};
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
}

pub struct Runways {
    m: Mmap,
    b: usize,
    pub blocks: Vec<Block>,
}

fn u32le(m: &[u8], p: usize) -> u32 {
    u32::from_le_bytes(m[p..p + 4].try_into().unwrap())
}
fn f32le(m: &[u8], p: usize) -> f32 {
    f32::from_le_bytes(m[p..p + 4].try_into().unwrap())
}

impl Runways {
    pub fn open(path: &std::path::Path) -> std::io::Result<Runways> {
        let f = File::open(path)?;
        let m = unsafe { Mmap::map(&f)? };
        let b = u64::from_le_bytes(m[8..16].try_into().unwrap()) as usize;
        let mats = matrices(&m, b);
        // every category record of the header (block boundaries)
        let rx = regex::bytes::Regex::new(r"(?s-u)\x02\x00\x00\x00([\x04-\x30])\x00\x00\x00([A-Za-z]+[0-9]\.[0-9])([\x02-\x30])\x00\x00\x00([A-Za-z_]+)").unwrap();
        let mut blocks = Vec::new();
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
            let kind = match &c[2] {
                b"Runway5.1" => Kind::Pavement,
                b"RunwayOnlay5.1" => Kind::Marking,
                b"OnlayMarks5.1" => Kind::Marks,
                _ => continue,
            };
            let p = all.end();
            if p + 38 > b {
                continue;
            }
            let material = u32le(&m, p + 4);
            let fields: HashMap<String, Field> = descriptors_all(&m, start, all.start(), 1).into_iter().collect();
            let pos_name = if kind == Kind::Pavement { "parametricUVW" } else { "P" };
            let (Some(pos), Some(tri)) = (fields.get(pos_name), fields.get("TRI")) else { continue };
            if pos.stride != 12 || tri.stride != 12 || pos.size == 0 || tri.size == 0 || b + pos.off + pos.size > m.len() || b + tri.off + tri.size > m.len() {
                continue;
            }
            let k = mats.partition_point(|&q| q < all.start());
            if k == 0 {
                continue;
            }
            let mp = mats[k - 1];
            let (tx, ty, tz) = (f32le(&m, mp + 48) as f64, f32le(&m, mp + 52) as f64, f32le(&m, mp + 56) as f64);
            let bx: Vec<f64> = (0..6).map(|i| f32le(&m, p + 14 + 4 * i) as f64).collect();
            let bbox = [tx + bx[0], tz + bx[2], tx + bx[3], tz + bx[5]];
            // the same block repeated for a coarser tile: same kind, box and size
            let key = (kind, (bbox[0] * 10.0) as i64, (bbox[1] * 10.0) as i64, (bbox[2] * 10.0) as i64, (bbox[3] * 10.0) as i64, pos.size, tri.size);
            if !seen.insert(key) {
                continue;
            }
            blocks.push(Block { kind, material, tx, ty, tz, bbox, pos: *pos, tri: *tri });
        }
        Ok(Runways { m, b, blocks })
    }

    /// world triangles [(x, z); 3] of a block
    pub fn triangles(&self, bl: &Block, mut f: impl FnMut([(f64, f64); 3])) {
        let (m, b) = (&self.m[..], self.b);
        let nv = bl.pos.size / 12;
        let pt = |i: usize| {
            let q = b + bl.pos.off + 12 * i;
            (bl.tx + f32le(m, q) as f64, bl.tz + f32le(m, q + 8) as f64)
        };
        for t in 0..bl.tri.size / 12 {
            let q = b + bl.tri.off + 12 * t;
            let (i, j, k) = (u32le(m, q) as usize, u32le(m, q + 4) as usize, u32le(m, q + 8) as usize);
            if i < nv && j < nv && k < nv {
                f([pt(i), pt(j), pt(k)]);
            }
        }
    }
}
