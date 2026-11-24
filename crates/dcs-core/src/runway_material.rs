//! Diffuse material bindings for the modern surface5 runway export.
use std::io;

type Result<T> = io::Result<T>;

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "unsupported surface5 runway material tables")
}

struct Cursor<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let end = self.pos.checked_add(n).ok_or_else(invalid)?;
        let bytes = self.data.get(self.pos..end).ok_or_else(invalid)?;
        self.pos = end;
        Ok(bytes)
    }

    fn word(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }

    fn count(&mut self, max: usize) -> Result<usize> {
        let n = self.word()? as usize;
        if n > max { return Err(invalid()); }
        Ok(n)
    }

    fn text(&mut self) -> Result<&'a str> {
        let len = self.count(4096)?;
        std::str::from_utf8(self.take(len)?).map_err(|_| invalid())
    }

    fn tag(&mut self, expected: u32) -> Result<()> {
        if self.word()? != expected { return Err(invalid()); }
        Ok(())
    }

    fn skip_array(&mut self, width: usize) -> Result<()> {
        let n = self.count(256)?;
        self.take(n * width)?;
        Ok(())
    }
}

pub struct MaterialTables {
    bindings: Vec<Option<(u32, u32, u32)>>,
    fabric_slot: u32,
    fabric: Vec<String>,
    matrices: Vec<usize>,
}

impl MaterialTables {
    /// Locate the supported export by its material and texture-array records;
    /// require the parsed sections to be contiguous and end at the header tail.
    pub(crate) fn parse(header: &[u8]) -> Result<Self> {
        const MATERIAL: &[u8] = b"\x02\0\0\0\x0e\0\0\0RunwayOnlay5.1";
        const OLD_ONLAY: &[u8] = b"\x02\0\0\0\x11\0\0\0OldRunwayOnlay5.1";
        const OLD_PAVEMENT: &[u8] = b"\x02\0\0\0\x0c\0\0\0OldRunway5.1";
        const ROAD: &[u8] = b"\x02\0\0\0\x07\0\0\0Road5.1";
        const FABRIC: &[u8] = b"\x01\0\0\0\x07\0\0\0!fabric";
        let array_tag = memchr::memmem::rfind(header, FABRIC).ok_or_else(invalid)?;
        let array_start = array_tag.checked_sub(4).ok_or_else(invalid)?;
        let before = header.get(..array_start).ok_or_else(invalid)?;
        // Earlier matches are geometry; the counted material, binding, array and
        // matrix records must parse contiguously to the end of the header.
        for start in [MATERIAL, OLD_ONLAY, OLD_PAVEMENT, ROAD].into_iter()
            .flat_map(|anchor| memchr::memmem::rfind_iter(before, anchor).take(32)) {
            let Some(pos) = start.checked_sub(4) else { continue };
            let mut c = Cursor { data: before, pos };
            if let Ok(bindings) = read_materials(&mut c).and_then(|_| read_bindings(&mut c)) {
                if c.pos <= array_start {
                    let mut c = Cursor { data: header, pos: c.pos };
                    if let Ok(((fabric_slot, fabric), matrices)) = read_arrays(&mut c, array_tag)
                        .and_then(|fabric| Ok((fabric, read_matrices(&mut c)?))) {
                        return Ok(Self { bindings, fabric_slot, fabric, matrices });
                    }
                }
            }
        }
        Err(invalid())
    }

    pub fn counts(&self) -> (usize, usize, usize) {
        (self.bindings.len(), self.fabric.len(), self.matrices.len())
    }

    pub(crate) fn diffuse<'a>(&'a self, header: &[u8], id: u32) -> Option<(&'a str, u32, [f64; 16])> {
        let (slot, texture, manifold) = (*self.bindings.get(id as usize)?)?;
        if slot != self.fabric_slot { return None; }
        let name = self.fabric.get(texture as usize)?;
        let &p = self.matrices.get(manifold as usize)?;
        let raw = header.get(p..p + 128)?;
        let matrix = std::array::from_fn(|i| {
            f64::from_le_bytes(raw[i * 8..i * 8 + 8].try_into().unwrap())
        });
        matrix.iter().all(|x| x.is_finite()).then_some((name, manifold, matrix))
    }
}

fn read_materials(c: &mut Cursor<'_>) -> Result<()> {
    let count = c.count(4096)?;
    if count == 0 { return Err(invalid()); }
    for _ in 0..count {
        c.tag(2)?;
        c.text()?;
        c.text()?;
        for _ in 0..c.count(256)? {
            c.text()?;
            c.tag(0)?;
            for _ in 0..c.count(256)? { c.text()?; }
        }
        c.tag(u32::MAX)?;
    }
    Ok(())
}

