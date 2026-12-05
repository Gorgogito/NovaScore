//! The style of a score: how each kind of text looks, the header and footer, vertical text frames and MuseScore style
//! files (`.mss`).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::engraving::Numbering;
use crate::page::{set_style_values, style_value, PageSetup};
use crate::{EditError, Score};

/// The kinds of text whose look can be chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TextKind {
    Title,
    Subtitle,
    Composer,
    Lyricist,
    Staff,
    System,
    Expression,
    Rehearsal,
    Chord,
    Frame,
    Header,
    Footer,
}

impl TextKind {
    pub const ALL: [TextKind; 12] = [
        TextKind::Title,
        TextKind::Subtitle,
        TextKind::Composer,
        TextKind::Lyricist,
        TextKind::Staff,
        TextKind::System,
        TextKind::Expression,
        TextKind::Rehearsal,
        TextKind::Chord,
        TextKind::Frame,
        TextKind::Header,
        TextKind::Footer,
    ];

    /// What MuseScore calls it in a style file, with its size in points and its font style there.
    fn mss(self) -> (&'static str, u16, u8) {
        match self {
            TextKind::Title => ("title", 22, 0),
            TextKind::Subtitle => ("subTitle", 14, 0),
            TextKind::Composer => ("composer", 10, 0),
            TextKind::Lyricist => ("lyricist", 10, 0),
            TextKind::Staff => ("staffText", 10, 0),
            TextKind::System => ("systemText", 10, 0),
            TextKind::Expression => ("expression", 10, 2),
            TextKind::Rehearsal => ("rehearsalMark", 14, 1),
            TextKind::Chord => ("chordSymbolA", 10, 0),
            TextKind::Frame => ("frame", 10, 0),
            TextKind::Header => ("header", 9, 0),
            TextKind::Footer => ("footer", 9, 0),
        }
    }
}

/// Largest and smallest size a text can be given, in points.
const SIZES: std::ops::RangeInclusive<u16> = 4..=96;
const DEFAULT_FACE: &str = "Edwin";

/// How a kind of text differs from usual. Sizes are points, with MuseScore's sizes standing for the usual ones.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextStyle {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub face: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bold: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub italic: Option<bool>,
}

impl TextStyle {
    fn checked(mut self) -> TextStyle {
        // a face goes into an XML file and a drawing: keep it a plain name
        self.face = self.face.map(|f| f.chars().filter(|c| !"<>&\"'".contains(*c) && !c.is_control()).take(64).collect::<String>().trim().to_string()).filter(|f| !f.is_empty());
        self.size = self.size.map(|s| s.clamp(*SIZES.start(), *SIZES.end()));
        self
    }
}

fn is_false(v: &bool) -> bool {
    !*v
}

/// What is written at the top and bottom of the pages: left, centre and right. `$p` is the page number (not on the
/// first page), `$P` on every page, `$n` the number of pages, `$C` the copyright on the first page and `$c` on all.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeaderFooter {
    #[serde(default)]
    pub header: [String; 3],
    #[serde(default)]
    pub footer: [String; 3],
    /// The header is also written on the first page.
    #[serde(default, skip_serializing_if = "is_false")]
    pub header_first: bool,
    /// The footer is not written on the first page.
    #[serde(default, skip_serializing_if = "is_false")]
    pub no_footer_first: bool,
}

