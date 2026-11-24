//! Read-only ground imagery catalogue and bounded decoded-tile cache.
//! Default-season directories only; imagery is an opaque ground layer, not the
//! Mission Editor's additional surface materials, water shader or 3D objects.

use dcs_core::clipmap::Clipmap;
use dcs_core::virtual_texture::{VirtualTexture, LAST_MIP, PAGE_PX};
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

const CACHE_BYTES: usize = 32 * 1024 * 1024;
type Key = (usize, usize); // clipmap source or virtual mip, entry
type Pixels = Option<Arc<[u8]>>;

#[derive(Default)]
struct Cache {
    tiles: HashMap<Key, Pixels>,
    order: VecDeque<Key>,
    bytes: usize,
}

impl Cache {
    fn insert(&mut self, key: Key, pixels: Pixels) {
        if self.tiles.contains_key(&key) { return; }
        self.bytes += pixels.as_ref().map_or(0, |p| p.len());
        self.order.push_back(key);
        self.tiles.insert(key, pixels);
        while self.bytes > CACHE_BYTES || self.tiles.len() > 512 {
            if let Some(old) = self.order.pop_front() {
                if let Some(Some(p)) = self.tiles.remove(&old) { self.bytes -= p.len(); }
            }
        }
    }
}

#[derive(Default)]
pub struct Satellite {
    sources: Vec<Clipmap>,
    virtual_texture: Option<VirtualTexture>,
    cache: Mutex<Cache>,
}

fn children(path: &Path) -> Vec<PathBuf> {
    let mut paths: Vec<_> = std::fs::read_dir(path).into_iter().flatten()
        .filter_map(Result::ok).map(|e| e.path()).collect();
    paths.sort();
    paths
}

fn named_dir(path: &Path, name: &str) -> Option<PathBuf> {
    children(path).into_iter().find(|p| p.is_dir()
        && p.file_name().is_some_and(|s| s.to_string_lossy().eq_ignore_ascii_case(name)))
}

