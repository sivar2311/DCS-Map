//! Filled polygons on an 8-bit mask exactly as Pillow draws them (ImageDraw.polygon(xy, fill=255) on an 'L'
//! image: libImaging/Draw.c polygon_generic). The GND sheet traces taxiway stubs on this pavement mask.

#[derive(Clone, Copy)]
struct Edge {
    x0: i32,
    y0: i32,
    xmin: i32,
    ymin: i32,
    xmax: i32,
    ymax: i32,
    dx: f32,
}

fn add_edge(x0: i32, y0: i32, x1: i32, y1: i32) -> Edge {
    let (xmin, xmax) = if x0 <= x1 { (x0, x1) } else { (x1, x0) };
    let (ymin, ymax) = if y0 <= y1 { (y0, y1) } else { (y1, y0) };
    let dx = if y0 == y1 { 0.0 } else { (x1 - x0) as f32 / (y1 - y0) as f32 };
    Edge { x0, y0, xmin, ymin, xmax, ymax, dx }
}

fn round_up(f: f32) -> i32 {
    if f >= 0.0 {
        ((f + 0.5f32) as f64).floor() as i32
    } else {
        -((f.abs() as f64) + 0.5).floor() as i32
    }
}
fn round_down(f: f32) -> i32 {
    if f >= 0.0 {
        ((f - 0.5f32) as f64).ceil() as i32
    } else {
        -((f.abs() as f64) - 0.5).ceil() as i32
    }
}
/// C roundf: half away from zero
fn roundf(f: f32) -> f32 {
    f.round()
}

pub struct Mask {
    pub w: i32,
    pub h: i32,
    pub px: Vec<u8>,
}

impl Mask {
    pub fn new(w: i32, h: i32) -> Mask {
        Mask { w, h, px: vec![0; (w * h) as usize] }
    }
    pub fn get(&self, x: i32, y: i32) -> u8 {
        self.px[(y * self.w + x) as usize]
    }
    fn hline(&mut self, mut x0: i32, y0: i32, mut x1: i32) {
        if y0 >= 0 && y0 < self.h {
            if x0 < 0 {
                x0 = 0;
            } else if x0 >= self.w {
                return;
            }
            if x1 < 0 {
                return;
            } else if x1 >= self.w {
                x1 = self.w - 1;
            }
            if x0 <= x1 {
                let r = (y0 * self.w) as usize;
                self.px[r + x0 as usize..=r + x1 as usize].fill(255);
            }
        }
    }

    /// ImageDraw.polygon(xy, fill=255)
    pub fn polygon(&mut self, xy: &[(f64, f64)]) {
        let count = xy.len();
        if count == 0 {
            return;
        }
        let p: Vec<(i32, i32)> = xy.iter().map(|q| (q.0 as i32, q.1 as i32)).collect();
        let mut e: Vec<Edge> = Vec::new();
        let mut i = 0;
        while i + 1 < count {
            let (x0, y0) = p[i];
            let (x1, y1) = p[i + 1];
            if y0 == y1 && i != 0 && y0 == p[i - 1].1 {
                let n = e.len();
                if x1 > x0 && x0 > p[i - 1].0 {
                    e[n - 1].xmax = x1;
                    i += 1;
                    continue;
                } else if x1 < x0 && x0 < p[i - 1].0 {
                    e[n - 1].xmin = x1;
                    i += 1;
                    continue;
                }
            }
            e.push(add_edge(x0, y0, x1, y1));
            i += 1;
        }
        if p[i] != p[0] {
            e.push(add_edge(p[i].0, p[i].1, p[0].0, p[0].1));
        }
        self.generic(&e);
    }

    fn generic(&mut self, e: &[Edge]) {
        if e.is_empty() {
            return;
        }
        let mut ymin = self.h - 1;
        let mut ymax = 0;
        let mut table: Vec<&Edge> = Vec::new();
        for ed in e {
            ymin = ymin.min(ed.ymin);
            ymax = ymax.max(ed.ymax);
            if ed.ymin == ed.ymax {
                self.hline(ed.xmin, ed.ymin, ed.xmax);
                continue;
            }
            table.push(ed);
        }
        if ymin < 0 {
            ymin = 0;
        }
        if ymax > self.h {
            ymax = self.h;
        }
        let mut xx: Vec<f32> = Vec::with_capacity(table.len() * 2);
        let mut y = ymin;
        while y <= ymax {
            xx.clear();
            for (i, cur) in table.iter().enumerate() {
                if y >= cur.ymin && y <= cur.ymax {
                    xx.push((y - cur.y0) as f32 * cur.dx + cur.x0 as f32);
                    if y == cur.ymax && y < ymax {
                        let l = *xx.last().unwrap();
                        xx.push(l);
                    } else if (y == cur.ymin || y == cur.ymax) && cur.dx != 0.0 {
                        for other in &table[..i] {
                            if (y != other.ymin && y != other.ymax) || other.dx == 0.0 {
                                continue;
                            }
                            let last = *xx.last().unwrap();
                            if roundf(last) == roundf((y - other.y0) as f32 * other.dx + other.x0 as f32) {
                                let off = if y == cur.ymax { -1 } else { 1 };
                                let adj = (y + off - cur.y0) as f32 * cur.dx + cur.x0 as f32;
                                if y + off >= other.ymin && y + off <= other.ymax {
                                    let adj2 = (y + off - other.y0) as f32 * other.dx + other.x0 as f32;
                                    let j = xx.len() - 1;
                                    if xx[j] > adj + 1.0 && xx[j] > adj2 + 1.0 {
                                        xx[j] = roundf((adj as f64).max(adj2 as f64) as f32) + 1.0;
                                    } else if xx[j] < adj - 1.0 && xx[j] < adj2 - 1.0 {
                                        xx[j] = roundf((adj as f64).min(adj2 as f64) as f32) - 1.0;
                                    }
                                    break;
                                }
                            }
                        }
                    }
                }
            }
            xx.sort_by(|a, b| a.partial_cmp(b).unwrap());
            let mut i = 1;
            while i < xx.len() {
                self.hline(round_up(xx[i - 1]), y, round_down(xx[i]));
                i += 2;
            }
            y += 1;
        }
    }
}