const PLACES: [&str; 3] = ["L", "C", "R"];

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn unescape(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

impl HeaderFooter {
    /// The header and footer a style file asks for, when it says anything about them. Even pages are taken to be like
    /// odd ones.
    pub fn from_style(style: &str) -> Option<HeaderFooter> {
        style_value(style, "showHeader").or_else(|| style_value(style, "showFooter"))?;
        let on = |tag: &str| style_value(style, tag) == Some("1");
        let line = |show: bool, part: &str| PLACES.map(|p| if show { style_value(style, &format!("odd{part}{p}")).map(unescape).unwrap_or_default() } else { String::new() });
        Some(HeaderFooter { header: line(on("showHeader"), "Header"), footer: line(on("showFooter"), "Footer"), header_first: on("headerFirstPage"), no_footer_first: style_value(style, "footerFirstPage") == Some("0") })
    }

    fn apply_to_style(&self, style: Option<&str>) -> String {
        let flag = |v: bool| String::from(if v { "1" } else { "0" });
        let names: Vec<(String, String)> = [("Header", &self.header), ("Footer", &self.footer)]
            .iter()
            .flat_map(|(part, texts)| PLACES.iter().zip(texts.iter()).flat_map(move |(p, t)| [(format!("odd{part}{p}"), escape(t)), (format!("even{part}{p}"), escape(t))]))
            .collect();
        let mut values: Vec<(&str, String)> = vec![
            ("showHeader", flag(self.header.iter().any(|t| !t.is_empty()))),
            ("showFooter", flag(self.footer.iter().any(|t| !t.is_empty()))),
            ("headerFirstPage", flag(self.header_first)),
            ("footerFirstPage", flag(!self.no_footer_first)),
            ("headerOddEven", "0".into()),
            ("footerOddEven", "0".into()),
        ];
        values.extend(names.iter().map(|(tag, v)| (tag.as_str(), v.clone())));
        set_style_values(style, &values)
    }
}

/// The text styles of a style file that are not MuseScore's own.
pub fn text_styles_from(style: &str) -> BTreeMap<TextKind, TextStyle> {
    let mut out = BTreeMap::new();
    for kind in TextKind::ALL {
        let (name, size, font) = kind.mss();
        let value = |what: &str| style_value(style, &format!("{name}Font{what}"));
        let bits = value("Style").and_then(|v| v.parse::<u8>().ok()).unwrap_or(font);
        let flag = |bit: u8| ((bits ^ font) & bit != 0).then_some(bits & bit != 0);
        let ts = TextStyle {
            face: value("Face").map(unescape).filter(|f| f != DEFAULT_FACE),
            size: value("Size").and_then(|v| v.parse::<f64>().ok()).map(|v| v.round() as u16).filter(|&v| v != size),
            bold: flag(1),
            italic: flag(2),
        }
        .checked();
        if ts != TextStyle::default() {
            out.insert(kind, ts);
        }
    }
    out
}

fn apply_text_styles(styles: &BTreeMap<TextKind, TextStyle>, style: Option<String>) -> Option<String> {
    let current = style.as_deref().map(text_styles_from).unwrap_or_default();
    let mut out = style;
    for kind in TextKind::ALL {
        let wanted = styles.get(&kind).cloned().unwrap_or_default();
        if wanted == current.get(&kind).cloned().unwrap_or_default() {
            continue;
        }
        let (name, size, font) = kind.mss();
        let bit = |bit: u8, value: Option<bool>| if value.unwrap_or(font & bit != 0) { bit } else { 0 };
        let tags = ["Face", "Size", "Style"].map(|w| format!("{name}Font{w}"));
        out = Some(set_style_values(
            out.as_deref(),
            &[
                (tags[0].as_str(), escape(wanted.face.as_deref().unwrap_or(DEFAULT_FACE))),
                (tags[1].as_str(), wanted.size.unwrap_or(size).to_string()),
                (tags[2].as_str(), (bit(1, wanted.bold) | bit(2, wanted.italic)).to_string()),
            ],
        ));
    }
    out
}

/// A box of its own between two systems, with a text: it goes before the measure that holds it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Frame {
    /// Tenths of a staff space.
    pub height: u16,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
}

impl Score {
    /// The style file the score asks for: the one it came with, touched only where it does not already say the same.
    pub fn style_xml(&self) -> Option<String> {
        let mut style = self.ms_style.clone();
        if let Some(n) = self.numbering.filter(|&n| style.as_deref().and_then(Numbering::from_style) != Some(n)) {
            style = Some(n.apply_to_style(style.as_deref()));
        }
        if let Some(p) = self.page.filter(|&p| style.as_deref().and_then(PageSetup::from_style) != Some(p)) {
            style = Some(p.apply_to_style(style.as_deref()));
        }
        if let Some(h) = self.header_footer.as_ref().filter(|h| style.as_deref().and_then(HeaderFooter::from_style).as_ref() != Some(*h)) {
            style = Some(h.apply_to_style(style.as_deref()));
        }
        // what to show: touched only where the style does not already say so
        let flags = [("concertPitch", self.concert_pitch, false), ("hideEmptyStaves", self.hide_empty, false), ("dontHideStavesInFirstSystem", !self.hide_in_first, true)];
        let changed: Vec<(&str, String)> = flags
            .into_iter()
            .filter(|&(tag, value, usual)| style.as_deref().and_then(|s| style_value(s, tag)).map_or(usual, |v| v == "1") != value)
            .map(|(tag, value, _)| (tag, String::from(if value { "1" } else { "0" })))
            .collect();
        if !changed.is_empty() {
            style = Some(set_style_values(style.as_deref(), &changed));
        }
        style = self.apply_swing_to_style(style);
        apply_text_styles(&self.text_styles, style)
    }

