//! Top-down diffuse pass for terrain model LODs and identity detail attachments.
use crate::runway_pass::View;
use dcs_core::{
    scn5::Scene,
    vfs::{dds_dxt5_rgba, TextureZip},
};
use regex::bytes::Regex;
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
};

type Texture = (usize, usize, Vec<u8>);
struct Mesh {
    p: Vec<[f64; 3]>,
    uv: Vec<[f64; 2]>,
    tri: Vec<[usize; 3]>,
    tex: Texture,
}
struct Reference {
    path: PathBuf,
    data: memmap2::Mmap,
    payload: usize,
    materials: Vec<(Vec<u8>, String)>,
    names: HashMap<String, Vec<(usize, usize)>>,
}
pub struct Objects {
    scene: Scene,
    refs: Vec<Reference>,
    zips: Vec<(PathBuf, TextureZip)>,
    meshes: Mutex<HashMap<String, Vec<Mesh>>>,
    category: Regex,
    fields: Regex,
    bridges_only: bool,
}

pub fn is_transport_bridge(name: &str) -> bool {
    !name.contains('@')
        && ["rw_bridge", "rail_bridge", "car_bridge", "road_bridge"]
            .iter()
            .any(|prefix| {
                name.get(..prefix.len())
                    .is_some_and(|s| s.eq_ignore_ascii_case(prefix))
                    && matches!(name.as_bytes().get(prefix.len()), None | Some(b'_'))
            })
}

#[cfg(test)]
#[test]
fn bridge_filter_excludes_unrelated_models() {
    assert!(is_transport_bridge("rw_bridge_2line"));
    assert!(is_transport_bridge("Car_Bridge_2line_long"));
    assert!(!is_transport_bridge("car_bridge_2line_long@light_omni001"));
    assert!(!is_transport_bridge("jet_bridge"));
    assert!(!is_transport_bridge("rw_bridgelight"));
}

fn u32_at(b: &[u8], p: usize) -> Option<usize> {
    Some(u32::from_le_bytes(b.get(p..p + 4)?.try_into().ok()?) as usize)
}
fn text<'a>(b: &'a [u8], p: &mut usize) -> Option<&'a [u8]> {
    let n = u32_at(b, *p)?;
    *p += 4;
    let s = b.get(*p..*p + n)?;
    *p += n;
    Some(s)
}
fn props(b: &[u8], p: &mut usize) -> Option<String> {
    let n = u32_at(b, *p)?;
    if !(1..=64).contains(&n) {
        return None;
    }
    *p += 4;
    let mut diffuse = String::new();
    for _ in 0..n {
        let key = text(b, p)?;
        if u32_at(b, *p)? != 0 || u32_at(b, *p + 4)? != 1 {
            return None;
        }
        *p += 8;
        let value = text(b, p)?;
        if key == b"diffuseTexture" {
            diffuse = std::str::from_utf8(value).ok()?.to_ascii_lowercase();
        }
    }
    Some(diffuse)
}
fn materials(b: &[u8], mut p: usize, n: usize) -> Option<Vec<(Vec<u8>, String)>> {
    let mut out = Vec::new();
    for _ in 0..n {
        if u32_at(b, p)? != 2 {
            return None;
        }
        p += 4;
        let family = text(b, &mut p)?;
        text(b, &mut p)?;
        let name = props(b, &mut p)?;
        if u32_at(b, p)? != u32::MAX as usize {
            return None;
        }
        p += 4;
        out.push((family.to_vec(), name));
    }
    Some(out)
}
fn files(root: &Path, ext: &str, out: &mut Vec<PathBuf>) {
    for e in fs::read_dir(root).into_iter().flatten().flatten() {
        let Ok(kind) = e.file_type() else { continue };
        let path = e.path();
        if kind.is_dir() {
            files(&path, ext, out);
        } else if kind.is_file()
            && path
                .extension()
                .is_some_and(|s| s.eq_ignore_ascii_case(ext))
        {
            out.push(path);
        }
    }
}
fn reference(path: PathBuf, model: &Regex, category: &Regex) -> Option<Reference> {
    // Terrain data is read-only for the duration of the viewer session.
    let data = unsafe { memmap2::Mmap::map(&fs::File::open(&path).ok()?).ok()? };
    let payload = u64::from_le_bytes(data.get(8..16)?.try_into().ok()?) as usize;
    if !(36..=data.len().min(64 << 20)).contains(&payload) {
        return None;
    }
    let b = &data[..payload];
    if !b[..b.len().min(128)]
        .windows(26)
        .any(|s| s == b"landscape4::lReferenceFile")
    {
        return None;
    }
    let mut table = Vec::new();
    let mut end = payload;
    for c in category.find_iter(b) {
        let Some(start) = c.start().checked_sub(4) else {
            continue;
        };
        let n = u32_at(b, start)?;
        if n <= table.len() || n > 4096 {
            continue;
        }
        if let Some(t) = materials(b, c.start(), n) {
            if t.iter()
                .any(|(f, s)| f == b"VaryHouseLod5.1" && !s.is_empty())
            {
                table = t;
                end = start;
            }
        }
    }
    let marks: Vec<_> = model
        .captures_iter(&b[..end])
        .filter_map(|c| {
            let m = c.get(0)?;
            let s = c.get(2)?.as_bytes();
            (s.len() == c[1][0] as usize).then_some((
                m.start(),
                m.end(),
                String::from_utf8_lossy(s).to_ascii_lowercase(),
            ))
        })
        .collect();
    let mut names = HashMap::<_, Vec<_>>::new();
    for (i, (_, begin, name)) in marks.iter().enumerate() {
        names
            .entry(name.clone())
            .or_default()
            .push((*begin, marks.get(i + 1).map_or(end, |v| v.0)));
    }
    Some(Reference {
        path,
        data,
        payload,
        materials: table,
        names,
    })
}

