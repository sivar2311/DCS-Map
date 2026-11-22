//! Taxiway signs: sign parts of the scene -> sign boards -> hold positions.
//! Port of `_glyph`, `group_signs`, `pair_holds` and `read_scene_signs` (extract/dcs_extract.py).
//! Texts are handled as character vectors: arrows are multi-byte, Python counts characters.

use crate::py::{pmod, round_n};
use regex::Regex;
use std::sync::OnceLock;

#[derive(Clone, Debug)]
pub struct Part {
    pub part: String,
    pub x: f64,
    pub z: f64,
    pub heading: f64,
}

#[derive(Clone, Debug)]
pub struct Sign {
    pub text: String,
    pub glyphs: Vec<String>,
    pub styles: Vec<&'static str>,
    pub parts: Vec<String>,
    pub heading: f64,
    pub x: f64,
    pub z: f64,
    pub faces: Option<Vec<String>>,
    pub kind: &'static str,
    pub location: String,
    pub taxiway: String,
    pub runway: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Hold {
    pub taxiway: String,
    pub runway: String,
    pub width: Option<f64>,
    pub x: f64,
    pub z: f64,
    pub taxiway_source: Option<&'static str>,
}

fn block_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"^([a-z]\d?)_(block|left|right|frwd)$").unwrap())
}

/// sign model name -> (text, style). style: 'dir' (yellow), 'loc' (black), 'rwy' (course), 'arrow', 'other'
pub fn glyph(part: &str) -> (String, &'static str) {
    let p = part.to_lowercase();
    if let Some(r) = p.strip_prefix("yellow_") {
        return (r.to_uppercase(), "dir");
    }
    if let Some(r) = p.strip_suffix("_black") {
        return (r.to_uppercase(), "loc");
    }
    if let Some(r) = p.strip_prefix("course_") {
        let t = match r {
            "dash" => "-".to_string(),
            "l" => "L".to_string(),
            "r" => "R".to_string(),
            _ => r.to_uppercase().replace('_', "-"),
        };
        return (t, "rwy");
    }
    if let Some(c) = block_re().captures(&p) {
        let t = c[1].to_uppercase();
        return match &c[2] {
            "block" => (t, "loc"),
            "left" => (t + "←", "dir"),
            "right" => (t + "→", "dir"),
            _ => (t + "↑", "dir"),
        };
    }
    if let Some(r) = p.strip_prefix("arrow_") {
        let a = match r {
            "l" | "w" => "←",
            "r" | "e" => "→",
            "f" | "n" => "↑",
            "lf" | "nw" => "↖",
            "rf" | "ne" => "↗",
            "s" => "↓",
            "sw" => "↙",
            "se" => "↘",
            _ => return (r.to_uppercase(), "arrow"),
        };
        return (a.to_string(), "arrow");
    }
    (p.to_uppercase(), "other")
}

/// sign parts: models of the sign kit in the scene (read_scene_signs)
pub fn is_sign_part(n: &str) -> bool {
    n.starts_with("yellow_")
        || n.ends_with("_black")
        || n.starts_with("arrow_")
        || n.starts_with("course_")
        || n == "stop_dont_enter"
        || block_re().is_match(n)
}

fn chars(s: &str) -> Vec<char> {
    s.chars().collect()
}
fn string(c: &[char]) -> String {
    c.iter().collect()
}

