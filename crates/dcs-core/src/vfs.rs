//! Texture access for `vfsTextures/*.zip` of a terrain, read-only: one ZIP member (stored or deflated) and
//! the first mip of a DXT5 (BC3) DDS as RGB. Enough for the satellite scenery; other DDS formats are rejected.

use std::io::{self, Read};

/// Indexed ZIP access for large terrain archives. Only requested members are inflated.
pub struct TextureZip {
    data: memmap2::Mmap,
    entries: std::collections::HashMap<String, (usize, usize, u16, usize)>,
}

impl TextureZip {
    pub fn open(path: &std::path::Path) -> io::Result<Self> {
        let file = std::fs::File::open(path)?;
        // DCS terrain archives are read-only during a viewer session.
        let data = unsafe { memmap2::Mmap::map(&file)? };
        let bad = || io::Error::new(io::ErrorKind::InvalidData, "texture ZIP");
        let end = (data.len().saturating_sub(65_557)..data.len().saturating_sub(21))
            .rev().find(|&p| u32le(&data, p) == 0x0605_4b50
                && p + 22 + u16le(&data, p + 20) as usize == data.len()).ok_or_else(bad)?;
        let mut q = u32le(&data, end + 16) as usize;
        let mut entries = std::collections::HashMap::new();
        for _ in 0..u16le(&data, end + 10) {
            let h = data.get(q..q + 46).ok_or_else(bad)?;
            if u32le(h, 0) != 0x0201_4b50 { return Err(bad()); }
            let nl = u16le(h, 28) as usize;
            let n = data.get(q + 46..q + 46 + nl).ok_or_else(bad)?;
            if let Ok(n) = std::str::from_utf8(n) {
                entries.insert(n.to_ascii_lowercase(), (
                    u32le(h, 42) as usize, u32le(h, 20) as usize, u16le(h, 10), u32le(h, 24) as usize));
            }
            q += 46 + nl + u16le(h, 30) as usize + u16le(h, 32) as usize;
        }
        Ok(Self { data, entries })
    }

    pub fn contains(&self, name: &str) -> bool { self.entries.contains_key(name) }

    /// Bounded read by lowercase member name.
    pub fn member(&self, name: &str) -> io::Result<Vec<u8>> {
        self.member_with_limit(name, 1024 * 1024)
    }

    pub fn member_with_limit(&self, name: &str, limit: usize) -> io::Result<Vec<u8>> {
        let bad = || io::Error::new(io::ErrorKind::InvalidData, "texture ZIP member");
        let &(local, count, method, size) = self.entries.get(name).ok_or_else(bad)?;
        let h = self.data.get(local..local + 30).ok_or_else(bad)?;
        if u32le(h, 0) != 0x0403_4b50 || size > limit { return Err(bad()); }
        let p = local + 30 + u16le(h, 26) as usize + u16le(h, 28) as usize;
        let raw = self.data.get(p..p + count).ok_or_else(bad)?;
        let mut out = Vec::with_capacity(size);
        match method {
            0 if raw.len() == size => out.extend(raw),
            8 => { flate2::read::DeflateDecoder::new(raw).take(size as u64 + 1).read_to_end(&mut out)?; }
            _ => return Err(bad()),
        }
        if out.len() != size { return Err(bad()); }
        Ok(out)
    }
}

fn u16le(b: &[u8], p: usize) -> u16 {
    u16::from_le_bytes([b[p], b[p + 1]])
}
fn u32le(b: &[u8], p: usize) -> u32 {
    u32::from_le_bytes(b[p..p + 4].try_into().unwrap())
}

/// bytes of member `name` (case-insensitive) of the ZIP file at `path`
pub fn zip_member(path: &std::path::Path, name: &str) -> io::Result<Vec<u8>> {
    let z = std::fs::read(path)?;
    let bad = || io::Error::new(io::ErrorKind::InvalidData, "zip");
    // end of central directory
    let eocd = (0..z.len().saturating_sub(21)).rev().take(70_000).find(|&p| u32le(&z, p) == 0x0605_4b50).ok_or_else(bad)?;
    let (n, mut q) = (u16le(&z, eocd + 10) as usize, u32le(&z, eocd + 16) as usize);
    for _ in 0..n {
        if q + 46 > z.len() || u32le(&z, q) != 0x0201_4b50 {
            return Err(bad());
        }
        let method = u16le(&z, q + 10);
        let csize = u32le(&z, q + 20) as usize;
        let (nl, el, cl) = (u16le(&z, q + 28) as usize, u16le(&z, q + 30) as usize, u16le(&z, q + 32) as usize);
        let local = u32le(&z, q + 42) as usize;
        let fname = String::from_utf8_lossy(&z[q + 46..q + 46 + nl]).to_string();
        q += 46 + nl + el + cl;
        if !fname.eq_ignore_ascii_case(name) {
            continue;
        }
        let data = local + 30 + u16le(&z, local + 26) as usize + u16le(&z, local + 28) as usize;
        let raw = z.get(data..data + csize).ok_or_else(bad)?;
        return match method {
            0 => Ok(raw.to_vec()),
            8 => {
                let mut out = Vec::new();
                flate2::read::DeflateDecoder::new(raw).read_to_end(&mut out)?;
                Ok(out)
            }
            _ => Err(bad()),
        };
    }
    Err(io::Error::new(io::ErrorKind::NotFound, name.to_string()))
}

