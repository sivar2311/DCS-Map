//! Render the actual SAT sampler without a webview.
//! cargo run --example satellite_preview -- <terrain> <output.png> <zoom> <tx> <ty> [tiles] [--runway-materials]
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
#[path = "../src/runway_pass.rs"]
mod runway_pass;
#[path = "../src/object_pass.rs"]
mod object_pass;
#[path = "../src/vector_colours.rs"]
mod vector_colours;

use std::fs::File;
use std::io::BufWriter;
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut a: Vec<_> = std::env::args().collect();
    if a.len() == 3 && a[2] == "--clipmap-inventory" {
        println!("{}", serde_json::to_string(&satellite::Satellite::open(Path::new(&a[1])).clipmap_inventory())?);
        return Ok(());
    }
    let clip = std::env::var("PREVIEW_CLIPMAP").ok().map(|s| -> Result<_, Box<dyn std::error::Error>> {
        let (source, level) = s.split_once(':').ok_or("expected PREVIEW_CLIPMAP=source:level")?;
        Ok((source.parse::<usize>()?, level.parse::<usize>()?))
    }).transpose()?;
    let objects = a.last().is_some_and(|arg| arg == "--objects");
    if objects { a.pop(); }
    let materials = a.last().is_some_and(|arg| arg == "--runway-materials");
    if materials { a.pop(); }
    if !(6..=7).contains(&a.len()) {
        return Err("usage: satellite_preview <terrain> <output.png> <zoom> <tx> <ty> [tiles] [--runway-materials]".into());
    }
    let zoom: u32 = a[3].parse()?;
    let tx: i64 = a[4].parse()?;
    let ty: i64 = a[5].parse()?;
    let tiles: usize = a.get(6).map(|s| s.parse()).transpose()?.unwrap_or(1);
    if zoom > 21 || !(1..=16).contains(&tiles) { return Err("invalid zoom or tile count".into()); }
    let mpp = 8192. / (1u64 << zoom) as f64;
    let side = tiles * 256;
    let now = std::time::Instant::now();
    let vector = std::env::var_os("PREVIEW_VECTOR_GROUND").is_some();
    let sampled = std::env::var_os("PREVIEW_VECTOR_COLOURS").is_some();
    let colours = vector_colours::Colours::default();
    let sat = satellite::Satellite::open(Path::new(&a[1]));
    if !vector && !sat.available() { return Err("no supported ground imagery".into()); }
    let scenery = if materials || clip.is_some() || std::env::var_os("NO_SCENERY").is_some() { None } else { scenery::Scenery::open(Path::new(&a[1])) };
    let sat_materials = if std::env::var_os("PREVIEW_SAT_MATERIALS").is_some() {
        runway_pass::RunwayPass::open(Path::new(&a[1])).ok()
    } else { None };
    let surface = scenery.as_ref().and_then(|_| {
        let t = Path::new(&a[1]);
        let n = t.file_name()?.to_str()?;
        dcs_core::surface::Surface::open(t.join("surface").join(format!("{n}.surface5")).to_str()?).ok()
    });
    let indexed = now.elapsed();
    if vector && surface.is_none() { return Err("no supported terrain surface".into()); }
    let mut rgb = vec![0; side * side * 4];
    // Offline style experiments only. Keep the live tile renderer unchanged.
    let coarse = std::env::var("PREVIEW_GROUND_ZOOM").ok().and_then(|s| s.parse::<u32>().ok())
        .filter(|&z| z < zoom);
    let areas = std::env::var("PREVIEW_AREAS").unwrap_or_default();
    let towns = if matches!(areas.as_str(), "towns" | "towns-forest") {
        let t = Path::new(&a[1]);
        let name = t.file_name().and_then(|s| s.to_str()).ok_or("missing terrain name")?;
        let preset: serde_json::Value = std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../presets").join(format!("{name}.json"))).ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default();
        let overrides = preset["me_map_layers"].as_object().into_iter().flatten()
            .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_owned()))).collect();
        let path = t.join("map").join(format!("{name}.sup5"));
        Some(dcs_core::sup5::read(path.to_str().ok_or("invalid map path")?, &overrides)?
            .remove("towns").ok_or("no settlement layer")?)
    } else { None };
    let mut parents = std::collections::HashMap::new();
    for r in 0..tiles {
        for c in 0..tiles {
            let x1 = -(ty + r as i64) as f64 * 256. * mpp;
            let z0 = (tx + c as i64) as f64 * 256. * mpp;
            let cx = tx + c as i64;
            let cy = ty + r as i64;
            let mut p = if let Some((source, level)) = clip {
                sat.render_clipmap_level(source, level, x1, z0, mpp).ok_or("invalid clipmap level")?
            } else if vector {
                let sf = surface.as_ref().unwrap();
                if sampled { colours.tile(sf, &[], &sat, zoom, cx, cy).0.take() }
                else { render::render_tile(sf, &[], "vectorsat", zoom, cx, cy).0.take() }
            } else if let Some(z) = coarse {
                let factor = 1i64 << (zoom-z);
                let key = (cx.div_euclid(factor), cy.div_euclid(factor));
                let base = parents.entry(key).or_insert_with(|| {
                    let (a,b,c,d,m) = render::tile_box(z,key.0,key.1);
                    tiny_skia::Pixmap::from_vec(sat.render(a,b,c,d,m), tiny_skia::IntSize::from_wh(256,256).unwrap()).unwrap()
                });
                let mut pm = tiny_skia::Pixmap::new(256,256).unwrap();
                let style = tiny_skia::PixmapPaint { quality: tiny_skia::FilterQuality::Bilinear, ..Default::default() };
                let f = factor as f32;
                pm.draw_pixmap(0, 0, base.as_ref(), &style, tiny_skia::Transform::from_row(
                    f,0.,0.,f,-(cx.rem_euclid(factor) as f32)*256.,-(cy.rem_euclid(factor) as f32)*256.
                ), None);
                pm.take()
            } else { sat.render(x1 - 256. * mpp, z0, x1, z0 + 256. * mpp, mpp) };
            if let Some(towns) = &towns {
                let mask = render::render_overlay(towns, "towns", zoom, cx, cy);
                for (pixel, mask) in p.chunks_exact_mut(4).zip(mask.data().chunks_exact(4)) {
                    if pixel[3] != 255 { continue; }
                    let a = f32::from(mask[3]) * (0.23 / 120.);
                    for (ch, col) in pixel.iter_mut().zip([122., 114., 103.]) {
                        *ch = (f32::from(*ch) * (1. - a) + col * a).round() as u8;
                    }
                }
            }
            if let Some(sc) = &scenery {
                let mut pm = tiny_skia::Pixmap::from_vec(p, tiny_skia::IntSize::from_wh(256, 256).unwrap()).unwrap();
                let pave = surface.as_ref().and_then(|sf| render::pavement_path(sf, &[], zoom, tx + c as i64, ty + r as i64));
                let forest = surface.as_ref().and_then(|sf| render::forest_path(sf, zoom, tx + c as i64, ty + r as i64));
                if let Some(f) = forest.as_ref().filter(|_| areas == "towns-forest" && mpp <= scenery::MAX_MPP) {
                    let mut paint = tiny_skia::Paint::default();
                    paint.set_color_rgba8(34, 61, 31, 105);
                    pm.fill_path(f, &paint, tiny_skia::FillRule::Winding, tiny_skia::Transform::identity(), None);
                }
                sc.draw(&mut pm, pave.as_ref(), forest.as_ref(), x1 - 256. * mpp, z0, x1, z0 + 256. * mpp, mpp, |pm| {
                    sat_materials.as_ref().is_some_and(|p| p.draw(runway_pass::View {
                        side: 256, mpp, north: x1, west: z0,
                    }, pm.data_mut()) > 0)
                });
                p = pm.take();
            }
            for row in 0..256 {
                let dst = ((r * 256 + row) * side + c * 256) * 4;
                rgb[dst..dst + 1024].copy_from_slice(&p[row * 1024..(row + 1) * 1024]);
            }
        }
    }
    if materials {
        let pass = runway_pass::RunwayPass::open(Path::new(&a[1]))?;
        let count = pass.draw(runway_pass::View {
            side, mpp, north: -(ty as f64) * 256. * mpp, west: tx as f64 * 256. * mpp,
        }, &mut rgb);
        println!("Runway material pass: {count} triangle candidates");
    }
    if objects {
        let pass = object_pass::Objects::open(Path::new(&a[1])).ok_or("could not open scene")?;
        let count = pass.draw(&runway_pass::View {
            side, mpp, north: -(ty as f64) * 256. * mpp, west: tx as f64 * 256. * mpp,
        }, &mut rgb);
        println!("Object pass: {count} triangles contributed pixels");
    }
    let missing = rgb.chunks_exact(4).filter(|p| p[3] == 0).count();
    let mut encoder = png::Encoder::new(BufWriter::new(File::create(&a[2])?), side as u32, side as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header()?.write_image_data(&rgb)?;
    println!("{}x{} mpp={} indexed={:?} total={:?} missing={}", side, side, mpp, indexed, now.elapsed(), missing);
    Ok(())
}
