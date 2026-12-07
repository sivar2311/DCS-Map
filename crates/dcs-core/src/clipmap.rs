//! DCS colour clipmaps, versions 3 and 4 / BC3. The header stores metres per pixel;
//! filenames are not coordinates. Each mip has a signed (x north, z east) tile
//! origin and nested x/z arrays of (u32 tag, u64 payload offset).
//! Payloads are length-prefixed zlib streams of row-major BC3 blocks.
//! Pixel columns run north and rows east; callers rotate to their map orientation.
//! Only the index is retained: terrain files are opened read-only on demand.

use flate2::read::ZlibDecoder;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

pub const TILE_PX: usize = 256;
const MAX_INDEX: usize = 8 * 1024 * 1024;

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "invalid or unsupported colour clipmap")
}

fn u32le(b: &[u8], p: usize) -> io::Result<u32> {
    Ok(u32::from_le_bytes(b.get(p..p + 4).ok_or_else(invalid)?.try_into().unwrap()))
}

fn u64le(b: &[u8], p: usize) -> io::Result<u64> {
    Ok(u64::from_le_bytes(b.get(p..p + 8).ok_or_else(invalid)?.try_into().unwrap()))
}

fn rgb565(v: u16) -> [u8; 3] {
    let (r, g, b) = ((v >> 11) as u8, ((v >> 5) & 63) as u8, (v & 31) as u8);
    [(r << 3) | (r >> 2), (g << 2) | (g >> 4), (b << 3) | (b >> 2)]
}

/// BC3 always uses four colours, regardless of endpoint order (unlike BC1).
/// The separate alpha plane is not used for this opaque terrain base layer.
pub fn dxt5_colors(blk: &[u8; 16]) -> [[u8; 3]; 16] {
    let a = rgb565(u16::from_le_bytes([blk[8], blk[9]]));
    let b = rgb565(u16::from_le_bytes([blk[10], blk[11]]));
    let mut pal = [a, b, [0; 3], [0; 3]];
    for k in 0..3 {
        pal[2][k] = ((2 * a[k] as u16 + b[k] as u16) / 3) as u8;
        pal[3][k] = ((a[k] as u16 + 2 * b[k] as u16) / 3) as u8;
    }
    let codes = u32::from_le_bytes(blk[12..16].try_into().unwrap());
    std::array::from_fn(|p| pal[((codes >> (2 * p)) & 3) as usize])
}

#[derive(Debug)]
pub struct Level {
    /// Tile coordinates, not metres; x points north, z east.
    pub x: i32,
    pub z: i32,
    pub size: usize,
    pub width: usize,
    pub height: usize,
    pub resolution: f64,
    start: usize,
}

impl Level {
    pub fn extent(&self) -> [f64; 4] {
        let unit = self.size as f64 * self.resolution;
        [self.x as f64 * unit, self.z as f64 * unit,
         (self.x as f64 + self.width as f64) * unit,
         (self.z as f64 + self.height as f64) * unit]
    }

    /// Return the flat entry index and local north/east pixel coordinates.
    pub fn locate(&self, x: f64, z: f64) -> Option<(usize, usize, usize)> {
        let px = x / self.resolution - self.x as f64 * self.size as f64;
        let pz = z / self.resolution - self.z as f64 * self.size as f64;
        if !px.is_finite() || !pz.is_finite() || px < 0. || pz < 0.
            || px >= (self.width * self.size) as f64 || pz >= (self.height * self.size) as f64 {
            return None;
        }
        let (px, pz) = (px.floor() as usize, pz.floor() as usize);
        Some((self.start + (px / self.size) * self.height + pz / self.size,
              px % self.size, pz % self.size))
    }
}

pub struct Clipmap {
    pub path: PathBuf,
    pub res_m: f64,
    pub levels: Vec<Level>,
    entries: Vec<(u64, usize)>,
    file_len: u64,
}

impl Clipmap {
    pub fn open(path: impl AsRef<Path>) -> io::Result<Self> {
        let path = path.as_ref();
        let mut f = File::open(path)?;
        let len = f.metadata()?.len();
        let mut head = [0u8; 60];
        f.read_exact(&mut head)?;
        let first = u64le(&head, 52)?;
        if first < 60 || first > MAX_INDEX as u64 || first > len {
            return Err(invalid());
        }
        let mut index = vec![0; first as usize];
        index[..60].copy_from_slice(&head);
        f.read_exact(&mut index[60..])?;
        Self::parse(path.to_path_buf(), &index, len)
    }

