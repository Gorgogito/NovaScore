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

/// How the part of an instrument differs from the full score.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartLayout {
    /// The name of the part, when it is not that of the instrument.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Its own page and staff size; the score's when there is none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<PageSetup>,
    /// Write every measure of rest on its own.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_multi_rests: bool,
    /// The file the score came from had this part, so it is written even if nothing in it differs.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub kept: bool,
    /// The MuseScore style that part came with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<String>,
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

    /// Change what is particular to the part of the instrument `part` belongs to.
    pub fn set_part_layout(&mut self, part: usize, mut layout: PartLayout) -> Result<(), EditError> {
        if part >= self.parts.len() {
            return Err(EditError::OutOfRange);
        }
        if let Some(page) = layout.page {
            layout.page = Some(page.checked().ok_or(EditError::OutOfRange)?);
        }
        layout.name = layout.name.map(|n| n.trim().to_string()).filter(|n| !n.is_empty());
        let head = self.instrument_staves(part).start;
        self.parts[head].excerpt = (layout != PartLayout::default()).then_some(layout);
        Ok(())
    }

    /// A break in the part of the instrument `part` belongs to; the same one again takes it away.
    pub fn toggle_part_break(&mut self, part: usize, measure: usize, kind: LayoutBreak) -> Result<(), EditError> {
        if part >= self.parts.len() || self.parts.iter().any(|p| measure >= p.measures.len()) {
            return Err(EditError::OutOfRange);
        }
        let staves = self.instrument_staves(part);
        let new = (self.parts[staves.start].measures[measure].part_break != Some(kind)).then_some(kind);
        for p in &mut self.parts[staves] {
            p.measures[measure].part_break = new;
        }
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
    fn a_part_has_breaks_page_and_adjustments_of_its_own() {
        use crate::adjust::{Item, Patch, Target};
        use crate::selection::EventRef;
        let mut s = marked();
        s.toggle_part_break(1, 2, LayoutBreak::System).unwrap();
        assert_eq!(s.parts[1].measures[2].part_break, Some(LayoutBreak::System));
        assert!(s.parts[0].measures[2].part_break.is_none() && s.parts[1].measures[2].layout_break.is_none());
        let page = PageSetup { space: 200, ..PageSetup::A4 };
        s.set_part_layout(1, PartLayout { name: Some(" Flauta 1 ".into()), page: Some(page), no_multi_rests: true, ..Default::default() }).unwrap();
        assert_eq!(s.parts[1].excerpt.as_ref().unwrap().name.as_deref(), Some("Flauta 1"));
        assert_eq!(s.page, marked().page);
        assert!(s.set_part_layout(1, PartLayout { page: Some(PageSetup { left: 20000, ..page }), ..Default::default() }).is_err());

        s.put_note(1, 0, 0, 0, 480, vec![crate::Pitch { step: 0, alter: 0, octave: 5 }]).unwrap();
        s.set_dynamic(1, 0, 0, 0, Some(crate::Dynamic::F)).unwrap();
        let at = EventRef { part: 1, voice: 0, measure: 0, start: 0 };
        let item = Item::Event { at, of: Target::Dynamic };
        s.set_adjust_in(Some(1), &[item], Patch { y: Some(-20), ..Default::default() }).unwrap();
        let e = s.event(at).unwrap();
        assert_eq!((e.part_adjust.len(), e.adjust.len()), (1, 0));
        // the view of another instrument cannot touch it
        assert!(s.set_adjust_in(Some(0), &[item], Patch { y: Some(5), ..Default::default() }).is_err());
        s.set_rehearsal(1, "A").unwrap();
        s.set_adjust_in(Some(1), &[Item::Rehearsal { measure: 1 }], Patch { x: Some(7), ..Default::default() }).unwrap();
        assert_eq!((s.parts[1].measures[1].part_rehearsal_adjust.x, s.parts[0].measures[1].part_rehearsal_adjust.x, s.parts[1].measures[1].rehearsal_adjust.x), (7, 0, 0));

        // a line moved by hand, in either place, is still the same line to take away
        let line = crate::Spanner { kind: crate::SpannerKind::Crescendo, voice: 0, start: crate::SpPos { measure: 0, tick: 0 }, end: crate::SpPos { measure: 0, tick: 960 }, endings: 0, adjust: Default::default(), part_adjust: Default::default() };
        s.add_spanner(1, line).unwrap();
        let item = Item::Spanner { part: 1, kind: line.kind, voice: 0, start: line.start, end: line.end };
        s.set_adjust_in(Some(1), &[item], Patch { y: Some(9), ..Default::default() }).unwrap();
        s.add_spanner(1, line).unwrap();
        assert_eq!(s.parts[1].spanners.len(), 1);
        assert_eq!((s.parts[1].spanners[0].part_adjust.y, s.parts[1].spanners[0].adjust.y), (9, 0));
        assert!(!s.toggle_spanner(1, line).unwrap());
        assert!(s.parts[1].spanners.is_empty());

        // everything survives the project file, and clearing the layout leaves no trace
        let back: Score = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back, s);
        s.set_part_layout(1, PartLayout::default()).unwrap();
        assert!(s.parts[1].excerpt.is_none());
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
