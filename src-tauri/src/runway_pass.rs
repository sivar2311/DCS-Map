//! Runway diffuse pass shared by the live tiles and offline preview.
use dcs_core::runway5::{Kind, Runways};
use dcs_core::runway_material::MaterialTables;
use dcs_core::vfs::{dds_dxt5_rgba, TextureZip};
use std::collections::HashMap;
use std::{io, path::Path, sync::Mutex};

pub struct View {
    pub side: usize,
    pub mpp: f64,
    pub north: f64,
    pub west: f64,
}

struct Mip(usize, usize, Vec<u8>);

impl Mip {
    fn sample(&self, uv: [f64; 2], opaque: bool) -> [f64; 4] {
        let Self(w, h, pixels) = self;
        let x = uv[0].rem_euclid(1.) * *w as f64 - 0.5;
        let y = uv[1].rem_euclid(1.) * *h as f64 - 0.5;
        let (ix, iy) = (x.floor() as isize, y.floor() as isize);
        let (fx, fy) = (x - ix as f64, y - iy as f64);
        let at = |x: isize, y: isize, c| {
            let p = (y.rem_euclid(*h as isize) as usize * w + x.rem_euclid(*w as isize) as usize) * 4;
            let value = pixels[p + c] as f64;
            // Filter onlays in premultiplied space so RGB in transparent
            // atlas texels cannot bleed into visible paint.
            if !opaque && c < 3 { value * (pixels[p + 3] as f64 / 255.) } else { value }
        };
        std::array::from_fn(|c| {
            let a = at(ix, iy, c) * (1. - fx) + at(ix + 1, iy, c) * fx;
            let b = at(ix, iy + 1, c) * (1. - fx) + at(ix + 1, iy + 1, c) * fx;
            a * (1. - fy) + b * fy
        })
    }
}

fn raster(
    rgba: &mut [u8],
    side: usize,
    mut p: [[f64; 2]; 3],
    mut uv: [[f64; 2]; 3],
    mips: &[Mip],
    opaque: bool,
) {
    let cross = |a: [f64; 2], b: [f64; 2]| a[0] * b[1] - a[1] * b[0];
    let sub = |a: [f64; 2], b: [f64; 2]| [a[0] - b[0], a[1] - b[1]];
    let mut det = cross(sub(p[1], p[0]), sub(p[2], p[0]));
    if !det.is_finite() || det.abs() < 1e-10 {
        return;
    }
    if det < 0. {
        p.swap(1, 2);
        uv.swap(1, 2);
        det = -det;
    }
    let edge = |a, b, q| cross(sub(b, a), sub(q, a));
    // Half-open shared edges prevent double alpha compositing.
    let inside = |e: f64, a: [f64; 2], b: [f64; 2]| {
        e > 0. || (e == 0. && (a[1] < b[1] || (a[1] == b[1] && a[0] > b[0])))
    };
    let d1 = sub(p[1], p[0]);
    let d2 = sub(p[2], p[0]);
    let u1 = sub(uv[1], uv[0]);
    let u2 = sub(uv[2], uv[0]);
    let deriv = |c, x, y| (u1[c] * x + u2[c] * y) / det;
    let lod = (deriv(0, d2[1], -d1[1]) * mips[0].0 as f64)
        .hypot(deriv(1, d2[1], -d1[1]) * mips[0].1 as f64)
        .max(
            (deriv(0, -d2[0], d1[0]) * mips[0].0 as f64)
                .hypot(deriv(1, -d2[0], d1[0]) * mips[0].1 as f64),
        )
        .max(1.)
        .log2()
        .min((mips.len() - 1) as f64);
    let lo = lod as usize;
    let hi = (lo + 1).min(mips.len() - 1);
    let f = lod - lo as f64;
    let bounds = |i: usize| {
        let min = p.iter().map(|q| q[i]).fold(f64::INFINITY, f64::min);
        let max = p.iter().map(|q| q[i]).fold(f64::NEG_INFINITY, f64::max);
        (min.floor() as usize).min(side)..(max.ceil() as usize).min(side)
    };
    for y in bounds(1) {
        for x in bounds(0) {
            let q = [x as f64 + 0.5, y as f64 + 0.5];
            let a = edge(p[1], p[2], q);
            let b = edge(p[2], p[0], q);
            let c = edge(p[0], p[1], q);
            if !inside(a, p[1], p[2]) || !inside(b, p[2], p[0]) || !inside(c, p[0], p[1]) {
                continue;
            }
            let t = std::array::from_fn(|i| (a * uv[0][i] + b * uv[1][i] + c * uv[2][i]) / det);
            let s0 = mips[lo].sample(t, opaque);
            let s1 = if lo == hi { s0 } else { mips[hi].sample(t, opaque) };
            let s: [f64; 4] = std::array::from_fn(|i| s0[i] * (1. - f) + s1[i] * f);
            let dst = &mut rgba[(y * side + x) * 4..][..4];
            let alpha = if opaque { 1. } else { s[3] / 255. };
            // The preview buffer is straight RGBA, including the uncovered terrain pixels.
            let old = dst[3] as f64 / 255.;
            let out = alpha + old * (1. - alpha);
            if out == 0. {
                continue;
            }
            for i in 0..3 {
                dst[i] = ((s[i] + dst[i] as f64 * old * (1. - alpha)) / out).round() as u8;
            }
            dst[3] = (255. * out).round() as u8;
        }
    }
}