impl Objects {
    #[allow(dead_code)] // full object rendering is used only by the offline preview
    pub fn open(root: &Path) -> Option<Self> {
        Self::open_mode(root, false)
    }

    pub fn open_bridges(root: &Path) -> Option<Self> {
        Self::open_mode(root, true)
    }

    fn open_mode(root: &Path, bridges_only: bool) -> Option<Self> {
        let scene = Scene::open(
            &root
                .join("Scenes")
                .join(root.file_name()?)
                .with_extension("scn5"),
        )
        .ok()?;
        let model = Regex::new(r"(?-u:\x0b\x00{3}([\x01-\x7f])\x00{3}([ -~]+)\x00)").ok()?;
        let category =
            Regex::new(r"(?-u:\x02\x00{3}[\x01-\x7f]\x00{3}[A-Za-z][A-Za-z0-9_]*[0-9]\.[0-9])")
                .ok()?;
        let fields =
            Regex::new(r"(?-u:\x01\x00{3}([\x01-\x7f])\x00{3}(P|diffuseTexCoord|TRI))").ok()?;
        let mut refs = Vec::new();
        let mut zips = Vec::new();
        for folder in ["Models", "SurfaceDetails"] {
            files(&root.join(folder), "ref", &mut refs);
        }
        for folder in ["Models", "SurfaceDetails", "vfsTextures"] {
            files(&root.join(folder), "zip", &mut zips);
        }
        refs.sort();
        zips.sort();
        let refs: Vec<_> = refs
            .into_iter()
            .filter_map(|p| {
                if bridges_only {
                    // Discover bridge-export groups without indexing unrelated model categories.
                    let stem = p.file_stem()?.to_string_lossy().to_ascii_lowercase();
                    if !stem.contains("bridge") {
                        return None;
                    }
                }
                reference(p, &model, &category)
            })
            .collect();
        if bridges_only {
            if refs.is_empty() {
                return None;
            }
            zips.retain(|z| {
                refs.iter().any(|r| {
                    let Some(stem) = r.path.file_stem().and_then(|s| s.to_str()) else {
                        return false;
                    };
                    z.file_name().and_then(|f| f.to_str()).is_some_and(|f| {
                        (z.parent() == r.path.parent()
                            && f.eq_ignore_ascii_case(&format!("{stem}.texture.zip")))
                            || f.eq_ignore_ascii_case(&format!("{stem}.zip"))
                    })
                })
            });
        }
        Some(Self {
            scene,
            category: category.clone(),
            fields,
            meshes: Mutex::new(HashMap::new()),
            refs,
            zips: zips
                .into_iter()
                .filter_map(|p| Some((p.clone(), TextureZip::open(&p).ok()?)))
                .collect(),
            bridges_only,
        })
    }

    fn texture(&self, r: &Reference, name: &str) -> Option<Texture> {
        let member = if name.ends_with(".dds") {
            name.to_owned()
        } else {
            format!("{name}.dds")
        };
        let stem = r.path.file_stem()?.to_str()?.to_ascii_lowercase();
        let companion = format!("{stem}.texture.zip");
        let local = format!("{stem}.zip");
        let matches = |preferred| {
            self.zips
                .iter()
                .filter(|(path, zip)| {
                    let Some(n) = path.file_name().and_then(|n| n.to_str()) else {
                        return false;
                    };
                    let selected = (path.parent() == r.path.parent()
                        && n.eq_ignore_ascii_case(&companion))
                        || (path
                            .parent()
                            .and_then(Path::file_name)
                            .is_some_and(|p| p.eq_ignore_ascii_case("vfsTextures"))
                            && n.eq_ignore_ascii_case(&local));
                    (if preferred {
                        selected
                    } else {
                        !n.to_ascii_lowercase().contains(".min.")
                    }) && zip.contains(&member)
                })
                .collect::<Vec<_>>()
        };
        let mut candidates = matches(true);
        if candidates.is_empty() {
            candidates = matches(false);
        }
        let dds = candidates.first()?.1.member(&member).ok()?;
        if candidates
            .iter()
            .skip(1)
            .any(|(_, z)| z.member(&member).ok().as_ref() != Some(&dds))
        {
            return None;
        }
        dds_dxt5_rgba(&dds, 0).ok()
    }

