use dcs_core::clipmap::{Clipmap, dxt5_colors};

fn main() {
    let path = std::env::args().nth(1).unwrap();
    let c = Clipmap::open(&path).unwrap();
    println!("origin {:?} res {} entries {}", c.levels[0].extent(), c.res_m, c.entry_count());
    for k in 0..c.entry_count() {
        let d = c.entry(k).unwrap();
        let (mut water, mut tot) = (0usize, 0usize);
        for blk in d.chunks(16) {
            if blk.len() < 16 {
                break;
            }
            let a: &[u8; 16] = blk.try_into().unwrap();
            for p in dxt5_colors(a) {
                tot += 1;
                if p[2] as i32 > p[0] as i32 + 30 && p[2] as i32 > p[1] as i32 + 10 {
                    water += 1;
                }
            }
        }
        println!("entry {:2} pixels {:5} water {:.3}", k, tot, water as f64 / tot.max(1) as f64);
    }
}
