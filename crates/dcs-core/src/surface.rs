//! Read-only reader for DCS terrain ground meshes (`surface/<Map>.surface5`, landscape5::Surface5File).
//! Port of `extract/surface5_reader.py` (see AGENTS.md, "DCS file formats").
//!
//! header: u64 B at 0x08 (data base); table of contents in [0, B)
//! block : f32[16] matrix (identity 3x3, row 3 = Tx, Ty, Tz, 1), f32[6] bbox (block-local), field descriptors
//! descriptor: u32 1, u32 len, name, u16 fmt, u16 stride, u32 flag, u64 size, u48 offset (relative to B)
//! finest blocks: first descriptor TRITYPE; fields TRITYPE (u32/tri), TRI (u32x3), ..., Pbase (f32x3)

use memmap2::Mmap;
use std::collections::HashMap;
use std::fs::File;

#[derive(Clone, Copy, Debug)]
pub struct Field {
    pub stride: usize,
    pub size: usize,
    pub off: usize, // relative to B
}

#[derive(Clone, Debug)]
pub struct Block {
    pub tx: f64,
    pub ty: f64,
    pub tz: f64,
    /// world box: min x (north), min z (east), max x, max z
    pub minx: f64,
    pub minz: f64,
    pub maxx: f64,
    pub maxz: f64,
    pub tritype: Field,
    pub tri: Field,
    pub pbase: Field,
}

pub struct Surface {
    pub m: Mmap,
    pub b: usize,
    pub blocks: Vec<Block>,
}

fn u32le(m: &[u8], p: usize) -> u32 {
    u32::from_le_bytes(m[p..p + 4].try_into().unwrap())
}
fn f32le(m: &[u8], p: usize) -> f32 {
    f32::from_le_bytes(m[p..p + 4].try_into().unwrap())
}
fn u64le(m: &[u8], p: usize) -> u64 {
    u64::from_le_bytes(m[p..p + 8].try_into().unwrap())
}

fn is_name(c: u8, first: bool) -> bool {
    if first {
        c.is_ascii_alphabetic()
    } else {
        c.is_ascii_alphanumeric() || c == b'_'
    }
}

/// field descriptors in seg (absolute start `base`), in file order, first occurrence wins
pub fn descriptors(m: &[u8], base: usize, end: usize) -> Vec<(String, Field)> {
    descriptors_min(m, base, end, 2)
}

/// as `descriptors`, with names of at least `min_len` characters (sup5 uses the one-letter name `P`)
pub fn descriptors_min(m: &[u8], base: usize, end: usize, min_len: usize) -> Vec<(String, Field)> {
    descriptors_impl(m, base, end, min_len, true)
}

/// every descriptor in file order, repeated names included (sup5: as in extract/map_sup5.py the last one counts)
pub fn descriptors_all(m: &[u8], base: usize, end: usize, min_len: usize) -> Vec<(String, Field)> {
    descriptors_impl(m, base, end, min_len, false)
}

fn descriptors_impl(m: &[u8], base: usize, end: usize, min_len: usize, first_wins: bool) -> Vec<(String, Field)> {
    let mut out: Vec<(String, Field)> = Vec::new();
    let mut i = base;
    while i + 8 < end {
        if m[i] == 1 && m[i + 1] == 0 && m[i + 2] == 0 && m[i + 3] == 0 && m[i + 5] == 0 && m[i + 6] == 0 && m[i + 7] == 0 {
            let l = m[i + 4] as usize;
            if (min_len..=64).contains(&l) && i + 8 + l + 22 <= end {
                let name = &m[i + 8..i + 8 + l];
                if name.iter().enumerate().all(|(k, &c)| is_name(c, k == 0)) {
                    let q = i + 8 + l;
                    let stride = u16::from_le_bytes([m[q + 2], m[q + 3]]) as usize;
                    let size = u64le(m, q + 8) as usize;
                    let mut ob = [0u8; 8];
                    ob[..6].copy_from_slice(&m[q + 16..q + 22]);
                    let off = u64::from_le_bytes(ob) as usize;
                    if stride > 0 && stride <= 64 && (size as u64) < (1u64 << 40) {
                        let n = String::from_utf8_lossy(name).to_string();
                        if !first_wins || !out.iter().any(|(k, _)| *k == n) {
                            out.push((n, Field { stride, size, off }));
                        }
                    }
                    i = q;
                    continue;
                }
            }
        }
        i += 1;
    }
    out
}

/// positions of block matrices: identity 3x3 followed by translation with w == 1
pub fn matrices(m: &[u8], b: usize) -> Vec<usize> {
    let mut ident = Vec::with_capacity(48);
    for v in [1f32, 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0.] {
        ident.extend_from_slice(&v.to_le_bytes());
    }
    let mut mats: Vec<usize> = memchr::memmem::find_iter(&m[..b], &ident)
        .filter(|&p| p + 88 <= b && f32le(m, p + 60) == 1.0)
        .collect();
    mats.sort_unstable();
    mats.dedup();
    mats
}

