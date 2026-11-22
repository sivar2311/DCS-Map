// Writes water triangles (TRITYPE & 0b111) of a terrain as binary records: f64 cx, f64 cz, f64 area.
// Usage: waterdump <terrain_dir> <out.bin>
use dcs_core::surface::Surface;
use std::io::Write;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let terrain = &args[1];
    let name = std::path::Path::new(terrain).file_name().unwrap().to_string_lossy().to_string();
    let path = format!("{}/surface/{}.surface5", terrain, name);
    let s = Surface::open(&path).unwrap();
    let out = std::fs::File::create(&args[2]).unwrap();
    let mut w = std::io::BufWriter::new(out);
    let mut n = 0usize;
    for bl in &s.blocks {
        s.for_each_triangle(bl, |t, p| {
            if t & 0b111 == 0 {
                return;
            }
            let a = ((p[1][0] - p[0][0]) * (p[2][2] - p[0][2]) - (p[2][0] - p[0][0]) * (p[1][2] - p[0][2])).abs() / 2.0;
            let cx = (p[0][0] + p[1][0] + p[2][0]) / 3.0;
            let cz = (p[0][2] + p[1][2] + p[2][2]) / 3.0;
            w.write_all(&[cx, cz, a].iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>())
                .unwrap();
            n += 1;
        });
    }
    eprintln!("water triangles: {n}");
}