    /// What the style file says about concert pitch and empty staves.
    pub(crate) fn read_view_style(&mut self, style: Option<&str>) {
        let value = |tag: &str| style.and_then(|s| style_value(s, tag));
        self.concert_pitch = value("concertPitch") == Some("1");
        self.hide_empty = value("hideEmptyStaves") == Some("1");
        self.hide_in_first = value("dontHideStavesInFirstSystem") == Some("0");
    }

    /// `style_xml`, or an empty style file when there is nothing to say.
    pub fn style_file(&self) -> String {
        self.style_xml().unwrap_or_else(|| set_style_values(None, &[]))
    }

    /// Take page, numbering, texts, header and footer from a style file.
    pub fn load_style(&mut self, style: &str) -> Result<(), EditError> {
        if !style.contains("<Style>") {
            return Err(EditError::OutOfRange);
        }
        self.numbering = Numbering::from_style(style);
        self.page = PageSetup::from_style(style);
        self.header_footer = HeaderFooter::from_style(style);
        self.read_view_style(Some(style));
        self.text_styles = text_styles_from(style);
        self.ms_style = Some(style.to_string());
        Ok(())
    }

    pub fn set_text_styles(&mut self, styles: BTreeMap<TextKind, TextStyle>) {
        self.text_styles = styles.into_iter().map(|(k, s)| (k, s.checked())).filter(|(_, s)| *s != TextStyle::default()).collect();
    }

    /// Change the header and footer, or go back to NovaScore's own (`None`).
    pub fn set_header_footer(&mut self, value: Option<HeaderFooter>) {
        self.header_footer = value.map(|mut h| {
            for t in h.header.iter_mut().chain(h.footer.iter_mut()) {
                *t = t.chars().filter(|c| !c.is_control()).take(200).collect::<String>().trim().to_string();
            }
            h
        });
    }