/// first mip of a DXT5 DDS: (width, height, RGB rows top to bottom)
pub fn dds_dxt5_rgb(d: &[u8]) -> io::Result<(usize, usize, Vec<u8>)> {
    dds_dxt5_mip(d, 0)
}

pub(crate) fn dds_dxt5_mip(d: &[u8], mip: usize) -> io::Result<(usize, usize, Vec<u8>)> {
    dds_dxt5::<3>(d, mip)
}

/// Decode the specified BC3 mip, preserving the independent alpha plane.
pub fn dds_dxt5_rgba(d: &[u8], mip: usize) -> io::Result<(usize, usize, Vec<u8>)> {
    dds_dxt5::<4>(d, mip)
}

fn dds_dxt5<const CHANNELS: usize>(d: &[u8], mip: usize) -> io::Result<(usize, usize, Vec<u8>)> {
    let bad = || io::Error::new(io::ErrorKind::InvalidData, "dds");
    if d.len() < 128 || &d[0..4] != b"DDS " || &d[84..88] != b"DXT5" {
        return Err(bad());
    }
    let (mut h, mut w) = (u32le(d, 12) as usize, u32le(d, 16) as usize);
    if !(1..=16384).contains(&w) || !(1..=16384).contains(&h)
        || mip >= (u32le(d, 28).max(1) as usize) || mip > 14 { return Err(bad()); }
    let mut start = 128;
    for _ in 0..mip {
        start += w.div_ceil(4) * h.div_ceil(4) * 16;
        w = (w / 2).max(1);
        h = (h / 2).max(1);
    }
    let (bw, bh) = (w.div_ceil(4), h.div_ceil(4));
    if d.len() < start + bw * bh * 16 {
        return Err(bad());
    }
    let mut pixels = vec![0u8; w * h * CHANNELS];
    for by in 0..bh {
        for bx in 0..bw {
            let q = start + (by * bw + bx) * 16;
            let blk: [u8; 16] = d[q..q + 16].try_into().unwrap();
            let c = crate::clipmap::dxt5_colors(&blk);
            let alpha = if CHANNELS == 4 { dxt5_alpha(&blk) } else { [255; 16] };
            for (k, px) in c.iter().enumerate() {
                let (x, y) = (bx * 4 + k % 4, by * 4 + k / 4);
                if x < w && y < h {
                    let i = (y * w + x) * CHANNELS;
                    pixels[i..i + 3].copy_from_slice(px);
                    if CHANNELS == 4 { pixels[i + 3] = alpha[k]; }
                }
            }
        }
    }
    Ok((w, h, pixels))
}

fn dxt5_alpha(block: &[u8; 16]) -> [u8; 16] {
    let (a, b) = (block[0] as u16, block[1] as u16);
    let mut pal = [block[0], block[1], 0, 0, 0, 0, 0, 255];
    let n = if a > b { 7 } else { 5 };
    for i in 1..n {
        pal[i as usize + 1] = (((n - i) * a + i * b) / n) as u8;
    }
    let bits = u64::from_le_bytes(block[..8].try_into().unwrap()) >> 16;
    std::array::from_fn(|i| pal[((bits >> (3*i)) & 7) as usize])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bc3_alpha_interpolates_both_endpoint_orders() {
        let mut b = [0u8; 16];
        b[0] = 210;
        b[2] = 2 | (7 << 3);
        assert_eq!(dxt5_alpha(&b)[..2], [180, 30]);
        b[0] = 0;
        b[1] = 200;
        b[2] = 2 | (7 << 3);
        assert_eq!(dxt5_alpha(&b)[..2], [40, 255]);
    }
}
