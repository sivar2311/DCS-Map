//! DCS virtual-texture v4 land index and seasonal BC3 DDS pages.

use crate::vfs::{dds_dxt5_mip, TextureZip};
use std::collections::{BTreeMap, HashMap};
use std::io;
use std::path::{Path, PathBuf};

pub const PAGE_PX: usize = 256;
pub const LAST_MIP: usize = 8;

pub struct VirtualTexture {
    zip: TextureZip,
    pub levels: Vec<Level>,
    names: Vec<String>,
}

pub struct Level {
    pub span: f64,
    pages: HashMap<(i32, i32), usize>,
}

impl Level {
    /// Find a page and its original DDS pixel coordinates (columns north, rows east).
    pub fn locate(&self, x: f64, z: f64, size: usize) -> Option<(usize, usize, usize)> {
        let (x, z) = (x / self.span, z / self.span);
        let (tx, tz) = (x.floor(), z.floor());
        let &entry = self.pages.get(&(tx as i32, tz as i32))?;
        let col = (((x - tx) * size as f64) as usize).min(size - 1);
        let row = (((z - tz) * size as f64) as usize).min(size - 1);
        Some((entry, col, row))
    }
}

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "unsupported virtual texture index")
}

fn child(root: &Path, name: &str) -> Option<PathBuf> {
    std::fs::read_dir(root).ok()?.filter_map(Result::ok)
        .find(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(name)).map(|e| e.path())
}

impl VirtualTexture {
    pub fn open(root: &Path) -> io::Result<Option<Self>> {
        let Some(index) = child(root, "VirtualTextures").and_then(|p| child(&p, "colortexture.vti"))
            else { return Ok(None) };
        if std::fs::metadata(&index)?.len() > 16 * 1024 * 1024 { return Err(invalid()); }
        let b = std::fs::read(index)?;
        let (mut levels, names) = parse(&b)?;
        let archive = child(root, "vfsTextures").and_then(|p| child(&p, "LandTexturesSummer.zip"))
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "LandTexturesSummer.zip"))?;
        let zip = TextureZip::open(&archive)?;
        for level in &mut levels {
            level.pages.retain(|_, id| zip.contains(&names[*id]));
        }
        levels.retain(|l| !l.pages.is_empty());
        Ok((!levels.is_empty()).then_some(Self { zip, levels, names }))
    }

    pub fn pixels(&self, entry: usize, mip: usize) -> io::Result<Vec<u8>> {
        if mip > LAST_MIP { return Err(invalid()); }
        let dds = self.zip.member(self.names.get(entry).ok_or_else(invalid)?)?;
        let (w, h, rgb) = dds_dxt5_mip(&dds, mip)?;
        let size = PAGE_PX >> mip;
        if w != size || h != size { return Err(invalid()); }
        Ok(rgb)
    }
}

fn parse(b: &[u8]) -> io::Result<(Vec<Level>, Vec<String>)> {
    let word = |p| -> io::Result<u32> {
        Ok(u32::from_le_bytes(b.get(p..p + 4).ok_or_else(invalid)?.try_into().unwrap()))
    };
    // v4 land/sea BC3 layout: fixed header followed by a dense page lookup,
    // then a count and variable-length records. The lookup isn't needed here.
    if b.get(36..61) != Some(b"lVirtualTextureIndexFile4") || b.get(110..113) != Some(b"bc3") {
        return Err(invalid());
    }
    let lookup = word(172)? as usize;
    let mut p = lookup.checked_mul(4).and_then(|n| n.checked_add(176)).ok_or_else(invalid)?;
    let count = word(p)? as usize;
    if !(1..=262_144).contains(&count) { return Err(invalid()); }
    p += 4;
    let mut names = Vec::new();
    let mut levels = BTreeMap::<u32, Level>::new();
    for _ in 0..count {
        if word(p)? != 2 { return Err(invalid()); }
        let len = word(p + 4)? as usize;
        if !(1..=128).contains(&len) { return Err(invalid()); }
        p += 8;
        let name = std::str::from_utf8(b.get(p..p + len).ok_or_else(invalid)?).map_err(|_| invalid())?;
        p += len;
        let (tx, tz) = (word(p)? as i32, word(p + 4)? as i32);
        let coord = |i: usize| word(p + 16 + i * 4).map(|v| f32::from_bits(v) as f64);
        let (x0, z0, x1, z1) = (coord(0)?, coord(2)?, coord(3)?, coord(5)?);
        p += 40;
        if !name.starts_with("land_") || !name.ends_with(".png") { continue; }
        let span = x1 - x0;
        if !(1.0..=1_000_000.0).contains(&span) || span.fract() != 0. || z1 - z0 != span
            || x0 != tx as f64 * span || z0 != tz as f64 * span { return Err(invalid()); }
        let level = levels.entry(span as u32).or_insert_with(|| Level { span, pages: HashMap::new() });
        if level.pages.insert((tx, tz), names.len()).is_some() { return Err(invalid()); }
        names.push(format!("{name}.dds"));
    }
    Ok((levels.into_values().collect(), names))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn index() -> Vec<u8> {
        let mut b = vec![0; 176];
        b[36..61].copy_from_slice(b"lVirtualTextureIndexFile4");
        b[110..113].copy_from_slice(b"bc3");
        b[172..176].copy_from_slice(&1u32.to_le_bytes());
        let name = b"land_39_-1_-2.png";
        for v in [0u32, 1, 2, name.len() as u32] { b.extend(v.to_le_bytes()); }
        b.extend(name);
        for v in [-1i32, -2, 0, 0] { b.extend(v.to_le_bytes()); }
        for v in [-9828f32, 0., -19656., 0., 9828., -9828.] { b.extend(v.to_le_bytes()); }
        b
    }

    #[test]
    fn signed_bounds_and_dds_axes() {
        let (levels, names) = parse(&index()).unwrap();
        assert_eq!(names, ["land_39_-1_-2.png.dds"]);
        assert_eq!(levels[0].locate(-9828., -19656., 256), Some((0, 0, 0)));
        assert_eq!(levels[0].locate(-1., -19656., 256), Some((0, 255, 0)));
        assert_eq!(levels[0].locate(-9828., -9829., 256), Some((0, 0, 255)));
        assert_eq!(levels[0].locate(0., -19656., 256), None);
        assert_eq!(levels[0].locate(-9828.1, -19656., 256), None);
    }

    #[test]
    fn rejects_truncated_and_misaligned_bounds() {
        let mut b = index();
        assert!(parse(&b[..b.len() - 1]).is_err());
        let last = b.len() - 4;
        b[last..].copy_from_slice(&0f32.to_le_bytes());
        assert!(parse(&b).is_err());
    }
}