impl Surface {
    pub fn open(path: &str) -> std::io::Result<Surface> {
        let f = File::open(path)?;
        let m = unsafe { Mmap::map(&f)? };
        let b = u64le(&m, 8) as usize;
        let mats = matrices(&m, b);
        let mut blocks = Vec::new();
        for (k, &p) in mats.iter().enumerate() {
            let nxt = if k + 1 < mats.len() { mats[k + 1] } else { b.min(p + 20000) };
            let fields: HashMap<String, Field> = {
                let d = descriptors(&m, p + 88, nxt);
                let first = d.first().map(|x| x.0.clone());
                if first.as_deref() != Some("TRITYPE") {
                    if !blocks.is_empty() {
                        break; // finest blocks come first
                    }
                    continue;
                }
                d.into_iter().collect()
            };
            let (Some(tt), Some(tri), Some(pb)) = (fields.get("TRITYPE"), fields.get("TRI"), fields.get("Pbase")) else {
                if !blocks.is_empty() {
                    break;
                }
                continue;
            };
            let tx = f32le(&m, p + 48) as f64;
            let ty = f32le(&m, p + 52) as f64;
            let tz = f32le(&m, p + 56) as f64;
            let bb: Vec<f64> = (0..6).map(|i| f32le(&m, p + 64 + 4 * i) as f64).collect();
            blocks.push(Block {
                tx,
                ty,
                tz,
                minx: tx + bb[0],
                minz: tz + bb[2],
                maxx: tx + bb[3],
                maxz: tz + bb[5],
                tritype: *tt,
                tri: *tri,
                pbase: *pb,
            });
        }
        Ok(Surface { m, b, blocks })
    }

    pub fn extent(&self) -> (f64, f64, f64, f64) {
        let mut e = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        for b in &self.blocks {
            e.0 = e.0.min(b.minx);
            e.1 = e.1.min(b.minz);
            e.2 = e.2.max(b.maxx);
            e.3 = e.3.max(b.maxz);
        }
        e
    }

    /// call f(tritype, [(x, h, z); 3]) for every triangle of the block
    pub fn for_each_triangle<F: FnMut(u32, &[[f64; 3]; 3])>(&self, bl: &Block, mut f: F) {
        let m = &self.m[..];
        let b = self.b;
        let nt = bl.tritype.size / bl.tritype.stride;
        let nv = bl.pbase.size / bl.pbase.stride;
        let mut pts: Vec<[f64; 3]> = Vec::with_capacity(nv);
        for i in 0..nv {
            let q = b + bl.pbase.off + i * bl.pbase.stride;
            pts.push([
                bl.tx + f32le(m, q) as f64,
                bl.ty + f32le(m, q + 4) as f64,
                bl.tz + f32le(m, q + 8) as f64,
            ]);
        }
        for i in 0..nt {
            let t = u32le(m, b + bl.tritype.off + i * bl.tritype.stride);
            let q = b + bl.tri.off + i * bl.tri.stride;
            let (a, c, d) = (u32le(m, q) as usize, u32le(m, q + 4) as usize, u32le(m, q + 8) as usize);
            if a < nv && c < nv && d < nv {
                f(t, &[pts[a], pts[c], pts[d]]);
            }
        }
    }

    fn touches(bl: &Block, minx: f64, minz: f64, maxx: f64, maxz: f64) -> bool {
        !(bl.maxx < minx || bl.minx > maxx || bl.maxz < minz || bl.minz > maxz)
    }

    /// world triangles [(x, z); 3] whose TRITYPE has any bit of `mask`, with all three vertices in the box
    /// (extract/surface5_reader.py Surface.triangles)
    pub fn triangles(&self, minx: f64, minz: f64, maxx: f64, maxz: f64, mask: u32) -> Vec<[(f64, f64); 3]> {
        let mut out = Vec::new();
        for bl in &self.blocks {
            if !Self::touches(bl, minx, minz, maxx, maxz) {
                continue;
            }
            self.for_each_triangle(bl, |t, p| {
                if t & mask == 0 {
                    return;
                }
                let q = [(p[0][0], p[0][2]), (p[1][0], p[1][2]), (p[2][0], p[2][2])];
                if q.iter().all(|v| minx <= v.0 && v.0 <= maxx && minz <= v.1 && v.1 <= maxz) {
                    out.push(q);
                }
            });
        }
        out
    }

    /// heights of the vertices of the masked triangles touching the box (Surface.heights)
    pub fn heights(&self, minx: f64, minz: f64, maxx: f64, maxz: f64, mask: u32) -> Vec<f64> {
        let mut out = Vec::new();
        for bl in &self.blocks {
            if !Self::touches(bl, minx, minz, maxx, maxz) {
                continue;
            }
            self.for_each_triangle(bl, |t, p| {
                if t & mask == 0 {
                    return;
                }
                let (x0, x1) = (p[0][0].min(p[1][0]).min(p[2][0]), p[0][0].max(p[1][0]).max(p[2][0]));
                let (z0, z1) = (p[0][2].min(p[1][2]).min(p[2][2]), p[0][2].max(p[1][2]).max(p[2][2]));
                if x1 >= minx && x0 <= maxx && z1 >= minz && z0 <= maxz {
                    out.extend([p[0][1], p[1][1], p[2][1]]);
                }
            });
        }
        out
    }
}