    /// Put, change or remove the frame before a measure. The first measure has the title frame instead.
    pub fn set_frame(&mut self, measure: usize, frame: Option<Frame>) -> Result<(), EditError> {
        if measure == 0 || self.parts.is_empty() || self.parts.iter().any(|p| measure >= p.measures.len()) {
            return Err(EditError::OutOfRange);
        }
        let frame = frame.map(|f| Frame { height: f.height.clamp(20, 1000), text: f.text.trim().to_string() });
        for p in &mut self.parts {
            p.measures[measure].frame = frame.clone();
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TimeSig;

    fn styled() -> Score {
        let mut s = Score::new("t", TimeSig { num: 4, den: 4 }, 0, 6);
        s.set_text_styles(BTreeMap::from([
            (TextKind::Title, TextStyle { face: Some("Georgia".into()), size: Some(30), bold: Some(true), italic: None }),
            (TextKind::Expression, TextStyle { italic: Some(false), ..TextStyle::default() }),
        ]));
        s.set_header_footer(Some(HeaderFooter { header: ["".into(), "a < b & c".into(), "$p".into()], footer: ["".into(), "$C".into(), "".into()], header_first: true, no_footer_first: false }));
        s
    }

    #[test]
    fn a_style_file_says_the_same_again() {
        let s = styled();
        let mut other = Score::new("u", TimeSig { num: 4, den: 4 }, 0, 6);
        other.load_style(&s.style_file()).unwrap();
        assert_eq!(other.text_styles, s.text_styles);
        assert_eq!(other.header_footer, s.header_footer);
        assert!(other.load_style("<nada/>").is_err());
    }

    #[test]
    fn going_back_to_the_usual_style_is_written_too() {
        let mut s = styled();
        s.load_style(&s.style_file()).unwrap();
        s.set_text_styles(BTreeMap::new());
        let again = s.style_file();
        assert!(text_styles_from(&again).is_empty(), "{again}");
        assert!(again.contains("<expressionFontStyle>2</expressionFontStyle>"));
    }

    #[test]
    fn frames_go_in_every_part_but_not_before_the_first_measure() {
        let mut s = styled();
        s.add_part("Flauta", crate::Clef::Treble, 73, false);
        let f = Frame { height: 5000, text: " II ".into() };
        assert!(s.set_frame(0, Some(f.clone())).is_err());
        s.set_frame(2, Some(f)).unwrap();
        assert!(s.parts.iter().all(|p| p.measures[2].frame == Some(Frame { height: 1000, text: "II".into() })));
        s.set_frame(2, None).unwrap();
        assert!(s.parts[1].measures[2].frame.is_none());
    }
}

#[cfg(test)]
mod format_tests {
    use super::*;
    use crate::adjust::{Item, Patch, Target};
    use crate::selection::EventRef;
    use crate::{Content, Pitch, TimeSig};

    fn score() -> Score {
        let mut s = Score::new("Título", TimeSig { num: 4, den: 4 }, 0, 6);
        (s.composer, s.subtitle, s.lyricist, s.copyright) = ("Ana".into(), "Segunda & última".into(), "Luis".into(), "© 2026".into());
        s.put_note(0, 0, 0, 0, 480, vec![Pitch { step: 0, alter: 0, octave: 4 }]).unwrap();
        assert!(matches!(s.parts[0].measures[0].events[0].content, Content::Note { .. }));
        s.parts[0].measures[0].events[0].text = Some("pizz.".into());
        s.parts[0].measures[0].events[0].expression = Some("dolce".into());
        let at = EventRef { part: 0, voice: 0, measure: 0, start: 0 };
        s.set_adjust(&[Item::Event { at, of: Target::Text }], Patch { size: Some(18), bold: Some(true), ..Patch::default() }).unwrap();
        s.set_adjust(&[Item::Event { at, of: Target::Expression }], Patch { italic: Some(false), ..Patch::default() }).unwrap();
        s
    }

    fn check(original: &Score, back: &Score) {
        assert_eq!((&back.title, &back.composer, &back.subtitle, &back.lyricist, &back.copyright), (&original.title, &original.composer, &original.subtitle, &original.lyricist, &original.copyright));
        let (a, b) = (&original.parts[0].measures[0].events[0], &back.parts[0].measures[0].events[0]);
        assert_eq!((&b.text, &b.expression), (&a.text, &a.expression));
        for of in [Target::Text, Target::Expression] {
            assert_eq!(b.adjust_of(of), a.adjust_of(of), "{of:?}");
        }
    }

    #[test]
    fn musicxml_keeps_the_data_and_the_text_formats() {
        let s = score();
        let back = crate::io::import_musicxml(&crate::io::export_musicxml(&s)).unwrap();
        check(&s, &back.score);
    }

    #[test]
    fn musescore_keeps_the_style_frames_and_text_formats() {
        let mut s = score();
        s.set_text_styles(std::collections::BTreeMap::from([(TextKind::Title, TextStyle { size: Some(30), face: Some("Georgia".into()), ..TextStyle::default() })]));
        s.set_header_footer(Some(HeaderFooter { header: ["".into(), "".into(), "$P".into()], footer: ["$C".into(), "".into(), "".into()], header_first: true, no_footer_first: false }));
        s.set_frame(2, Some(Frame { height: 120, text: "Segunda parte".into() })).unwrap();
        s.set_frame(4, Some(Frame { height: 55, text: String::new() })).unwrap();
        let back = crate::mscx::import_mscz(&crate::mscx_write::export_mscz(&s, "t").unwrap()).unwrap();
        check(&s, &back.score);
        assert_eq!(back.score.text_styles, s.text_styles);
        assert_eq!(back.score.header_footer, s.header_footer);
        assert_eq!(back.score.parts[0].measures[2].frame, s.parts[0].measures[2].frame);
        assert_eq!(back.score.parts[0].measures[4].frame, s.parts[0].measures[4].frame);
        assert!(back.score.parts[0].measures[3].frame.is_none());
    }

    #[test]
    fn view_options_go_through_the_style_file() {
        let mut s = Score::new_piano("t", TimeSig { num: 4, den: 4 }, 0, 2);
        assert!(s.style_xml().is_none());
        (s.concert_pitch, s.hide_empty, s.hide_in_first) = (true, true, true);
        let xml = s.style_file();
        let mut other = Score::new_piano("o", TimeSig { num: 4, den: 4 }, 0, 2);
        other.load_style(&xml).unwrap();
        assert!(other.concert_pitch && other.hide_empty && other.hide_in_first);
        // turning them off again overrides what the file said
        (other.concert_pitch, other.hide_empty, other.hide_in_first) = (false, false, false);
        let xml = other.style_file();
        other.load_style(&xml).unwrap();
        assert!(!other.concert_pitch && !other.hide_empty && !other.hide_in_first);
    }
}
