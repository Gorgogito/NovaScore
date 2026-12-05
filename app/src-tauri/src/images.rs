//! SVG pages -> one picture file per page: SVG with every glyph as an outline (it looks the same without our fonts)
//! or PNG on white paper.
use resvg::{tiny_skia, usvg};
use std::path::{Path, PathBuf};

/// Paper in hundredths of a millimetre; A4 without one.
const A4: (u32, u32) = (21000, 29700);
/// Dots per inch a PNG may be asked for.
pub const DPI: std::ops::RangeInclusive<u32> = 50..=1200;

/// The file of page `n` (from 0) of `count`: the name chosen when there is only one page, else with `-1`, `-2`, …
pub fn page_file(path: &Path, n: usize, count: usize) -> PathBuf {
    if count == 1 {
        return path.to_path_buf();
    }
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let ext = path.extension().unwrap_or_default().to_string_lossy();
    path.with_file_name(format!("{stem}-{}.{ext}", n + 1))
}

/// A self-contained SVG of the size of the paper.
fn svg_file(tree: &usvg::Tree, paper: (u32, u32)) -> Result<Vec<u8>, String> {
    let (w, h) = (tree.size().width(), tree.size().height());
    let out = tree.to_string(&usvg::WriteOptions::default());
    let root = out.find("<svg").ok_or("SVG sin raíz")?;
    let end = root + out[root..].find('>').ok_or("SVG sin raíz")?;
    let mm = |v: u32| format!("{}mm", v as f64 / 100.0);
    Ok(format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"{}\" height=\"{}\" viewBox=\"0 0 {w} {h}\" preserveAspectRatio=\"none\">\n<rect width=\"{w}\" height=\"{h}\" fill=\"#fff\"/>{}",
        mm(paper.0),
        mm(paper.1),
        &out[end + 1..]
    )
    .into_bytes())
}

fn png_file(tree: &usvg::Tree, paper: (u32, u32), dpi: u32) -> Result<Vec<u8>, String> {
    let pixels = |v: u32| ((v as f64 / 2540.0 * dpi as f64).round() as u32).max(1);
    let (w, h) = (pixels(paper.0), pixels(paper.1));
    let mut map = tiny_skia::Pixmap::new(w, h).ok_or("La imagen es demasiado grande")?;
    map.fill(tiny_skia::Color::WHITE);
    let scale = tiny_skia::Transform::from_scale(w as f32 / tree.size().width(), h as f32 / tree.size().height());
    resvg::render(tree, scale, &mut map.as_mut());
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, w, h);
    // the paper is opaque, so premultiplied and straight pixels are the same
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    // the resolution, so that the picture has the size of the paper where it is placed
    let per_metre = (dpi as f64 / 0.0254).round() as u32;
    encoder.set_pixel_dims(Some(png::PixelDimensions { xppu: per_metre, yppu: per_metre, unit: png::Unit::Meter }));
    let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
    writer.write_image_data(map.data()).map_err(|e| e.to_string())?;
    writer.finish().map_err(|e| e.to_string())?;
    Ok(out)
}

/// The files to write, by the extension of `path` (`.svg` or `.png`).
pub fn pictures(path: &Path, svgs: &[String], paper: Option<(u32, u32)>, dpi: u32) -> Result<Vec<(PathBuf, Vec<u8>)>, String> {
    if svgs.is_empty() {
        return Err("no pages to export".into());
    }
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if ext != "svg" && ext != "png" {
        return Err("La imagen debe ser .png o .svg".into());
    }
    if ext == "png" && !DPI.contains(&dpi) {
        return Err(format!("La resolución debe estar entre {} y {} ppp", DPI.start(), DPI.end()));
    }
    let paper = paper.unwrap_or(A4);
    let options = crate::pdf::options();
    svgs.iter()
        .enumerate()
        .map(|(n, svg)| {
            let tree = usvg::Tree::from_str(svg, &options).map_err(|e| format!("invalid SVG page: {e}"))?;
            let bytes = if ext == "png" { png_file(&tree, paper, dpi)? } else { svg_file(&tree, paper)? };
            Ok((page_file(path, n, svgs.len()), bytes))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page() -> String {
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"210\" height=\"297\" viewBox=\"0 0 210 297\"><rect x=\"0\" y=\"0\" width=\"105\" height=\"297\" fill=\"#000\"/><text x=\"120\" y=\"50\" font-family=\"Bravura\" font-size=\"40\">&#xE050;</text></svg>".into()
    }

    #[test]
    fn one_file_per_page_named_after_the_chosen_one() {
        assert_eq!(page_file(Path::new("a/obra.png"), 0, 1), Path::new("a/obra.png"));
        assert_eq!(page_file(Path::new("a/obra.png"), 1, 3), Path::new("a/obra-2.png"));
        let files = pictures(Path::new("obra.svg"), &[page(), page()], None, 300).unwrap();
        assert_eq!(files.iter().map(|f| f.0.to_string_lossy().into_owned()).collect::<Vec<_>>(), ["obra-1.svg", "obra-2.svg"]);
        assert!(pictures(Path::new("obra.txt"), &[page()], None, 300).is_err());
        assert!(pictures(Path::new("obra.png"), &[page()], None, 100_000).is_err());
    }

    #[test]
    fn the_svg_needs_no_fonts_and_is_the_size_of_the_paper() {
        let (_, bytes) = pictures(Path::new("a.svg"), &[page()], Some((14800, 21000)), 300).unwrap().remove(0);
        let text = String::from_utf8(bytes).unwrap();
        assert!(text.contains("width=\"148mm\" height=\"210mm\""), "{}", &text[..200]);
        assert!(!text.contains("<text") && text.contains("<path"), "the clef is an outline");
        assert!(usvg::Tree::from_str(&text, &usvg::Options::default()).is_ok());
    }

    #[test]
    fn the_png_has_the_pixels_of_the_paper_on_white() {
        let (_, bytes) = pictures(Path::new("a.png"), &[page()], None, 100).unwrap().remove(0);
        let mut reader = png::Decoder::new(&bytes[..]).read_info().unwrap();
        let mut data = vec![0; reader.output_buffer_size()];
        let info = reader.next_frame(&mut data).unwrap();
        assert_eq!((info.width, info.height), (827, 1169));
        assert_eq!(reader.info().pixel_dims.map(|d| d.xppu), Some(3937));
        let at = |x: u32, y: u32| data[((y * info.width + x) * 4) as usize..][..4].to_vec();
        assert_eq!((at(10, 500), at(820, 1100)), (vec![0, 0, 0, 255], vec![255, 255, 255, 255]));
    }
}
