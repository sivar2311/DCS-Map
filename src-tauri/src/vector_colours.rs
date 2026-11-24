//! Regional colours sampled from DCS ground imagery, applied to terrain geometry.
use crate::{render, satellite::Satellite};
use dcs_core::surface::Surface;
use std::{collections::HashMap, sync::Mutex};

const ZOOM: u32 = 7;
const SPAN: f64 = 16384.;
const BASE: [[f64; 3]; 6] = [
    [65., 94., 104.],
    [122., 121., 113.],
    [75., 97., 63.],
    [119., 111., 98.],
    [116., 126., 89.],
    [133., 140., 101.],
];
type Palette = [[f64; 3]; 6];
#[derive(Default)]
pub struct Colours(Mutex<HashMap<(i64, i64), Palette>>);

impl Colours {
    fn palette(&self, s: &Surface, sat: &Satellite, key: (i64, i64)) -> Palette {
        if let Some(p) = self.0.lock().unwrap().get(&key).copied() {
            return p;
        }
        let (x0, z0, x1, z1, m) = render::tile_box(ZOOM, key.0, key.1);
        let ground = sat.render(x0, z0, x1, z1, m);
        let mask = render::render_tile(s, &[], "vector-palette-mask", ZOOM, key.0, key.1).0;
        let mut sums = [[0u64; 3]; 6];
        let mut counts = [0u32; 6];
        for (rgb, land) in ground.chunks_exact(4).zip(mask.data().chunks_exact(4)) {
            let i = land[0] as usize;
            if rgb[3] != 255 || land[3] != 255 || !(2..6).contains(&i) {
                continue;
            }
            if *rgb[..3].iter().max().unwrap() < 24 {
                continue;
            }
            counts[i] += 1;
            for c in 0..3 {
                sums[i][c] += u64::from(rgb[c]);
            }
        }
        let mut p = BASE;
        for i in 2..6 {
            let strength = (f64::from(counts[i]) / 64.).min(1.) * if i == 2 { 0.52 } else { 0.8 };
            if counts[i] == 0 {
                continue;
            }
            for c in 0..3 {
                let sampled = (sums[i][c] as f64 / f64::from(counts[i]) * 1.1).min(255.);
                p[i][c] = BASE[i][c] * (1. - strength) + sampled * strength;
            }
        }
        let mut cache = self.0.lock().unwrap();
        if cache.len() >= 512 {
            cache.clear();
        }
        cache.insert(key, p);
        p
    }

    pub fn tile(
        &self,
        s: &Surface,
        grass: &[[f64; 4]],
        sat: &Satellite,
        z: u32,
        x: i64,
        y: i64,
    ) -> (tiny_skia::Pixmap, render::Stats) {
        if z < 6 || !sat.available() {
            return render::render_tile(s, grass, "vectorsat", z, x, y);
        }
        let (mut mask, stats) = render::render_tile(s, grass, "vector-palette-mask", z, x, y);
        let (_, west, north, _, m) = render::tile_box(z, x, y);
        let mut palettes = HashMap::new();
        for (i, pixel) in mask.data_mut().chunks_exact_mut(4).enumerate() {
            if pixel[3] == 0 {
                continue;
            }
            let class = pixel[0] as usize;
            let h = if class == 0 {
                1.
            } else {
                0.78 + 0.22 * f64::from(pixel[1]) / 100.
            };
            let mut colour = BASE[class];
            if class >= 2 {
                let gx = (west + (i % 256) as f64 * m + 0.5 * m) / SPAN - 0.5;
                let gy = (-north + (i / 256) as f64 * m + 0.5 * m) / SPAN - 0.5;
                let (ix, iy) = (gx.floor() as i64, gy.floor() as i64);
                let (fx, fy) = (gx - ix as f64, gy - iy as f64);
                colour = [0.; 3];
                for (dx, wx) in [(0, 1. - fx), (1, fx)] {
                    for (dy, wy) in [(0, 1. - fy), (1, fy)] {
                        let key = (ix + dx, iy + dy);
                        let p = palettes
                            .entry(key)
                            .or_insert_with(|| self.palette(s, sat, key));
                        for c in 0..3 {
                            colour[c] += p[class][c] * wx * wy;
                        }
                    }
                }
            }
            for c in 0..3 {
                pixel[c] = (colour[c] * h).clamp(0., 255.) as u8;
            }
        }
        (mask, stats)
    }
}
