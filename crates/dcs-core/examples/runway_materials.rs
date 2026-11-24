//! Inspect material bindings in the modern surface5 runway export.
use dcs_core::runway5::Runways;
use std::collections::BTreeMap;
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let a: Vec<_> = std::env::args().collect();
    if a.len() < 5 {
        return Err("usage: runway_materials <surface5> <x> <z> <radius> [--local-triangles] [binding ...]".into());
    }
    let (x, z, r): (f64, f64, f64) = (a[2].parse()?, a[3].parse()?, a[4].parse()?);
    let local = a[5..].iter().any(|s| s == "--local-triangles");
    let ids = a[5..].iter().filter(|s| *s != "--local-triangles")
        .map(|s| s.parse::<u32>()).collect::<Result<Vec<_>, _>>()?;
    let runways = Runways::open(Path::new(&a[1]))?;
    println!("Runway record families: {:?}. Decoded blocks: {}.",
        runways.exports, runways.blocks.len());
    if runways.blocks.is_empty() {
        return Err("no supported runway blocks".into());
    }
    let tables = runways.material_tables()?;
    let (b, t, m) = tables.counts();
    println!("{b} bindings, {t} fabric textures, {m} manifolds");
    let mut found = BTreeMap::new();
    let (mut total, mut resolved) = (0, 0);
    for block in &runways.blocks {
        let [x0, z0, x1, z1] = block.bbox;
        if x0 >= x + r || z0 >= z + r || x1 <= x - r || z1 <= z - r { continue; }
        let mut nearby = std::collections::BTreeSet::new();
        if local {
            runways.indexed_triangles(block, |idx, p| {
                if p.iter().all(|v| v.0 < x-r) || p.iter().all(|v| v.0 > x+r)
                    || p.iter().all(|v| v.1 < z-r) || p.iter().all(|v| v.1 > z+r) { return; }
                nearby.extend(idx);
            });
        }
        for i in (0..runways.vertex_count(block)).filter(|i| !local || nearby.contains(i)) {
            total += 1;
            if let Some((id, texture, manifold, uv)) = runways.diffuse_vertex(&tables, block, i) {
                resolved += 1;
                if !ids.is_empty() && !ids.contains(&id) { continue; }
                let key = (format!("{:?}", block.kind), texture, if ids.is_empty() && !local { 0 } else { id });
                let example = found.entry(key).or_insert((id, manifold, uv, uv));
                if id < example.0 { example.0 = id; example.1 = manifold; }
                example.2 = [example.2[0].min(uv[0]), example.2[1].min(uv[1])];
                example.3 = [example.3[0].max(uv[0]), example.3[1].max(uv[1])];
            }
        }
    }
    println!("Resolved {resolved}/{total} nearby vertices");
    for ((kind, texture, _), (binding, manifold, uv, hi)) in found {
        println!("{kind:8} {texture:40} binding {binding:7} manifold {manifold:7} uv {uv:.5?} max {hi:.5?}");
    }
    if resolved == 0 { return Err("no diffuse runway bindings resolved in the region".into()); }
    Ok(())
}
