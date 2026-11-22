//! Render the actual SAT sampler without a webview.
//! cargo run --example satellite_preview -- <terrain> <output.png> <zoom> <tx> <ty> [tiles]
//! Tile coordinates use the viewer's Leaflet CRS.Simple scheme.
#[allow(dead_code)]
#[path = "../src/satellite.rs"]
mod satellite;
#[allow(dead_code)]
#[path = "../src/scenery.rs"]
mod scenery;
#[allow(dead_code)]
#[path = "../src/render.rs"]
mod render;

use std::fs::File;
use std::io::BufWriter;
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let a: Vec<_> = std::env::args().collect();
    if a.len() < 6 {
        return Err("usage: satellite_preview <terrain> <output.png> <zoom> <tx> <ty> [tiles]".into());
    }
    let zoom: u32 = a[3].parse()?;
    let tx: i64 = a[4].parse()?;
    let ty: i64 = a[5].parse()?;
    let tiles: usize = a.get(6).map(|s| s.parse()).transpose()?.unwrap_or(1);
    if zoom > 15 || !(1..=16).contains(&tiles) { return Err("invalid zoom or tile count".into()); }
    let mpp = 8192. / (1u64 << zoom) as f64;
    let side = tiles * 256;
    let now = std::time::Instant::now();
    let sat = satellite::Satellite::open(Path::new(&a[1]));
    if !sat.available() { return Err("no supported clipmaps".into()); }
    let scenery = if std::env::var_os("NO_SCENERY").is_some() { None } else { scenery::Scenery::open(Path::new(&a[1])) };
    let surface = scenery.as_ref().and_then(|_| {
        let t = Path::new(&a[1]);
        let n = t.file_name()?.to_str()?;
        dcs_core::surface::Surface::open(t.join("surface").join(format!("{n}.surface5")).to_str()?).ok()
    });
    let indexed = now.elapsed();
    let mut rgb = vec![0; side * side * 4];
    for r in 0..tiles {
        for c in 0..tiles {
            let x1 = -(ty + r as i64) as f64 * 256. * mpp;
            let z0 = (tx + c as i64) as f64 * 256. * mpp;
            let mut p = sat.render(x1 - 256. * mpp, z0, x1, z0 + 256. * mpp, mpp);
            if let Some(sc) = &scenery {
                let mut pm = tiny_skia::Pixmap::from_vec(p, tiny_skia::IntSize::from_wh(256, 256).unwrap()).unwrap();
                let pave = surface.as_ref().and_then(|sf| render::pavement_path(sf, &[], zoom, tx + c as i64, ty + r as i64));
                let forest = surface.as_ref().and_then(|sf| render::forest_path(sf, zoom, tx + c as i64, ty + r as i64));
                sc.draw(&mut pm, pave.as_ref(), forest.as_ref(), x1 - 256. * mpp, z0, x1, z0 + 256. * mpp, mpp);
                p = pm.take();
            }
            for row in 0..256 {
                let dst = ((r * 256 + row) * side + c * 256) * 4;
                rgb[dst..dst + 1024].copy_from_slice(&p[row * 1024..(row + 1) * 1024]);
            }
        }
    }
    let missing = rgb.chunks_exact(4).filter(|p| p[3] == 0).count();
    let mut encoder = png::Encoder::new(BufWriter::new(File::create(&a[2])?), side as u32, side as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header()?.write_image_data(&rgb)?;
    println!("{}x{} mpp={} indexed={:?} total={:?} missing={}", side, side, mpp, indexed, now.elapsed(), missing);
    Ok(())
}