    fn parse(path: PathBuf, b: &[u8], file_len: u64) -> io::Result<Self> {
        let res_m = f32::from_bits(u32le(b, 4)?) as f64;
        let n = u32le(b, 20)? as usize;
        let version = u32le(b, 0)?;
        // Version 4 keeps the same index and zlib payload framing but may
        // store BC1 (e.g. Kola) even when the numeric format field is 3.
        // Only accept the explicitly tagged BC3 variant in version 4.
        let supported = match version {
            3 => true,
            4 => b.get(16..20) == Some(b"bc3\x01"),
            _ => false,
        };
        if !supported || u32le(b, 12)? != 3
            || !res_m.is_finite() || res_m <= 0. || res_m > 65536. || !(1..=16).contains(&n) {
            return Err(invalid());
        }
        let mut p = 24;
        let mut levels = Vec::new();
        let mut entries = Vec::new();
        for mip in 0..n {
            if u32le(b, p)? != 1 { return Err(invalid()); }
            let x = u32le(b, p + 4)? as i32;
            let z = u32le(b, p + 8)? as i32;
            let size = u32le(b, p + 12)? as usize;
            let width = u32le(b, p + 16)? as usize;
            p += 20;
            if !(4..=1024).contains(&size) || !size.is_power_of_two() || !(1..=256).contains(&width) {
                return Err(invalid());
            }
            let start = entries.len();
            let mut height = 0;
            for col in 0..width {
                let rows = u32le(b, p)? as usize;
                p += 4;
                if !(1..=256).contains(&rows) || (col > 0 && rows != height) { return Err(invalid()); }
                height = rows;
                for _ in 0..height {
                    if u32le(b, p)? != 1 { return Err(invalid()); }
                    let offset = u64le(b, p + 4)?;
                    p += 12;
                    if offset < b.len() as u64 || offset > file_len.saturating_sub(4) || entries.len() >= 65536 {
                        return Err(invalid());
                    }
                    entries.push((offset, size));
                }
            }
            levels.push(Level { x, z, size, width, height, resolution: res_m * (1u64 << mip) as f64, start });
        }
        Ok(Self { path, res_m, levels, entries, file_len })
    }

    pub fn entry_count(&self) -> usize { self.entries.len() }

    pub fn entry(&self, k: usize) -> io::Result<Vec<u8>> {
        let &(offset, size) = self.entries.get(k).ok_or_else(invalid)?;
        let expected = size * size; // BC3: 16 bytes for 16 pixels
        let mut f = File::open(&self.path)?;
        f.seek(SeekFrom::Start(offset))?;
        let mut len = [0; 4];
        f.read_exact(&mut len)?;
        let compressed = u32::from_le_bytes(len) as usize;
        if compressed == 0 || compressed > expected + 65536
            || offset + 4 + compressed as u64 > self.file_len {
            return Err(invalid());
        }
        let mut raw = Vec::with_capacity(expected);
        let mut dec = ZlibDecoder::new(f.take(compressed as u64));
        (&mut dec).take(expected as u64 + 1).read_to_end(&mut raw)?;
        if raw.len() != expected || dec.total_in() != compressed as u64 { return Err(invalid()); }
        Ok(raw)
    }

    /// RGB pixels; columns run north, rows east, including within each 4x4 block.
    pub fn pixels(&self, k: usize) -> io::Result<Vec<u8>> {
        let raw = self.entry(k)?;
        decode(&raw, self.entries[k].1)
    }
}