fn child(root: &Path, name: &str) -> io::Result<std::path::PathBuf> {
    std::fs::read_dir(root)?
        .filter_map(Result::ok)
        .find(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(name))
        .map(|e| e.path())
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, name.to_owned()))
}

pub struct RunwayPass {
    runways: Runways,
    tables: MaterialTables,
    archive: std::path::PathBuf,
    textures: Mutex<HashMap<String, Vec<Mip>>>,
}

impl RunwayPass {
    pub fn open(terrain: &Path) -> Result<Self, Box<dyn std::error::Error>> {
        let name = terrain
            .file_name()
            .ok_or("missing terrain name")?
            .to_string_lossy();
        let runways = Runways::open(&child(
            &child(terrain, "surface")?,
            &format!("{name}.surface5"),
        )?)?;
        let tables = runways.material_tables()?;
        let archive = child(&child(terrain, "vfsTextures")?, "Fabric.zip")?;
        Ok(Self {
            runways,
            tables,
            archive,
            textures: Mutex::new(HashMap::new()),
        })
    }

    pub fn draw(&self, view: View, rgba: &mut [u8]) -> usize {
        let runways = &self.runways;
        let project = |(x, z)| [(z - view.west) / view.mpp, (view.north - x) / view.mpp];
        let mut textures = self.textures.lock().unwrap();
        let mut archive = None;
        let mut count = 0;
        for kind in [Kind::Pavement, Kind::Marks, Kind::Marking] {
            for block in runways.blocks.iter().filter(|b| b.kind == kind) {
                let [x0, z0, x1, z1] = block.bbox;
                let [l, t] = project((x1, z0));
                let [r, b] = project((x0, z1));
                if l >= view.side as f64 || t >= view.side as f64 || r <= 0. || b <= 0. {
                    continue;
                }
                let vertices: Vec<_> = (0..runways.vertex_count(block))
                    .map(|i| runways.diffuse_vertex(&self.tables, block, i))
                    .collect();
                runways.indexed_triangles(block, |indices, points| {
                    let [Some((_, a, _, u)), Some((_, b, _, v)), Some((_, c, _, w))] =
                        indices.map(|i| vertices[i])
                    else {
                        return;
                    };
                    if a != b || a != c {
                        return;
                    }
                    if !textures.contains_key(a) && textures.len() >= 16 {
                        textures.clear();
                    }
                    let mips = textures.entry(a.to_owned()).or_insert_with(|| {
                        archive
                            .get_or_insert_with(|| TextureZip::open(&self.archive).ok())
                            .as_ref()
                            .and_then(|zip| {
                                zip.member_with_limit(&format!("{}.dds", a.to_ascii_lowercase()), 2 * 1024 * 1024).ok()
                            })
                            .map(|dds| {
                                (0..=14)
                                    .map_while(|mip| {
                                        dds_dxt5_rgba(&dds, mip)
                                            .ok()
                                            .map(|(w, h, data)| Mip(w, h, data))
                                    })
                                    .collect::<Vec<_>>()
                            })
                            .unwrap_or_default()
                    });
                    if mips.is_empty() {
                        return;
                    }
                    raster(
                        rgba,
                        view.side,
                        points.map(project),
                        [u, v, w],
                        mips,
                        kind == Kind::Pavement,
                    );
                    count += 1;
                });
            }
        }
        count
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn onlay_filter_ignores_rgb_in_transparent_texels() {
        let mip = Mip(2, 1, vec![255, 255, 255, 255, 0, 255, 0, 0]);
        assert_eq!(mip.sample([0.5, -98.], false), [127.5; 4]);
        assert_eq!(mip.sample([0.5, -98.], true), [127.5, 255., 127.5, 127.5]);
    }

    #[test]
    fn shared_edge_blends_onlay_only_once() {
        let mut image = [0; 16];
        let mip = [Mip(1, 1, vec![255, 255, 255, 128])];
        raster(
            &mut image,
            2,
            [[0., 0.], [2., 0.], [2., 2.]],
            [[0.; 2]; 3],
            &mip,
            false,
        );
        raster(
            &mut image,
            2,
            [[0., 0.], [2., 2.], [0., 2.]],
            [[0.; 2]; 3],
            &mip,
            false,
        );
        assert_eq!(
            image,
            [255, 255, 255, 128, 255, 255, 255, 128, 255, 255, 255, 128, 255, 255, 255, 128]
        );
    }
}
