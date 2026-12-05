//! SVG pages -> multi-page PDF (vector, no rasterization).

use pdf_writer::{Content, Finish, Name, Pdf, Rect, Ref};
use std::collections::HashMap;
use svg2pdf::usvg;

/// Bravura (SMuFL music font, SIL OFL 1.1) so glyphs can be converted to outlines.
const BRAVURA: &[u8] = include_bytes!("../../public/fonts/Bravura.otf");

/// A4 in PDF points.
const A4: (f32, f32) = (595.28, 841.89);

/// The fonts the pages are drawn with.
pub fn options() -> usvg::Options<'static> {
    let mut options = usvg::Options::default();
    options.fontdb_mut().load_system_fonts();
    options.fontdb_mut().load_font_data(BRAVURA.to_vec());
    options
}

/// `paper` is the page size in hundredths of a millimetre; A4 without it.
pub fn svgs_to_pdf(svgs: &[String], paper: Option<(u32, u32)>) -> Result<Vec<u8>, String> {
    let points = |v: u32| v as f32 / 2540.0 * 72.0;
    let (page_w, page_h) = paper.map_or(A4, |(w, h)| (points(w), points(h)));
    if svgs.is_empty() {
        return Err("no pages to export".into());
    }
    let options = options();

    let mut alloc = Ref::new(1);
    let catalog_id = alloc.bump();
    let page_tree_id = alloc.bump();
    let mut pdf = Pdf::new();

    struct PageRefs {
        page: Ref,
        content: Ref,
        xobject: Ref,
    }
    let mut pages: Vec<PageRefs> = Vec::new();

    for svg in svgs {
        let tree = usvg::Tree::from_str(svg, &options).map_err(|e| format!("invalid SVG page: {e}"))?;
        let (chunk, root) = svg2pdf::to_chunk(&tree, svg2pdf::ConversionOptions::default()).map_err(|e| format!("PDF conversion failed: {e}"))?;
        let mut map = HashMap::new();
        let chunk = chunk.renumber(|old| *map.entry(old).or_insert_with(|| alloc.bump()));
        let xobject = *map.get(&root).ok_or("missing XObject")?;
        pdf.extend(&chunk);
        pages.push(PageRefs { page: alloc.bump(), content: alloc.bump(), xobject });
    }

    pdf.catalog(catalog_id).pages(page_tree_id);
    pdf.pages(page_tree_id).kids(pages.iter().map(|p| p.page)).count(pages.len() as i32);

    let name = Name(b"S1");
    for p in &pages {
        let mut page = pdf.page(p.page);
        page.media_box(Rect::new(0.0, 0.0, page_w, page_h));
        page.parent(page_tree_id);
        page.contents(p.content);
        page.resources().x_objects().pair(name, p.xobject);
        page.finish();

        let mut content = Content::new();
        content.transform([page_w, 0.0, 0.0, page_h, 0.0, 0.0]).x_object(name);
        pdf.stream(p.content, &content.finish());
    }
    Ok(pdf.finish())
}