    fn load(&self, name: &str) -> Vec<Mesh> {
        let mut refs = self.refs.iter().filter(|r| r.names.contains_key(name));
        let Some(r) = refs.next() else { return vec![] };
        if refs.next().is_some() {
            return vec![];
        }
        let h = &r.data[..r.payload];
        let mut result = Vec::new();
        let mut owner = name.to_owned();
        let mut seen = std::collections::HashSet::new();
        for _ in 0..8 {
            if !seen.insert(owner.clone()) {
                break;
            }
            if let Some(ranges) = r.names.get(&owner) {
                for &(start, end) in ranges {
                    let mut group = Vec::new();
                    let cats: Vec<_> = self.category.find_iter(&h[start..end]).collect();
                    for (i, cat) in cats.iter().enumerate() {
                        let mut p = start + cat.start() + 4;
                        let Some(family) = text(h, &mut p) else {
                            continue;
                        };
                        if text(h, &mut p).is_none() {
                            continue;
                        }
                        let asset = if family == b"VaryHouseLod4.1" {
                            props(h, &mut p)
                        } else if family == b"VaryHouseLod5.1" {
                            u32_at(h, p + 4)
                                .and_then(|n| r.materials.get(n))
                                .filter(|(f, _)| f == family)
                                .map(|(_, n)| n.clone())
                        } else {
                            None
                        };
                        let limit = cats.get(i + 1).map_or(end, |m| start + m.start());
                        if let Some(asset) = asset.filter(|n| !n.is_empty()) {
                            if let Some(mesh) = self.mesh(r, p, limit, &asset) {
                                group.push(mesh);
                            }
                        }
                    }
                    if !group.is_empty() {
                        result.extend(group);
                        break;
                    }
                }
            }
            let Some(target) = detail(h, &owner) else {
                break;
            };
            owner = target;
        }
        result
    }

    fn mesh(&self, r: &Reference, p: usize, end: usize, asset: &str) -> Option<Mesh> {
        let mut streams = [None; 3];
        for field in self.fields.captures_iter(r.data.get(p..end)?) {
            let key = &field[2];
            if key.len() != field[1][0] as usize {
                continue;
            }
            let i = match key {
                b"P" => 0,
                b"diffuseTexCoord" => 1,
                _ => 2,
            };
            let at = p + field.get(0)?.end();
            if at + 22 > end {
                continue;
            }
            let d = &r.data[at..at + 22];
            let (format, stride) = [(2, 12), (1, 8), (6, 12)][i];
            if d[..4] != [format, 0, stride, 0] {
                continue;
            }
            let len = u64::from_le_bytes(d[8..16].try_into().ok()?) as usize;
            let mut offset = [0; 8];
            offset[..6].copy_from_slice(&d[16..22]);
            let at = r.payload.checked_add(u64::from_le_bytes(offset) as usize)?;
            if len == 0 || len > 12_000_000 || len % stride as usize != 0 {
                continue;
            }
            streams[i] = r.data.get(at..at.checked_add(len)?);
            if i == 2 && streams.iter().all(Option::is_some) {
                break;
            }
        }
        let [Some(p), Some(uv), Some(tri)] = streams else {
            return None;
        };
        if p.len() / 12 != uv.len() / 8 {
            return None;
        }
        let float =
            |b: &[u8], i| f32::from_le_bytes(b[i * 4..i * 4 + 4].try_into().unwrap()) as f64;
        let p: Vec<[f64; 3]> = p
            .chunks_exact(12)
            .map(|b| std::array::from_fn(|i| float(b, i)))
            .collect();
        let uv: Vec<[f64; 2]> = uv
            .chunks_exact(8)
            .map(|b| std::array::from_fn(|i| float(b, i)))
            .collect();
        let tri: Vec<[usize; 3]> = tri
            .chunks_exact(12)
            .map(|b| std::array::from_fn(|i| u32_at(b, i * 4).unwrap()))
            .collect();
        if tri.iter().flatten().any(|&i| i >= p.len())
            || p.iter()
                .flatten()
                .chain(uv.iter().flatten())
                .any(|f| !f.is_finite())
        {
            return None;
        }
        Some(Mesh {
            p,
            uv,
            tri,
            tex: self.texture(r, asset)?,
        })
    }

