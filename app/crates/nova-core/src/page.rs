//! Page size, margins, staff size and forced system and page breaks.

use serde::{Deserialize, Serialize};

use crate::{EditError, Score};

/// The page the score is laid out on. Lengths are hundredths of a millimetre.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageSetup {
    pub width: u32,
    pub height: u32,
    pub left: u32,
    pub right: u32,
    pub top: u32,
    pub bottom: u32,
    /// Distance between two staff lines: the size of everything written.
    pub space: u32,
}

/// Room that has to be left between the margins.
const MIN_PRINTABLE: u32 = 8000;

impl PageSetup {
    /// A4 with MuseScore's margins and staff size.
    pub const A4: PageSetup = PageSetup { width: 21000, height: 29700, left: 1500, right: 1500, top: 1500, bottom: 1500, space: 175 };

    /// The same setup brought within what can be drawn, or `None` if the margins leave no room.
    pub fn checked(mut self) -> Option<PageSetup> {
        self.width = self.width.clamp(10000, 100_000);
        self.height = self.height.clamp(10000, 150_000);
        self.space = self.space.clamp(100, 400);
        let fits = |size: u32, a: u32, b: u32| a.saturating_add(b).saturating_add(MIN_PRINTABLE) <= size;
        (fits(self.width, self.left, self.right) && fits(self.height, self.top, self.bottom)).then_some(self)
    }
}

/// A break after a measure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LayoutBreak {
    /// The system ends here.
    System,
    /// The page ends here.
    Page,
}

impl LayoutBreak {
    pub fn mscx(self) -> &'static str {
        match self {
            LayoutBreak::System => "line",
            LayoutBreak::Page => "page",
        }
    }

    /// Section breaks and the rest are left as they are in the file.
    pub fn from_mscx(s: &str) -> Option<LayoutBreak> {
        match s {
            "line" => Some(LayoutBreak::System),
            "page" => Some(LayoutBreak::Page),
            _ => None,
        }
    }
}

/// An empty MuseScore style file, to write settings into.
const EMPTY_STYLE: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<museScore version=\"4.60\">\n  <Style>\n    </Style>\n  </museScore>\n";

/// The text of a setting of a MuseScore style.
pub(crate) fn style_value<'a>(style: &'a str, tag: &str) -> Option<&'a str> {
    Some(style.split_once(&format!("<{tag}>"))?.1.split_once('<')?.0.trim())
}

/// `style` (an empty one if there is none) with a setting changed or added.
pub(crate) fn set_style_values(style: Option<&str>, values: &[(&str, String)]) -> String {
    let mut out = style.unwrap_or(EMPTY_STYLE).to_string();
    for (tag, value) in values {
        let (open, close) = (format!("<{tag}>"), format!("</{tag}>"));
        match (out.find(&open), out.find(&close)) {
            (Some(a), Some(b)) if a < b => out.replace_range(a + open.len()..b, value),
            _ => {
                if let Some(at) = out.find("</Style>") {
                    out.insert_str(at, &format!("{open}{value}{close}\n    "));
                }
            }
        }
    }
    out
}

/// MuseScore keeps the page in inches (and the staff space in millimetres).
const PER_INCH: f64 = 2540.0;

impl PageSetup {
    /// The page a MuseScore style file describes, when it does.
    pub fn from_style(style: &str) -> Option<PageSetup> {
        let number = |tag: &str| style_value(style, tag)?.parse::<f64>().ok().filter(|v| v.is_finite() && *v >= 0.0);
        let inches = |tag: &str| number(tag).map(|v| (v * PER_INCH).round() as u32);
        let width = inches("pageWidth")?;
        let height = inches("pageHeight")?;
        let left = inches("pageOddLeftMargin").unwrap_or(PageSetup::A4.left);
        let printable = inches("pagePrintableWidth").unwrap_or_else(|| width.saturating_sub(2 * left));
        let space = number("spatium").or_else(|| number("Spatium")).map_or(PageSetup::A4.space, |v| (v * 100.0).round() as u32);
        PageSetup {
            width,
            height,
            left,
            right: width.saturating_sub(left.saturating_add(printable)),
            top: inches("pageOddTopMargin").unwrap_or(PageSetup::A4.top),
            bottom: inches("pageOddBottomMargin").unwrap_or(PageSetup::A4.bottom),
            space,
        }
        .checked()
    }

    /// A MuseScore style file with this page, made from the one the score came with, if any.
    pub fn apply_to_style(self, style: Option<&str>) -> String {
        let inches = |v: u32| format!("{:.6}", v as f64 / PER_INCH);
        let mut values = vec![
            ("pageWidth", inches(self.width)),
            ("pageHeight", inches(self.height)),
            ("pagePrintableWidth", inches(self.width - self.left - self.right)),
        ];
        for (even, odd, v) in [("pageEvenLeftMargin", "pageOddLeftMargin", self.left), ("pageEvenTopMargin", "pageOddTopMargin", self.top), ("pageEvenBottomMargin", "pageOddBottomMargin", self.bottom)] {
            values.push((even, inches(v)));
            values.push((odd, inches(v)));
        }
        let space = format!("{}", self.space as f64 / 100.0);
        values.push((if style.is_some_and(|s| s.contains("<Spatium>")) { "Spatium" } else { "spatium" }, space));
        set_style_values(style, &values)
    }