/// cluster sign parts into boards and read them left to right
pub fn group_signs(parts: &[Part], gap: f64, max_dh: f64) -> Vec<Sign> {
    let mut left: Vec<Part> = parts.to_vec();
    let mut groups: Vec<Sign> = Vec::new();
    while let Some(first) = left.pop() {
        let mut g = vec![first];
        let mut grown = true;
        while grown {
            grown = false;
            let snapshot = left.clone();
            for q in snapshot {
                if g.iter().any(|r| (q.x - r.x).hypot(q.z - r.z) < gap && (pmod(q.heading - r.heading + 180.0, 360.0) - 180.0).abs() < max_dh) {
                    if let Some(pos) = left.iter().position(|o| o.part == q.part && o.x == q.x && o.z == q.z && o.heading == q.heading) {
                        left.remove(pos);
                    }
                    g.push(q);
                    grown = true;
                }
            }
        }
        let h = (g[0].heading - 90.0).to_radians(); // glyphs run along heading - 90
        let (ux, uz) = (h.cos(), h.sin());
        g.sort_by(|a, b| (a.x * ux + a.z * uz).partial_cmp(&(b.x * ux + b.z * uz)).unwrap());
        let mut glyphs: Vec<(String, &'static str)> = g.iter().map(|q| glyph(&q.part)).collect();
        // DCS has no black '0' sign: an 'O' next to a digit of the same style is a zero
        for k in 0..glyphs.len() {
            if glyphs[k].0 == "O" {
                let st = glyphs[k].1;
                let digit = |i: isize| -> bool {
                    i >= 0
                        && (i as usize) < glyphs.len()
                        && glyphs[i as usize].1 == st
                        && !glyphs[i as usize].0.is_empty()
                        && glyphs[i as usize].0.chars().all(|c| c.is_ascii_digit())
                };
                if digit(k as isize - 1) || digit(k as isize + 1) {
                    glyphs[k].0 = "0".into();
                }
            }
        }
        let n = g.len() as f64;
        groups.push(Sign {
            text: glyphs.iter().map(|t| t.0.as_str()).collect(),
            glyphs: glyphs.iter().map(|t| t.0.clone()).collect(),
            styles: glyphs.iter().map(|t| t.1).collect(),
            parts: g.iter().map(|q| q.part.clone()).collect(),
            heading: g[0].heading,
            x: dcs_core::pysum(g.iter().map(|q| q.x)) / n,
            z: dcs_core::pysum(g.iter().map(|q| q.z)) / n,
            faces: None,
            kind: "",
            location: String::new(),
            taxiway: String::new(),
            runway: None,
        });
    }
    // a board is double sided: two faces back to back with opposite heading -> keep one
    let mut out: Vec<Sign> = Vec::new();
    for g in groups {
        let mut gp = g.parts.clone();
        gp.sort();
        let twin = out.iter_mut().find(|o| {
            let mut op = o.parts.clone();
            op.sort();
            (o.x - g.x).hypot(o.z - g.z) < 2.0 && op == gp
        });
        match twin {
            Some(t) => {
                let tt = t.text.clone();
                t.faces.get_or_insert_with(|| vec![tt]).push(g.text.clone());
            }
            None => out.push(g),
        }
    }
    for g in out.iter_mut() {
        let st: std::collections::BTreeSet<&str> = g.styles.iter().copied().collect();
        g.kind = if st.contains("rwy") {
            "holding"
        } else if st.len() == 1 && st.contains("loc") {
            "location"
        } else if st.contains("dir") {
            "direction"
        } else {
            "other"
        };
        g.location = g.glyphs.iter().zip(&g.styles).filter(|(_, k)| **k == "loc").map(|(t, _)| t.as_str()).collect();
        let lt: String = g.glyphs.iter().zip(&g.styles).filter(|(_, k)| **k == "loc" || **k == "dir").map(|(t, _)| t.as_str()).collect();
        g.taxiway = lt.chars().filter(|c| c.is_ascii_uppercase() || c.is_ascii_digit()).collect();
        if g.kind == "holding" {
            let mut faces = g.faces.clone().unwrap_or_default();
            faces.push(g.text.clone());
            let tw = chars(&g.taxiway);
            let f0 = faces
                .iter()
                .find(|f| !g.taxiway.is_empty() && (f.starts_with(&g.taxiway) || f.ends_with(&g.taxiway)))
                .unwrap_or(&faces[0])
                .clone();
            let fc = chars(&f0);
            let mut rw: Vec<char> = if f0.starts_with(&g.taxiway) {
                fc[tw.len()..].to_vec()
            } else if !tw.is_empty() && f0.ends_with(&g.taxiway) {
                fc[..fc.len() - tw.len()].to_vec()
            } else {
                fc.clone()
            };
            rw = chars(string(&rw).trim());
            let h_ = (rw.len() as i64 - tw.len() as i64).div_euclid(2);
            if !tw.is_empty() && h_ >= 2 {
                let h = h_ as usize;
                if h + tw.len() <= rw.len() && rw[h..h + tw.len()] == tw[..] && rw[..h] == rw[h + tw.len()..] {
                    rw = rw[..h].to_vec(); // board 'RWY TWY RWY': keep the runway once
                }
            }
            if rw.len() >= 4 && rw.len() % 2 == 0 && rw[..rw.len() / 2] == rw[rw.len() / 2..] {
                rw = rw[..rw.len() / 2].to_vec(); // same runway on both sides of the board
            }
            g.runway = Some(string(&rw));
        }
    }
    out
}

/// holding position signs stand on both sides of the taxiway: midpoint of a pair = hold line
pub fn pair_holds(signs: &[Sign], max_gap: f64) -> Vec<Hold> {
    let hs: Vec<&Sign> = signs.iter().filter(|g| g.kind == "holding").collect();
    let mut used = std::collections::BTreeSet::new();
    let mut holds = Vec::new();
    for (i, g) in hs.iter().enumerate() {
        if used.contains(&i) {
            continue;
        }
        let mut best: Option<(f64, usize)> = None;
        for (j, o) in hs.iter().enumerate() {
            if j <= i || used.contains(&j) || o.taxiway != g.taxiway {
                continue;
            }
            let dd = (o.x - g.x).hypot(o.z - g.z);
            if dd < max_gap && best.map_or(true, |b| dd < b.0) {
                best = Some((dd, j));
            }
        }
        let grw = g.runway.clone().unwrap_or_default();
        if let Some((dd, j)) = best {
            used.insert(j);
            let o = hs[j];
            let orw = o.runway.clone().unwrap_or_default();
            holds.push(Hold {
                taxiway: g.taxiway.clone(),
                runway: if !grw.is_empty() { grw } else { orw },
                width: Some(round_n(dd, 1)),
                x: (g.x + o.x) / 2.0,
                z: (g.z + o.z) / 2.0,
                taxiway_source: None,
            });
        } else {
            holds.push(Hold { taxiway: g.taxiway.clone(), runway: grw, width: None, x: g.x, z: g.z, taxiway_source: None });
        }
        used.insert(i);
    }
    holds
}
