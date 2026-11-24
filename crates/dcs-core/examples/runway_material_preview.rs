//! Export visible modern runway triangles with DDS names and UVs for offline comparison.
use dcs_core::runway5::{Kind, Runways};
use std::io::{BufWriter, Write};
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let a: Vec<_> = std::env::args().collect();
    if a.len() != 7 {
        return Err("usage: runway_material_preview <surface5> <zoom> <tx> <ty> <tiles> <output.jsonl>".into());
    }
    let zoom: u32 = a[2].parse()?;
    let (tx, ty, tiles): (f64, f64, f64) = (a[3].parse()?, a[4].parse()?, a[5].parse()?);
    if zoom > 15 || !tx.is_finite() || !ty.is_finite() || !(1.0..=16.0).contains(&tiles) {
        return Err("invalid preview bounds".into());
    }
    let mpp = 8192. / (1u32 << zoom) as f64;
    let side = tiles * 256.;
    let runways = Runways::open(Path::new(&a[1]))?;
    let tables = runways.material_tables()?;
    let mut output = BufWriter::new(std::fs::File::create(&a[6])?);
    for kind in [Kind::Pavement, Kind::Marks, Kind::Marking] {
        for b in runways.blocks.iter().filter(|b| b.kind == kind) {
            let [x0, z0, x1, z1] = b.bbox;
            let project = |(x, z): (f64, f64)| [z/mpp - tx*256., -x/mpp - ty*256.];
            let [l, t] = project((x1, z0));
            let [r, d] = project((x0, z1));
            if l >= side || t >= side || r <= 0. || d <= 0. { continue; }
            let vertices: Vec<_> = (0..runways.vertex_count(b))
                .map(|i| runways.diffuse_vertex(&tables, b, i)).collect();
            let mut result = Ok(());
            runways.indexed_triangles(b, |indices, points| {
                if result.is_err() { return; }
                let [Some((_, a, _, u)), Some((_, b, _, v)), Some((_, c, _, w))] =
                    indices.map(|i| vertices[i]) else { return };
                if a != b || a != c { return; }
                let row = (kind == Kind::Pavement, a, points.map(project), [u, v, w]);
                result = serde_json::to_writer(&mut output, &row)
                    .map_err(std::io::Error::other).and_then(|_| writeln!(output));
            });
            result?;
        }
    }
    output.flush()?;
    Ok(())
}