fn decode(raw: &[u8], size: usize) -> io::Result<Vec<u8>> {
    if raw.len() != size * size || size % 4 != 0 { return Err(invalid()); }
    let mut out = vec![0; size * size * 3];
    for (i, block) in raw.chunks_exact(16).enumerate() {
        let colors = dxt5_colors(block.try_into().unwrap());
        let (bx, by) = ((i % (size / 4)) * 4, (i / (size / 4)) * 4);
        for (p, rgb) in colors.iter().enumerate() {
            let dst = ((by + p / 4) * size + bx + p % 4) * 3;
            out[dst..dst + 3].copy_from_slice(rgb);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bc3_four_colors_even_when_endpoints_are_reversed() {
        let mut b = [0; 16];
        b[10..12].copy_from_slice(&0xffffu16.to_le_bytes());
        b[12] = 0b11_10_01_00;
        let p = dxt5_colors(&b);
        assert_eq!(&p[..4], &[[0, 0, 0], [255, 255, 255], [85, 85, 85], [170, 170, 170]]);
    }

    #[test]
    fn blocks_are_scattered_into_pixel_rows() {
        let mut b = vec![0; 64];
        for (i, color) in [0xf800u16, 0x07e0, 0x001f, 0xffff].iter().enumerate() {
            b[i * 16 + 8..i * 16 + 10].copy_from_slice(&color.to_le_bytes());
        }
        let p = decode(&b, 8).unwrap();
        let at = |x: usize, y: usize| &p[(y * 8 + x) * 3..(y * 8 + x) * 3 + 3];
        assert_eq!(at(0, 1), [255, 0, 0]);
        assert_eq!(at(4, 1), [0, 255, 0]);
        assert_eq!(at(0, 4), [0, 0, 255]);
        assert_eq!(at(7, 7), [255, 255, 255]);
    }

    #[test]
    fn signed_coordinates_and_half_open_edges() {
        let l = Level { x: -2, z: -3, size: 256, width: 2, height: 2, resolution: 4., start: 10 };
        assert_eq!(l.locate(-2048., -3072.), Some((10, 0, 0)));
        assert_eq!(l.locate(-0.5, -1024.5), Some((13, 255, 255)));
        assert_eq!(l.locate(0., -2048.), None);
        assert_eq!(l.locate(-2048.1, -2048.), None);
        assert_eq!(l.locate(f64::NAN, 0.), None);
    }

    #[test]
    fn nested_arrays_and_64_bit_offsets() {
        let mut b = vec![0; 24];
        b[..4].copy_from_slice(&3u32.to_le_bytes());
        b[4..8].copy_from_slice(&4f32.to_le_bytes());
        b[12..16].copy_from_slice(&3u32.to_le_bytes());
        b[20..24].copy_from_slice(&1u32.to_le_bytes());
        for v in [1u32, (-2i32) as u32, (-3i32) as u32, 256, 2] { b.extend(v.to_le_bytes()); }
        for i in 0..2 {
            b.extend(2u32.to_le_bytes());
            for j in 0..2 {
                b.extend(1u32.to_le_bytes());
                b.extend((0x1_0000_0000u64 + (i * 2 + j) * 100).to_le_bytes());
            }
        }
        let c = Clipmap::parse(PathBuf::new(), &b, 0x2_0000_0000).unwrap();
        assert_eq!(c.entries[3].0, 0x1_0000_012c);
        assert_eq!(c.levels[0].locate(-1024., -2048.).unwrap().0, 3);
        for end in 0..b.len() {
            assert!(Clipmap::parse(PathBuf::new(), &b[..end], 0x2_0000_0000).is_err());
        }
        assert!(Clipmap::parse(PathBuf::new(), &b, 100).is_err());

        // The current Germany Cold War files use a v4 BC3 tag and may have
        // two extra bytes between the nested index and the first payload.
        b[..4].copy_from_slice(&4u32.to_le_bytes());
        b[16..20].copy_from_slice(b"bc3\x01");
        b.extend_from_slice(&[0, 0]);
        let v4 = Clipmap::parse(PathBuf::new(), &b, 0x2_0000_0000).unwrap();
        assert_eq!(v4.entries, c.entries);
        assert_eq!(v4.levels[0].locate(-1024., -2048.), Some((3, 0, 0)));
        b[16..20].copy_from_slice(b"bc1\x01");
        assert!(Clipmap::parse(PathBuf::new(), &b, 0x2_0000_0000).is_err());
        b[16..20].copy_from_slice(b"bc3\x01");
        b[..4].copy_from_slice(&5u32.to_le_bytes());
        assert!(Clipmap::parse(PathBuf::new(), &b, 0x2_0000_0000).is_err());
    }
}
