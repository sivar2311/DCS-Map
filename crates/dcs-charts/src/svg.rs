//! SVG building blocks and page geometry shared by all chart types (port of render/common/svg.py).
//! Numbers are written as Python writes them: `N` keeps the int / float distinction of the Python code
//! (an int prints as `11`, a float as `11.0`, both as in a Python f-string without format spec).

use std::fmt;

pub const FONT: &str = "Segoe UI, Arial, Helvetica, sans-serif";
pub const W: i64 = 768;
pub const H: i64 = 1024;
pub const MX0: i64 = 30;
pub const MY0: i64 = 50;
pub const MX1: i64 = 738;
pub const MY1: i64 = 772;
pub const CX: f64 = (MX0 + MX1) as f64 / 2.0;
pub const CY: f64 = (MY0 + MY1) as f64 / 2.0;

/// a Python number: int or float
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum N {
    I(i64),
    F(f64),
}

impl N {
    pub fn f(self) -> f64 {
        match self {
            N::I(i) => i as f64,
            N::F(f) => f,
        }
    }
    /// Python min(a, b): a unless b < a
    pub fn min(self, b: N) -> N {
        if b.f() < self.f() {
            b
        } else {
            self
        }
    }
    pub fn add(self, b: N) -> N {
        match (self, b) {
            (N::I(a), N::I(b)) => N::I(a + b),
            _ => N::F(self.f() + b.f()),
        }
    }
}

impl From<i64> for N {
    fn from(v: i64) -> N {
        N::I(v)
    }
}
impl From<i32> for N {
    fn from(v: i32) -> N {
        N::I(v as i64)
    }
}
impl From<f64> for N {
    fn from(v: f64) -> N {
        N::F(v)
    }
}

/// Python repr of a float
pub fn pyf(v: f64) -> String {
    if v.is_finite() && v != 0.0 && (v.abs() >= 1e16 || v.abs() < 1e-4) {
        let s = format!("{v:e}"); // 1.5e-5 -> Python 1.5e-05
        let (m, e) = s.split_once('e').unwrap();
        let e: i32 = e.parse().unwrap();
        return format!("{m}e{}{:02}", if e < 0 { '-' } else { '+' }, e.abs());
    }
    format!("{v:?}")
}

impl fmt::Display for N {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            N::I(i) => write!(f, "{i}"),
            N::F(v) => write!(f, "{}", pyf(*v)),
        }
    }
}

/// html.escape (quote=True)
pub fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&#x27;"),
            _ => o.push(c),
        }
    }
    o
}

/// text element; rot: rotation about (x, y)
#[allow(clippy::too_many_arguments)]
pub fn text(x: f64, y: f64, s: &str, size: N, w: &str, anchor: &str, fill: &str, rot: Option<f64>, extra: &str) -> String {
    let r = rot.map(|r| format!(" transform=\"rotate({r:.1} {x:.1} {y:.1})\"")).unwrap_or_default();
    format!(
        "<text x=\"{x:.1}\" y=\"{y:.1}\" font-family=\"{FONT}\" font-size=\"{size}\" font-weight=\"{w}\" text-anchor=\"{anchor}\" fill=\"{fill}\"{r} {extra}>{}</text>",
        esc(s)
    )
}

/// T(x, y, s, size) with the Python defaults
pub fn t(x: f64, y: f64, s: &str, size: impl Into<N>) -> String {
    text(x, y, s, size.into(), "normal", "start", "#000", None, "")
}

/// T with weight and anchor
pub fn ta(x: f64, y: f64, s: &str, size: impl Into<N>, w: &str, anchor: &str) -> String {
    text(x, y, s, size.into(), w, anchor, "#000", None, "")
}

/// centred text (Tc)
pub fn tc(x: f64, y: f64, s: &str, size: impl Into<N>, w: &str, fill: &str, rot: Option<f64>) -> String {
    text(x, y, s, size.into(), w, "middle", fill, rot, "dominant-baseline=\"central\"")
}

fn pts(p: &[(f64, f64)]) -> String {
    p.iter().map(|(x, y)| format!("{x:.1},{y:.1}")).collect::<Vec<_>>().join(" ")
}

/// polygon; attrs: 'k="v"' pairs in the order of the Python keyword arguments
pub fn polygon(p: &[(f64, f64)], attrs: &[(&str, &str)]) -> String {
    format!("<polygon points=\"{}\" {}/>", pts(p), attrs.iter().map(|(k, v)| format!("{k}=\"{v}\"")).collect::<Vec<_>>().join(" "))
}

pub fn polyline(p: &[(f64, f64)], attrs: &[(&str, &str)]) -> String {
    format!(
        "<polyline points=\"{}\" fill=\"none\" {}/>",
        pts(p),
        attrs.iter().map(|(k, v)| format!("{k}=\"{v}\"")).collect::<Vec<_>>().join(" ")
    )
}

/// taxiway letter in a round label
pub fn pill(x: f64, y: f64, s: &str) -> String {
    let size = 10i64;
    let w = 8.0 + (s.chars().count() as i64 * size) as f64 * 0.62;
    format!(
        "<g id=\"twy-{}-{x:.0}-{y:.0}\" class=\"taxiway-label\"><rect x=\"{:.1}\" y=\"{:.1}\" width=\"{w:.1}\" height=\"14\" rx=\"7\" fill=\"#000\"/>{}</g>",
        esc(s),
        x - w / 2.0,
        y - 7.0,
        text(x, y + 4.0, s, N::I(size), "bold", "middle", "#fff", None, "")
    )
}

pub fn rect_box(x: N, y: N, w: N, h: N) -> String {
    format!("<rect x=\"{x}\" y=\"{y}\" width=\"{w}\" height=\"{h}\" fill=\"none\" stroke=\"#000\" stroke-width=\"1\"/>")
}

pub fn hline(x0: N, x1: N, y: N, sw: N) -> String {
    format!("<line x1=\"{x0}\" y1=\"{y}\" x2=\"{x1}\" y2=\"{y}\" stroke=\"#000\" stroke-width=\"{sw}\"/>")
}

pub fn vline(x: N, y0: N, y1: N, sw: N) -> String {
    format!("<line x1=\"{x}\" y1=\"{y0}\" x2=\"{x}\" y2=\"{y1}\" stroke=\"#000\" stroke-width=\"{sw}\"/>")
}

/// degrees and minutes of the absolute value, hemisphere letter
pub fn fmt_ll(lat: f64, lon: f64) -> (String, String) {
    let (a, o) = (lat.abs(), lon.abs());
    (
        format!("{}°{:06.3}` {}", a.trunc() as i64, (a - a.trunc()) * 60.0, if lat >= 0.0 { 'N' } else { 'S' }),
        format!("{:03}°{:06.3}` {}", o.trunc() as i64, (o - o.trunc()) * 60.0, if lon >= 0.0 { 'E' } else { 'W' }),
    )
}