fn read_bindings(c: &mut Cursor<'_>) -> Result<Vec<Option<(u32, u32, u32)>>> {
    let count = c.count(1_000_000)?;
    let mut out = Vec::new();
    for _ in 0..count {
        let tag = c.word()?;
        if tag > 1 { return Err(invalid()); }
        c.word()?;
        c.skip_array(16)?;
        c.skip_array(4)?;
        c.skip_array(4)?;
        let mut tex = None;
        for _ in 0..c.count(256)? {
            let kind = c.word()?;
            let slot = c.word()?;
            let index = c.word()?;
            c.take(12)?;
            if kind == 2 && tex.is_none() { tex = Some((slot, index)); }
        }
        let n = c.count(256)?;
        let manifold = if n == 0 { None } else {
            let first = c.word()?;
            c.take((n - 1) * 4)?;
            Some(first)
        };
        if tag == 1 { c.word()?; }
        out.push(tex.zip(manifold).map(|((slot, index), manifold)| (slot, index, manifold)));
    }
    Ok(out)
}

fn read_arrays(c: &mut Cursor<'_>, fabric_tag: usize) -> Result<(u32, Vec<String>)> {
    let mut fabric = Vec::new();
    let mut fabric_slot = None;
    for i in 0..c.count(256)? {
        let is_fabric = c.pos == fabric_tag;
        c.tag(1)?;
        let name = c.text()?;
        if is_fabric && name != "!fabric" { return Err(invalid()); }
        if is_fabric { fabric_slot = Some(i as u32); }
        for _ in 0..c.count(4096)? {
            let item = c.text()?;
            if is_fabric { fabric.push(item.to_owned()); }
        }
        c.tag(0)?;
    }
    if fabric.is_empty() { return Err(invalid()); }
    Ok((fabric_slot.ok_or_else(invalid)?, fabric))
}

fn read_matrices(c: &mut Cursor<'_>) -> Result<Vec<usize>> {
    let mut matrices = Vec::new();
    for _ in 0..c.count(2_000_000)? {
        c.tag(2)?;
        matrices.push(c.pos);
        c.take(176)?;
        for _ in 0..c.count(32)? {
            c.text()?;
            c.text()?;
        }
    }
    let tail = &c.data[c.pos..];
    if matrices.is_empty() || tail.len() > 16 || tail.iter().any(|&b| b != 0) {
        return Err(invalid());
    }
    Ok(matrices)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(b: &mut Vec<u8>, ws: &[u32]) {
        for w in ws { b.extend(w.to_le_bytes()); }
    }

    fn text(b: &mut Vec<u8>, s: &str) {
        words(b, &[s.len() as u32]);
        b.extend(s.as_bytes());
    }

    fn fixture(prefix: usize) -> Vec<u8> {
        let mut b = vec![0x55; prefix];
        words(&mut b, &[1, 2]);
        text(&mut b, "RunwayOnlay5.1");
        text(&mut b, "Runway");
        words(&mut b, &[0, u32::MAX]);
        words(&mut b, &[1, 1, 0, 0, 0, 0, 1, 2, 0, 0, 1, 0, u32::MAX, 1, 0, 32]);
        words(&mut b, &[1, 1]);
        text(&mut b, "!fabric");
        words(&mut b, &[1]);
        text(&mut b, "paint.tif");
        words(&mut b, &[0, 1, 2]);
        for i in 0..22 {
            b.extend((if i == 12 { 0.625f64 } else { 0.0 }).to_le_bytes());
        }
        words(&mut b, &[0]);
        b
    }

    #[test]
    fn finds_relocated_tables_and_resolves_diffuse_matrix() {
        for prefix in [17, 3001] {
            let b = fixture(prefix);
            let tables = MaterialTables::parse(&b).unwrap();
            assert_eq!(tables.counts(), (1, 1, 1));
            let (name, manifold, matrix) = tables.diffuse(&b, 0).unwrap();
            assert_eq!((name, manifold, matrix[12]), ("paint.tif", 0, 0.625));
            assert!(tables.diffuse(&b, 1).is_none());
        }
    }

    #[test]
    fn rejects_truncated_or_nonzero_header_tail() {
        let mut b = fixture(17);
        assert!(MaterialTables::parse(&b[..b.len() - 1]).is_err());
        b.push(1);
        assert!(MaterialTables::parse(&b).is_err());
    }

    #[test]
    fn resolves_legacy_binding_with_fabric_after_another_array() {
        let mut b = Vec::new();
        words(&mut b, &[1, 2]);
        text(&mut b, "OldRunwayOnlay5.1");
        text(&mut b, "Runway");
        words(&mut b, &[0, u32::MAX]);
        words(&mut b, &[1, 0, 0, 0, 0, 0, 1, 2, 1, 0, 1, 0, u32::MAX, 1, 0]);
        words(&mut b, &[2, 1]);
        text(&mut b, "!closeuptextures");
        words(&mut b, &[0, 0, 1]);
        text(&mut b, "!fabric");
        words(&mut b, &[1]);
        text(&mut b, "marking.tif");
        words(&mut b, &[0, 1, 2]);
        b.extend([0; 180]);
        let t = MaterialTables::parse(&b).unwrap();
        assert_eq!(t.diffuse(&b, 0).unwrap().0, "marking.tif");
    }
}