    /// The `<defaults>` of a MusicXML score: 10 tenths are a staff space.
    pub(crate) fn to_xml(self) -> String {
        let tenths = |v: u32| format!("{:.4}", v as f64 / self.space as f64 * 10.0);
        let margins = format!("<left-margin>{}</left-margin><right-margin>{}</right-margin><top-margin>{}</top-margin><bottom-margin>{}</bottom-margin>", tenths(self.left), tenths(self.right), tenths(self.top), tenths(self.bottom));
        format!(
            "  <defaults><scaling><millimeters>{}</millimeters><tenths>40</tenths></scaling><page-layout><page-height>{}</page-height><page-width>{}</page-width><page-margins type=\"both\">{margins}</page-margins></page-layout></defaults>",
            self.space as f64 * 4.0 / 100.0,
            tenths(self.height),
            tenths(self.width),
        )
    }
}

impl Score {
    /// Change the page, or go back to NovaScore's own (`None`).
    pub fn set_page(&mut self, page: Option<PageSetup>) -> Result<(), EditError> {
        self.page = match page {
            Some(p) => Some(p.checked().ok_or(EditError::OutOfRange)?),
            None => None,
        };
        Ok(())
    }

    /// Put a break after a measure; the same one again takes it away.
    pub fn toggle_break(&mut self, measure: usize, kind: LayoutBreak) -> Result<(), EditError> {
        if self.parts.is_empty() || self.parts.iter().any(|p| measure >= p.measures.len()) {
            return Err(EditError::OutOfRange);
        }
        let new = (self.parts[0].measures[measure].layout_break != Some(kind)).then_some(kind);
        for p in &mut self.parts {
            let m = &mut p.measures[measure];
            m.layout_break = new;
            m.extras.retain(|x| !(x.starts_with("<LayoutBreak") && (x.contains(">line<") || x.contains(">page<"))));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engraving::Numbering;
    use crate::TimeSig;

    fn score() -> Score {
        let mut s = Score::new("t", TimeSig { num: 4, den: 4 }, 0, 6);
        s.add_part("Flauta", crate::Clef::Treble, 73, false);
        s
    }

    fn breaks(s: &Score, part: usize) -> Vec<(usize, LayoutBreak)> {
        s.parts[part].measures.iter().enumerate().filter_map(|(i, m)| m.layout_break.map(|b| (i, b))).collect()
    }

    fn marked() -> Score {
        let mut s = score();
        s.set_page(Some(PageSetup { width: 21590, height: 27940, left: 1000, right: 2000, top: 1200, bottom: 2000, space: 160 })).unwrap();
        s.toggle_break(1, LayoutBreak::System).unwrap();
        s.toggle_break(3, LayoutBreak::Page).unwrap();
        s
    }

    #[test]
    fn breaks_are_for_every_part_and_toggle() {
        let mut s = marked();
        assert_eq!(breaks(&s, 0), vec![(1, LayoutBreak::System), (3, LayoutBreak::Page)]);
        assert_eq!(breaks(&s, 1), breaks(&s, 0));
        s.toggle_break(1, LayoutBreak::Page).unwrap();
        assert_eq!(breaks(&s, 1)[0], (1, LayoutBreak::Page));
        s.toggle_break(1, LayoutBreak::Page).unwrap();
        assert_eq!(breaks(&s, 0).len(), 1);
        assert!(s.toggle_break(60, LayoutBreak::System).is_err());
    }

    #[test]
    fn impossible_margins_are_refused() {
        let mut s = score();
        assert!(s.set_page(Some(PageSetup { left: 9000, right: 9000, ..PageSetup::A4 })).is_err());
        assert!(s.page.is_none());
        s.set_page(Some(PageSetup { space: 9999, ..PageSetup::A4 })).unwrap();
        assert_eq!(s.page.unwrap().space, 400);
    }

    #[test]
    fn page_and_breaks_survive_both_formats() {
        let mut s = marked();
        s.numbering = Some(Numbering::Five);
        let xml = crate::io::export_musicxml(&s);
        let back = crate::io::import_musicxml(&xml).unwrap().score;
        assert_eq!(back.page, s.page, "{xml}");
        assert_eq!((breaks(&back, 0), breaks(&back, 1)), (breaks(&s, 0), breaks(&s, 1)));

        let mscz = crate::mscx::import_mscz(&crate::mscx_write::export_mscz(&s, "t").unwrap()).unwrap().score;
        assert_eq!((mscz.page, mscz.numbering), (s.page, s.numbering));
        assert_eq!((breaks(&mscz, 0), breaks(&mscz, 1)), (breaks(&s, 0), breaks(&s, 1)));
        assert_eq!(crate::mscx_write::export_mscx(&mscz).matches("<LayoutBreak>").count(), 2);
        // changing the page of an imported file rewrites its style
        let mut again = mscz.clone();
        again.set_page(Some(PageSetup::A4)).unwrap();
        let third = crate::mscx::import_mscz(&crate::mscx_write::export_mscz(&again, "t").unwrap()).unwrap().score;
        assert_eq!((third.page, third.numbering), (Some(PageSetup::A4), s.numbering));
    }

    #[test]
    fn an_old_file_without_the_fields_opens() {
        let text = serde_json::to_string(&score()).unwrap();
        assert!(!text.contains("\"page\"") && !text.contains("layout_break"));
        assert!(Score::from_nova(&text).is_ok());
    }
}
