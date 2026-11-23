//! Texture access for `vfsTextures/*.zip` of a terrain, read-only: one ZIP member (stored or deflated) and
//! the first mip of a DXT5 (BC3) DDS as RGB. Enough for the satellite scenery; other DDS formats are rejected.

use std::io::{self, Read};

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
    let bad = || io::Error::new(io::ErrorKind::InvalidData, "dds");
    if d.len() < 128 || &d[0..4] != b"DDS " || &d[84..88] != b"DXT5" {
        return Err(bad());
    }
    let (h, w) = (u32le(d, 12) as usize, u32le(d, 16) as usize);
    let (bw, bh) = (w.div_ceil(4), h.div_ceil(4));
    if d.len() < 128 + bw * bh * 16 {
        return Err(bad());
    }
    let mut rgb = vec![0u8; w * h * 3];
    for by in 0..bh {
        for bx in 0..bw {
            let q = 128 + (by * bw + bx) * 16;
            let blk: [u8; 16] = d[q..q + 16].try_into().unwrap();
            let c = crate::clipmap::dxt5_colors(&blk);
            for (k, px) in c.iter().enumerate() {
                let (x, y) = (bx * 4 + k % 4, by * 4 + k / 4);
                if x < w && y < h {
                    rgb[(y * w + x) * 3..(y * w + x) * 3 + 3].copy_from_slice(px);
                }
            }
        }
    }
    Ok((w, h, rgb))
}