    pub fn draw(&self, v: &View, pixels: &mut [u8]) -> usize {
        let width = v.side as f64 * v.mpp;
        let margin = 128.;
        let instances = self.scene.query(
            v.north - width - margin,
            v.west - margin,
            v.north + margin,
            v.west + width + margin,
            self.bridges_only
                .then_some(&is_transport_bridge as &dyn Fn(&str) -> bool),
        );
        if instances.is_empty() {
            return 0;
        }
        let mut depth = vec![f64::NEG_INFINITY; v.side * v.side];
        let mut cache = self.meshes.lock().unwrap();
        let mut drawn = 0;
        for a in instances {
            let name = a.model.to_ascii_lowercase();
            if !cache.contains_key(&name) && cache.len() >= 256 {
                cache.clear();
            }
            let meshes = cache
                .entry(name.clone())
                .or_insert_with(|| self.load(&name));
            let (s, c) = a.heading.unwrap_or(0.).to_radians().sin_cos();
            for m in meshes {
                let points: Vec<_> =
                    m.p.iter()
                        .map(|&[x, y, z]| {
                            [
                                (a.z - v.west + s * x + c * z) / v.mpp,
                                (v.north - a.x - c * x + s * z) / v.mpp,
                                y + a.y,
                            ]
                        })
                        .collect();
                for &tri in &m.tri {
                    if raster(
                        v.side,
                        pixels,
                        &mut depth,
                        tri.map(|i| points[i]),
                        tri.map(|i| m.uv[i]),
                        &m.tex,
                    ) {
                        drawn += 1;
                    }
                }
            }
        }
        drawn
    }
}

fn detail(h: &[u8], model: &str) -> Option<String> {
    let mut needle = (model.len() as u32).to_le_bytes().to_vec();
    needle.extend(model.bytes());
    let mut target = None;
    for (i, part) in h.windows(needle.len()).enumerate() {
        if !part.eq_ignore_ascii_case(&needle) {
            continue;
        }
        let mut p = i + needle.len();
        if !u32_at(h, p).is_some_and(|n| (1..=256).contains(&n)) || u32_at(h, p + 4) != Some(1) {
            continue;
        }
        p += 8;
        let Some(label) = text(h, &mut p).and_then(|s| std::str::from_utf8(s).ok()) else {
            continue;
        };
        let Some(name) = label
            .strip_prefix("detail:")
            .map(|s| s.trim().to_ascii_lowercase())
        else {
            continue;
        };
        if name.is_empty() || name == model {
            continue;
        }
        if !(0..16).all(|i| {
            u32_at(h, p + i * 4)
                == Some(if i % 5 == 0 {
                    1f32.to_bits() as usize
                } else {
                    0
                })
        }) {
            continue;
        }
        if target.as_ref().is_some_and(|t| t != &name) {
            return None;
        }
        target = Some(name);
    }
    target
}

fn raster(
    side: usize,
    pixels: &mut [u8],
    depth: &mut [f64],
    p: [[f64; 3]; 3],
    uv: [[f64; 2]; 3],
    tex: &Texture,
) -> bool {
    let edge =
        |a: [f64; 3], b: [f64; 3], x, y| (b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0]);
    let det = edge(p[0], p[1], p[2][0], p[2][1]);
    if !det.is_finite() || det.abs() < 1e-8 {
        return false;
    }
    let bounds = |i| {
        p.iter()
            .map(|q: &[f64; 3]| q[i])
            .fold(f64::INFINITY, f64::min)
            .floor() as usize
            ..(p.iter()
                .map(|q| q[i])
                .fold(f64::NEG_INFINITY, f64::max)
                .ceil() as usize)
                .min(side)
    };
    let mut drawn = false;
    for y in bounds(1) {
        for x in bounds(0) {
            let (x0, y0) = (x as f64 + 0.5, y as f64 + 0.5);
            let w = [
                edge(p[1], p[2], x0, y0) / det,
                edge(p[2], p[0], x0, y0) / det,
                edge(p[0], p[1], x0, y0) / det,
            ];
            if w.iter().any(|&v| v < 0.) {
                continue;
            }
            let z: f64 = (0..3).map(|i| w[i] * p[i][2]).sum();
            let at = y * side + x;
            if z <= depth[at] {
                continue;
            }
            let coord = |i, n| {
                (((0..3).map(|j| w[j] * uv[j][i]).sum::<f64>().rem_euclid(1.) * n as f64) as usize)
                    .min(n - 1)
            };
            let src = (coord(1, tex.1) * tex.0 + coord(0, tex.0)) * 4;
            if tex.2[src + 3] < 128 {
                continue;
            }
            depth[at] = z;
            pixels[at * 4..at * 4 + 3].copy_from_slice(&tex.2[src..src + 3]);
            pixels[at * 4 + 3] = 255;
            drawn = true;
        }
    }
    drawn
}
