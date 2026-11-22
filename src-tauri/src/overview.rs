//! Overview page of a PDF with several airfields ('PDF (gesamt)'): the whole map in the viewer's chart style with
//! water, roads and borders of the ME map (one raster image per map, made once when the map is read in and again
//! after a DCS update), the airfields of the PDF on top as vector symbols, each linked to its first page (no
//! numbers, no list: the bookmarks name the airfields). An English legend identifies the symbols in use.

use crate::{home, render, MapData};
use serde_json::json;
use std::path::Path;
use tiny_skia::{Pixmap, PixmapPaint, Transform};

/// an airfield on the overview: name, code, symbol kind, DCS x (north), z (east), first page in the PDF (1-based)
pub struct Item {
    pub name: String,
    pub code: Option<String>,
    pub kind: String,
    pub x: f64,
    pub z: f64,
    pub page: usize,
}

/// a link on the overview: rectangle in page pixels (x0, y0, x1, y1), target page (1-based), tooltip
pub type Link = ([f32; 4], usize, String);

const W: f64 = 768.0;
const H: f64 = 1024.0;
const MX0: f64 = 30.0;
const MY0: f64 = 50.0;
const MX1: f64 = 738.0;
/// leave room for the legend between the map and the footer
const MY1: f64 = 936.0;
/// raster resolution over the page pixels (sharp in print and when zooming in)
const RES: f64 = 2.0;
/// ME map layers drawn on the chart style
const LAYERS: [&str; 3] = ["water", "roads", "borders"];
/// part of the stored stamp: a new layout of the overview makes its background again
const LAYOUT: &str = "v4";

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn b64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut o = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        o.push(T[(n >> 18) as usize & 63] as char);
        o.push(T[(n >> 12) as usize & 63] as char);
        o.push(if c.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        o.push(if c.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    o
}

/// symbol of an airfield kind, as in the viewer (navsym.js), centred on (0, 0)
fn symbol(kind: &str) -> String {
    let af = "#1b3f8f";
    match kind {
        "military" => format!(r##"<circle r="6.5" fill="#fff" stroke="{af}" stroke-width="2"/><circle r="2.6" fill="none" stroke="{af}" stroke-width="1.2"/>"##),
        "civil" => {
            let mut s: String = [(0, -8), (0, 8), (-8, 0), (8, 0)].iter().map(|(x, y)| format!(r##"<rect x="{}" y="{}" width="4" height="4" fill="{af}"/>"##, x - 2, y - 2)).collect();
            s += &format!(r##"<circle r="6.5" fill="#fff" stroke="{af}" stroke-width="2.4"/>"##);
            s
        }
        "road" => format!(r##"<rect x="-7" y="-2.5" width="14" height="5" fill="#fff" stroke="{af}" stroke-width="1.6"/>"##),
        "grass" => r##"<circle r="5.5" fill="#dcebc8" stroke="#3d7a2a" stroke-width="1.6"/>"##.into(),
        "heli" => format!(r##"<circle r="6" fill="#fff" stroke="{af}" stroke-width="1.4"/><text y="3.3" text-anchor="middle" font-size="9" font-weight="700" fill="{af}" font-family="Segoe UI">H</text>"##),
        _ => format!(r##"<circle r="5.5" fill="#fff" stroke="{af}" stroke-width="1.6"/>"##),
    }
}

/// Keep the key outside the map so it never covers a symbol or its PDF link.
fn legend(items: &[Item], font: &str) -> Vec<String> {
    const ENTRIES: [(&str, &str); 6] = [
        ("civil", "Civil aerodrome"),
        ("military", "Military aerodrome"),
        ("airfield", "Aerodrome"),
        ("road", "Road strip"),
        ("grass", "Grass strip"),
        ("heli", "Heliport"),
    ];
    ENTRIES.iter().filter(|&&(kind, _)| {
        items.iter().any(|it| {
            it.kind == kind || (kind == "airfield" && !ENTRIES.iter().any(|&(key, _)| it.kind == key))
        })
    }).enumerate().map(|(i, &(kind, label))| {
        let x = 42 + (i % 4) * 175;
        let y = 957 + (i / 4) * 23;
        format!(r#"<g transform="translate({x} {y})">{}<text x="16" y="4" font-family="{font}" font-size="12">{label}</text></g>"#, symbol(kind))
    }).collect()
}

/// the map frame: (north edge x, west edge z, metres per page pixel) for all airfields of the map
fn frame(terrain: &Path) -> Option<(f64, f64, f64)> {
    let (mut x0, mut x1, mut z0, mut z1) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
    for e in std::fs::read_dir(terrain.join("AirfieldsTaxiways")).ok()?.flatten() {
        let p = e.path();
        if p.extension().is_none_or(|x| x != "rn5") {
            continue;
        }
        if let Some(a) = dcs_core::rn5::airfield(&p) {
            x0 = x0.min(a.x);
            x1 = x1.max(a.x);
            z0 = z0.min(a.z);
            z1 = z1.max(a.z);
        }
    }
    if x0 > x1 {
        return None;
    }
    let (fw, fh) = (MX1 - MX0, MY1 - MY0);
    let mpp = ((z1 - z0) / fw).max((x1 - x0) / fh).max(30_000.0 / fw) * 1.12;
    let (cx, cz) = ((x0 + x1) / 2.0, (z0 + z1) / 2.0);
    Some((cx + fh / 2.0 * mpp, cz - fw / 2.0 * mpp, mpp))
}

/// render the background of a map frame: chart style plus ME map layers, RES times the page pixels
fn render_background(md: &MapData, top: f64, left: f64, mpp: f64) -> Vec<u8> {
    let (fw, fh) = (MX1 - MX0, MY1 - MY0);
    let want = mpp / RES;
    let mut zoom = 0u32;
    while zoom < render::MAX_ZOOM && render::mpp(zoom) > want {
        zoom += 1;
    }
    let m = render::mpp(zoom);
    let tile_m = render::TILE as f64 * m;
    let (tx0, tx1) = ((left / tile_m).floor() as i64, ((left + fw * mpp) / tile_m).floor() as i64);
    let (ty0, ty1) = ((-top / tile_m).floor() as i64, ((-(top - fh * mpp)) / tile_m).floor() as i64);
    let (ow, oh) = ((fw * RES).round() as u32, (fh * RES).round() as u32);
    let mut out = Pixmap::new(ow, oh).unwrap();
    out.fill(tiny_skia::Color::WHITE);
    let k = (m / want) as f32;
    let paint = PixmapPaint { quality: tiny_skia::FilterQuality::Bilinear, ..Default::default() };
    let layers = md.layers();
    for tx in tx0..=tx1 {
        for ty in ty0..=ty1 {
            let (tz, tx_) = (tx as f64 * tile_m, -(ty as f64) * tile_m); // tile's west edge (z), north edge (x)
            let tr = Transform::from_row(k, 0.0, 0.0, k, ((tz - left) / want) as f32, ((top - tx_) / want) as f32);
            let (pm, _) = render::render_tile(&md.surface, &md.grass, "chart", zoom, tx, ty);
            out.draw_pixmap(0, 0, pm.as_ref(), &paint, tr, None);
            for l in LAYERS {
                if let Some(layer) = layers.get(l) {
                    let ov = render::render_overlay(layer, l, zoom, tx, ty);
                    out.draw_pixmap(0, 0, ov.as_ref(), &paint, tr, None);
                }
            }
        }
    }
    out.encode_png().unwrap_or_default()
}

/// make the background of the map's overview when missing or outdated (stamp of the terrain files)
pub fn ensure_background(md: &MapData, name: &str, stamp: &str) -> Result<(), String> {
    let d = home::data_dir(name);
    let (jf, pf) = (d.join("overview.json"), d.join("overview.png"));
    let old: Option<serde_json::Value> = std::fs::read(&jf).ok().and_then(|b| serde_json::from_slice(&b).ok());
    let stamp = format!("{stamp}-{LAYOUT}");
    if pf.exists() && old.as_ref().and_then(|v| v.get("stamp")).and_then(|v| v.as_str()) == Some(stamp.as_str()) {
        return Ok(());
    }
    let (top, left, mpp) = frame(&md.dir).ok_or("no airfields")?;
    let png = render_background(md, top, left, mpp);
    std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    std::fs::write(&pf, png).map_err(|e| e.to_string())?;
    std::fs::write(&jf, serde_json::to_string_pretty(&json!({"stamp": stamp, "top": top, "left": left, "mpp": mpp})).unwrap()).map_err(|e| e.to_string())
}

/// the overview page as SVG (768 x 1024 px, like the sheets) and its links
pub fn overview_svg(md: &MapData, name: &str, year: i32, items: &[Item]) -> Result<(String, Vec<Link>), String> {
    let d = home::data_dir(name);
    let current = std::fs::read(d.join("overview.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .and_then(|v| v.get("stamp").and_then(|s| s.as_str()).map(|s| s.ends_with(LAYOUT)))
        .unwrap_or(false);
    if !d.join("overview.png").exists() || !current {
        ensure_background(md, name, &crate::extract_bg::stamp(&md.dir, name))?;
    }
    let geo: serde_json::Value = serde_json::from_slice(&std::fs::read(d.join("overview.json")).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let g = |k: &str| geo.get(k).and_then(|v| v.as_f64()).unwrap_or(0.0);
    let (top, left, mpp) = (g("top"), g("left"), g("mpp"));
    let png = std::fs::read(d.join("overview.png")).map_err(|e| e.to_string())?;
    let px = |it: &Item| (MX0 + (it.z - left) / mpp, MY0 + (top - it.x) / mpp);
    let font = "Segoe UI, Arial, Helvetica, sans-serif";
    let mut links: Vec<Link> = vec![];
    let mut o = vec![
        format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{H}" viewBox="0 0 {W} {H}">"#),
        format!(r##"<rect width="{W}" height="{H}" fill="#fff"/>"##),
        format!(r#"<text x="30" y="42" font-family="{font}" font-size="13">OVERVIEW · {} AERODROMES</text>"#, items.len()),
        format!(r#"<text x="738" y="42" font-family="{font}" font-size="13" text-anchor="end">DCS {} ({year})</text>"#, esc(name)),
        format!(r#"<image x="{MX0}" y="{MY0}" width="{}" height="{}" preserveAspectRatio="none" href="data:image/png;base64,{}"/>"#, MX1 - MX0, MY1 - MY0, b64(&png)),
        format!(r#"<clipPath id="ovf"><rect x="{MX0}" y="{MY0}" width="{}" height="{}"/></clipPath><g clip-path="url(#ovf)">"#, MX1 - MX0, MY1 - MY0),
    ];
    // symbols, each linked to the airfield's first page
    for it in items {
        let (x, y) = px(it);
        o.push(format!(r#"<g transform="translate({x:.1} {y:.1})">{}</g>"#, symbol(&it.kind)));
        let tip = match &it.code { Some(c) => format!("{} {c}", it.name), None => it.name.clone() };
        links.push(([(x - 9.0) as f32, (y - 9.0) as f32, (x + 9.0) as f32, (y + 9.0) as f32], it.page, tip));
    }
    o.push("</g>".into());
    o.push(format!(r##"<rect x="{MX0}" y="{MY0}" width="{}" height="{}" fill="none" stroke="#000" stroke-width="1.2"/>"##, MX1 - MX0, MY1 - MY0));
    let key = legend(items, font);
    if !key.is_empty() {
        let height = if key.len() > 4 { 49 } else { 26 };
        o.push(format!(r##"<rect x="{MX0}" y="944" width="{}" height="{height}" fill="#fff" stroke="#000" stroke-width="1.2"/>"##, MX1 - MX0));
        o.extend(key);
    }
    o.push(format!(r##"<text x="30" y="1010" font-family="{font}" font-size="19" font-weight="700">AERODROME CHARTS</text>"##));
    o.push(format!(r##"<text x="738" y="1010" font-family="{font}" font-size="19" font-weight="700" text-anchor="end">{}</text>"##, esc(&name.to_uppercase())));
    o.push("</svg>".into());
    Ok((o.join("\n"), links))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legend_only_lists_used_symbols_once() {
        let item = |kind: &str| Item {
            name: String::new(), code: None, kind: kind.into(), x: 0.0, z: 0.0, page: 1,
        };
        assert!(legend(&[], "Arial").is_empty());
        let entries = legend(&[item("road"), item("road"), item("heli"), item("unknown")], "Arial");
        assert_eq!(entries.len(), 3);
        assert!(entries[0].contains(">Aerodrome</text>"));
        assert!(entries[1].contains(">Road strip</text>"));
        assert!(entries[1].contains(&symbol("road")));
        assert!(entries[2].contains(">Heliport</text>"));
    }
}
