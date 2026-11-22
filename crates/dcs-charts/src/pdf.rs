//! Vector PDF from chart SVGs (svg2pdf): one page per sheet, text stays text (fonts embedded as subsets),
//! page size = sheet size at 96 dpi (CSS pixels), 768 x 1024 px -> 576 x 768 pt. Bookmarks (outline): one entry
//! per group (airfield) with one entry per sheet below it.

use pdf_writer::types::{ActionType, AnnotationType};
use pdf_writer::{Content, Finish, Name, Pdf, Rect, Ref, TextStr};
use std::collections::HashMap;
use svg2pdf::usvg;

fn options() -> usvg::Options<'static> {
    let mut opt = usvg::Options::default();
    let f = crate::output::fonts();
    if f.is_empty() {
        opt.fontdb_mut().load_system_fonts();
    }
    for p in &f {
        let _ = opt.fontdb_mut().load_font_file(p);
    }
    opt
}

/// a bookmark group: title and its sheets (title, page index)
pub type Mark = (String, Vec<(String, usize)>);

/// a link: on page (0-based), rectangle in SVG pixels (x0, y0, x1, y1), to page (0-based), its description
/// (shown as tooltip by PDF readers that support it)
pub type PageLink = (usize, [f32; 4], usize, String);

/// one PDF document with every SVG as a page, in the given order
pub fn pdf(svgs: &[String]) -> Result<Vec<u8>, String> {
    Ok(pdf_doc(svgs, &[], &[], &mut |_| true)?.unwrap_or_default())
}

/// PDF with bookmarks and links; progress(k) is called before page k (0-based) and returns false to cancel
/// (-> None)
pub fn pdf_doc(svgs: &[String], marks: &[Mark], links: &[PageLink], progress: &mut dyn FnMut(usize) -> bool) -> Result<Option<Vec<u8>>, String> {
    let opt = options();
    let mut alloc = Ref::new(1);
    let catalog_id = alloc.bump();
    let tree_id = alloc.bump();
    let mut pdf = Pdf::new();
    let mut pages = vec![];
    let mut annots: Vec<(Ref, Rect, usize, String)> = vec![];
    for (k, svg) in svgs.iter().enumerate() {
        if !progress(k) {
            return Ok(None);
        }
        let tree = usvg::Tree::from_str(svg, &opt).map_err(|e| e.to_string())?;
        let (chunk, svg_id) = svg2pdf::to_chunk(&tree, svg2pdf::ConversionOptions::default()).map_err(|e| e.to_string())?;
        let mut map = HashMap::new();
        let chunk = chunk.renumber(|old| *map.entry(old).or_insert_with(|| alloc.bump()));
        let svg_id = map[&svg_id];
        let (w, h) = (tree.size().width() * 0.75, tree.size().height() * 0.75);
        let page_id = alloc.bump();
        let content_id = alloc.bump();
        let mut page = pdf.page(page_id);
        page.media_box(Rect::new(0.0, 0.0, w, h));
        page.parent(tree_id);
        page.contents(content_id);
        page.resources().x_objects().pair(Name(b"S0"), svg_id);
        // links of this page: SVG pixels -> points, y up
        let mine: Vec<(Ref, Rect, usize, String)> = links
            .iter()
            .filter(|l| l.0 == k && l.2 < svgs.len())
            .map(|l| (alloc.bump(), Rect::new(l.1[0] * 0.75, h - l.1[3] * 0.75, l.1[2] * 0.75, h - l.1[1] * 0.75), l.2, l.3.clone()))
            .collect();
        if !mine.is_empty() {
            page.annotations(mine.iter().map(|a| a.0));
        }
        annots.extend(mine);
        page.finish();
        let mut content = Content::new();
        content.transform([w, 0.0, 0.0, h, 0.0, 0.0]).x_object(Name(b"S0"));
        pdf.stream(content_id, &content.finish());
        pdf.extend(&chunk);
        pages.push(page_id);
    }
    for (id, rect, to, title) in annots {
        if let Some(&target) = pages.get(to) {
            let mut a = pdf.annotation(id);
            a.subtype(AnnotationType::Link).rect(rect).border(0.0, 0.0, 0.0, None);
            if !title.is_empty() {
                a.contents(TextStr(&title));
            }
            a.action().action_type(ActionType::GoTo).destination().page(target).fit();
        }
    }
    let marks: Vec<&Mark> = marks.iter().filter(|m| !m.1.is_empty() && m.1.iter().all(|s| s.1 < pages.len())).collect();
    let mut cat = pdf.catalog(catalog_id);
    cat.pages(tree_id);
    if !marks.is_empty() {
        let outline_id = alloc.bump();
        cat.outlines(outline_id);
        cat.finish();
        let tops: Vec<Ref> = marks.iter().map(|_| alloc.bump()).collect();
        let kids: Vec<Vec<Ref>> = marks.iter().map(|m| m.1.iter().map(|_| alloc.bump()).collect()).collect();
        pdf.outline(outline_id).first(tops[0]).last(tops[tops.len() - 1]).count(tops.len() as i32);
        for (i, m) in marks.iter().enumerate() {
            let mut it = pdf.outline_item(tops[i]);
            it.title(TextStr(&m.0)).parent(outline_id);
            if i > 0 {
                it.prev(tops[i - 1]);
            }
            if i + 1 < tops.len() {
                it.next(tops[i + 1]);
            }
            // a group with a single sheet needs no children: the group opens that page
            if m.1.len() > 1 {
                it.first(kids[i][0]).last(kids[i][kids[i].len() - 1]).count(m.1.len() as i32);
            }
            it.dest().page(pages[m.1[0].1]).fit();
            it.finish();
            if m.1.len() > 1 {
                for (j, (t, p)) in m.1.iter().enumerate() {
                    let mut c = pdf.outline_item(kids[i][j]);
                    c.title(TextStr(t)).parent(tops[i]);
                    if j > 0 {
                        c.prev(kids[i][j - 1]);
                    }
                    if j + 1 < kids[i].len() {
                        c.next(kids[i][j + 1]);
                    }
                    c.dest().page(pages[*p]).fit();
                }
            }
        }
    } else {
        cat.finish();
    }
    pdf.pages(tree_id).kids(pages.iter().copied()).count(pages.len() as i32);
    Ok(Some(pdf.finish()))
}