impl Satellite {
    pub fn open(terrain: &Path) -> Self {
        let mut out = Self::default();
        let root = named_dir(terrain, "clipmaps").and_then(|p| named_dir(&p, "colortexture"));
        for dir in root.into_iter().flat_map(|p| children(&p)) {
            let name = dir.file_name().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
            // Seasonal siblings such as 4m(winter) must not overlap the default set.
            if !name.strip_suffix('m').is_some_and(|s| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit())) {
                continue;
            }
            for file in children(&dir) {
                if !file.extension().is_some_and(|e| e.to_string_lossy().eq_ignore_ascii_case("clipmap")) { continue; }
                match Clipmap::open(&file) {
                    Ok(c) => out.sources.push(c),
                    Err(e) => eprintln!("clipmap {}: {e}", file.display()),
                }
            }
        }
        if out.sources.is_empty() {
            match VirtualTexture::open(terrain) {
                Ok(source) => out.virtual_texture = source,
                Err(e) => eprintln!("virtual texture {}: {e}", terrain.display()),
            }
        }
        out
    }

    pub fn available(&self) -> bool { !self.sources.is_empty() || self.virtual_texture.is_some() }

    fn pixels(&self, key: Key) -> Pixels {
        if let Some(p) = self.cache.lock().unwrap().tiles.get(&key) { return p.clone(); }
        let p = match self.sources[key.0].pixels(key.1) {
            Ok(p) => Some(Arc::from(p)),
            Err(e) => {
                eprintln!("clipmap {} entry {}: {e}", self.sources[key.0].path.display(), key.1);
                None
            }
        };
        self.cache.lock().unwrap().insert(key, p.clone());
        p
    }

    /// North-up RGBA. Missing imagery stays transparent for the land-use fallback.
    /// Mips avoid decoding fine textures for a distant view. At the same effective
    /// resolution, prefer sources with regional coverage over small detail patches.
    pub fn render(&self, x0: f64, z0: f64, x1: f64, z1: f64, mpp: f64) -> Vec<u8> {
        let mut out = vec![0; 256 * 256 * 4];
        if let Some(source) = &self.virtual_texture {
            self.render_virtual(source, &mut out, x1, z0, mpp);
            return out;
        }
        let mut candidates = Vec::new();
        for (s, source) in self.sources.iter().enumerate() {
            let level = source.levels.iter().rposition(|l| l.resolution <= mpp).unwrap_or(0);
            for (mip, l) in source.levels.iter().enumerate().skip(level) {
                let b = l.extent();
                if b[0] < x1 && b[2] > x0 && b[1] < z1 && b[3] > z0 {
                    candidates.push((s, mip));
                }
            }
        }
        candidates.sort_by(|&(a, la), &(b, lb)| {
            let ar = self.sources[a].levels[la].resolution;
            let br = self.sources[b].levels[lb].resolution;
            // Best available mip <= output resolution, then progressively coarser.
            let rank = |r: f64| if r <= mpp { (0, -r) } else { (1, r) };
            rank(ar).partial_cmp(&rank(br)).unwrap()
                .then_with(|| {
                    let regional = |source: usize, mip: usize| {
                        let level = &self.sources[source].levels[mip];
                        regional_coverage(level.extent(), level.resolution)
                    };
                    regional(b, lb).cmp(&regional(a, la))
                })
                .then_with(|| self.sources[a].res_m.total_cmp(&self.sources[b].res_m))
                .then_with(|| a.cmp(&b))
        });
        self.render_clipmap_levels(out, x1, z0, mpp, candidates)
    }

    #[allow(dead_code)] // used by the offline satellite_preview example
    pub fn clipmap_inventory(&self) -> Vec<(String, Vec<(f64, [f64; 4])>)> {
        self.sources.iter().map(|s| (
            s.path.display().to_string(),
            s.levels.iter().map(|l| (l.resolution, l.extent())).collect()
        )).collect()
    }

    #[allow(dead_code)] // used by the offline satellite_preview example
    pub fn render_clipmap_level(&self, source: usize, level: usize, north: f64, west: f64, mpp: f64) -> Option<Vec<u8>> {
        self.sources.get(source)?.levels.get(level)?;
        Some(self.render_clipmap_levels(vec![0; 256 * 256 * 4], north, west, mpp, [(source, level)]))
    }

    fn render_clipmap_levels(&self, mut out: Vec<u8>, x1: f64, z0: f64, mpp: f64,
                             candidates: impl IntoIterator<Item = (usize, usize)>) -> Vec<u8> {
        let mut filled = 0;
        for (s, mip) in candidates {
            let level = &self.sources[s].levels[mip];
            let bounds = level.extent();
            // Request-local references avoid taking the shared cache lock per pixel.
            let mut tiles = HashMap::new();
            for row in 0..256 {
                let x = x1 - (row as f64 + 0.5) * mpp;
                if x < bounds[0] || x >= bounds[2] { continue; }
                for col in 0..256 {
                    let dst = (row * 256 + col) * 4;
                    if out[dst + 3] != 0 { continue; }
                    let z = z0 + (col as f64 + 0.5) * mpp;
                    let Some((entry, px, pz)) = level.locate(x, z) else { continue };
                    let pixels = tiles.entry(entry).or_insert_with(|| self.pixels((s, entry)));
                    if let Some(p) = pixels {
                        let src = (pz * level.size + px) * 3;
                        out[dst..dst + 3].copy_from_slice(&p[src..src + 3]);
                        out[dst + 3] = 255;
                        filled += 1;
                    }
                }
            }
            if filled == 256 * 256 { break; }
        }
        out
    }

    fn render_virtual(&self, source: &VirtualTexture, out: &mut [u8], x1: f64, z0: f64, mpp: f64) {
        // At overview zooms prefer the larger, lower-resolution pages. At close
        // zooms the smaller pages provide more detail where they cover the ground.
        let preferred = source.levels.iter().rposition(|l| l.span / PAGE_PX as f64 <= mpp)
            .unwrap_or(0);
        let order = (preferred..source.levels.len()).chain((0..preferred).rev());
        let mut filled = 0;
        for i in order {
            let level = &source.levels[i];
            let mip = ((mpp * PAGE_PX as f64 / level.span).log2().floor() as usize).min(LAST_MIP);
            let size = PAGE_PX >> mip;
            let mut tiles = HashMap::new();
            for row in 0..256 {
                let x = x1 - (row as f64 + 0.5) * mpp;
                for col in 0..256 {
                    let dst = (row * 256 + col) * 4;
                    if out[dst + 3] != 0 { continue; }
                    let z = z0 + (col as f64 + 0.5) * mpp;
                    let Some((entry, px, py)) = level.locate(x, z, size) else { continue };
                    let pixels = tiles.entry(entry).or_insert_with(|| {
                        let key = (mip, entry);
                        if let Some(p) = self.cache.lock().unwrap().tiles.get(&key) { return p.clone(); }
                        let p = source.pixels(entry, mip).ok().map(Arc::from);
                        self.cache.lock().unwrap().insert(key, p.clone());
                        p
                    });
                    if let Some(p) = pixels {
                        let src = (py * size + px) * 3;
                        out[dst..dst + 3].copy_from_slice(&p[src..src + 3]);
                        out[dst + 3] = 255;
                        filled += 1;
                    }
                }
            }
            if filled == 256 * 256 { break; }
        }
    }
}

/// World-space rule: never rank based on the current viewer tile's intersection.
/// The same source wins on either side of a viewer tile boundary.
fn regional_coverage([south, west, north, east]: [f64; 4], resolution: f64) -> bool {
    let span = (1024. * resolution).clamp(16_384., 32_768.);
    north - south >= span && east - west >= span
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let p = std::env::temp_dir().join(format!("dcs-sat-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
            std::fs::create_dir_all(&p).unwrap();
            Self(p)
        }

        fn source(&self, dir: &str, resolution: f32, colors: &[u16], corrupt: bool) {
            let root = self.0.join("Clipmaps/colortexture").join(dir);
            std::fs::create_dir_all(&root).unwrap();
            let mut b = Vec::new();
            for v in [3, resolution.to_bits(), 4, 3, 20144994, colors.len() as u32] { b.extend(v.to_le_bytes()); }
            let mut offsets = Vec::new();
            let mut payloads = Vec::new();
            for (mip, &color) in colors.iter().enumerate() {
                let n = 1u32 << (colors.len() - mip - 1);
                for v in [1, 0, 0, 4, n] { b.extend(v.to_le_bytes()); }
                for _ in 0..n {
                    b.extend(n.to_le_bytes());
                    for _ in 0..n {
                        b.extend(1u32.to_le_bytes());
                        offsets.push(b.len());
                        b.extend(0u64.to_le_bytes());
                        let mut raw = [0u8; 16];
                        raw[..2].fill(255);
                        raw[8..10].copy_from_slice(&color.to_le_bytes());
                        // Independent zlib fixture: one stored DEFLATE block + Adler-32.
                        let mut z = vec![0x78, 0x01, 0x01, 16, 0, 0xef, 0xff];
                        z.extend(raw);
                        let (mut a, mut sum) = (1u32, 0u32);
                        for v in raw { a = (a + v as u32) % 65521; sum = (sum + a) % 65521; }
                        z.extend(((sum << 16) | a).to_be_bytes());
                        payloads.push(z);
                    }
                }
            }
            for (offset, z) in offsets.into_iter().zip(payloads) {
                let ptr = b.len() as u64;
                b[offset..offset + 8].copy_from_slice(&ptr.to_le_bytes());
                b.extend((if corrupt { 0 } else { z.len() as u32 }).to_le_bytes());
                b.extend(z);
            }
            std::fs::write(root.join("arbitrary-name.clipmap"), b).unwrap();
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
    }

    fn sample(s: &Satellite, x: f64, z: f64, mpp: f64) -> Vec<u8> {
        let x1 = x + 0.5 * mpp;
        let z0 = z - 0.5 * mpp;
        s.render(x1 - 256. * mpp, z0, x1, z0 + 256. * mpp, mpp)[..4].to_vec()
    }

    #[test]
    fn mip_selection_sparse_fallback_and_missing_coverage() {
        let f = Fixture::new();
        f.source("1m", 1., &[0xf800, 0x07e0], false);
        f.source("4m", 4., &[0x001f], false);
        let s = Satellite::open(&f.0);
        assert!(s.available());
        assert_eq!(sample(&s, 1., 1., 0.25), [255, 0, 0, 255]);
        assert_eq!(sample(&s, 1., 1., 2.), [0, 255, 0, 255]);
        assert_eq!(sample(&s, 1., 1., 8.), [0, 0, 255, 255]);
        assert_eq!(sample(&s, 10., 10., 1.), [0, 0, 255, 255]);
        assert_eq!(sample(&s, 100., 100., 1.), [0, 0, 0, 0]);
    }

    #[test]
    fn corrupt_fine_tile_falls_back_and_seasons_do_not_mix() {
        let f = Fixture::new();
        f.source("1m", 1., &[0xf800], true);
        f.source("1m(winter)", 1., &[0xffff], false);
        f.source("4m", 4., &[0x001f], false);
        let s = Satellite::open(&f.0);
        assert_eq!(s.sources.len(), 2);
        assert_eq!(sample(&s, 1., 1., 1.), [0, 0, 255, 255]);
        assert!(s.cache.lock().unwrap().tiles.values().any(Option::is_none));
    }

    #[test]
    fn corrupt_entry_can_use_the_same_files_coarser_mip() {
        let f = Fixture::new();
        f.source("1m", 1., &[0xf800, 0x07e0], false);
        let path = f.0.join("Clipmaps/colortexture/1m/arbitrary-name.clipmap");
        let mut b = std::fs::read(&path).unwrap();
        let offset = u64::from_le_bytes(b[52..60].try_into().unwrap()) as usize;
        b[offset..offset + 4].fill(0);
        std::fs::write(path, b).unwrap();
        let s = Satellite::open(&f.0);
        assert_eq!(sample(&s, 1., 1., 0.25), [0, 255, 0, 255]);
    }

    #[test]
    fn decoded_cache_is_bounded() {
        let mut cache = Cache::default();
        for i in 0..40 {
            cache.insert((0, i), Some(Arc::from(vec![0; 1024 * 1024])));
        }
        assert_eq!(cache.bytes, CACHE_BYTES);
        assert_eq!(cache.tiles.len(), 32);
        assert!(!cache.tiles.contains_key(&(0, 0)));
    }
}
