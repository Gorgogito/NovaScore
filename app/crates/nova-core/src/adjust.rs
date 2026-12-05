//! Manual changes to how something is drawn: moved from its automatic place, hidden, coloured. They never change how
//! the score sounds.

use serde::{Deserialize, Serialize};

use crate::selection::EventRef;
use crate::{EditError, Score, SpPos, Spanner, SpannerKind};

/// Farthest something can be moved, in tenths of a staff space.
const LIMIT: i32 = 1000;

fn is_zero(v: &i32) -> bool {
    *v == 0
}

fn is_zero_size(v: &u16) -> bool {
    *v == 0
}

/// How one element differs from its automatic drawing. Distances are tenths of a staff space, `y` downwards.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Adjust {
    #[serde(default, skip_serializing_if = "is_zero")]
    pub x: i32,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub y: i32,
    /// Lines and slurs: how far the right end moves on top of `x`, `y`.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub x2: i32,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub y2: i32,
    /// Slurs: how much higher (positive) or flatter the curve is.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub bulge: i32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
    /// Red, green and blue.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<[u8; 3]>,
    /// Texts: size in points (0 = that of their style), bold and italic.
    #[serde(default, skip_serializing_if = "is_zero_size")]
    pub size: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bold: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub italic: Option<bool>,
}

impl Adjust {
    pub fn is_default(&self) -> bool {
        *self == Adjust::default()
    }

    pub fn hex_color(&self) -> Option<String> {
        self.color.map(|[r, g, b]| format!("#{r:02X}{g:02X}{b:02X}"))
    }

    /// `#RRGGBB` (or `#AARRGGBB`, as MusicXML also allows).
    pub fn parse_color(text: &str) -> Option<[u8; 3]> {
        let hex = text.strip_prefix('#')?;
        if !(hex.len() == 6 || hex.len() == 8) || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let at = hex.len() - 6;
        let byte = |i: usize| u8::from_str_radix(&hex[at + i..at + i + 2], 16).ok();
        Some([byte(0)?, byte(2)?, byte(4)?])
    }
}

/// Whether a slur starting on this event goes under the notes: opposite to the stem, as it is drawn. Used to write the
/// curvature in files that measure it downwards.
pub(crate) fn slur_below(event: Option<&crate::Event>, clef: crate::Clef, voices: bool, voice: usize) -> bool {
    let Some(e) = event else { return false };
    if let Some(d) = e.stem {
        return d == crate::engraving::StemDir::Up;
    }
    if voices {
        return voice % 2 == 0;
    }
    match &e.content {
        crate::Content::Note { pitches, .. } if !pitches.is_empty() => {
            let at = |p: &crate::Pitch| p.octave as i32 * 7 + p.step as i32;
            let middle = match clef {
                crate::Clef::Bass => 22,
                crate::Clef::Alto => 28,
                crate::Clef::Tenor => 26,
                _ => 34,
            };
            let (low, high) = pitches.iter().map(at).fold((i32::MAX, i32::MIN), |(l, h), v| (l.min(v), h.max(v)));
            high - middle < middle - low
        }
        _ => false,
    }
}

/// The element of an event that an adjustment is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Target {
    /// The note, chord or rest itself.
    Note,
    Dynamic,
    Text,
    Expression,
    System,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Adjusted {
    pub of: Target,
    #[serde(flatten)]
    pub how: Adjust,
}

/// Something that can be adjusted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Item {
    Event { at: EventRef, of: Target },
    Spanner { part: usize, kind: SpannerKind, voice: u8, start: SpPos, end: SpPos },
    Rehearsal { measure: usize },
}

/// The values to change; the ones left out stay as they are.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Patch {
    pub x: Option<i32>,
    pub y: Option<i32>,
    pub x2: Option<i32>,
    pub y2: Option<i32>,
    pub bulge: Option<i32>,
    pub hidden: Option<bool>,
    /// `[]` (an empty list) goes back to the usual colour.
    pub color: Option<ColorChoice>,
    /// Texts: points, or 0 for the size of the style.
    pub size: Option<u16>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    /// Add `x` and `y` to what the element already has instead of replacing it.
    pub relative: bool,
    /// Forget every adjustment first.
    pub reset: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ColorChoice {
    Rgb([u8; 3]),
    Usual([u8; 0]),
}

impl Patch {
    fn apply(&self, a: &mut Adjust) {
        if self.reset {
            *a = Adjust::default();
        }
        let set = |field: &mut i32, value: Option<i32>, add: bool| {
            if let Some(v) = value {
                *field = if add { field.saturating_add(v) } else { v }.clamp(-LIMIT, LIMIT);
            }
        };
        set(&mut a.x, self.x, self.relative);
        set(&mut a.y, self.y, self.relative);
        set(&mut a.x2, self.x2, self.relative);
        set(&mut a.y2, self.y2, self.relative);
        set(&mut a.bulge, self.bulge, self.relative);
        if let Some(h) = self.hidden {
            a.hidden = h;
        }
        match self.color {
            Some(ColorChoice::Rgb(c)) => a.color = Some(c),
            Some(ColorChoice::Usual(_)) => a.color = None,
            None => {}
        }
        if let Some(size) = self.size {
            a.size = if size == 0 { 0 } else { size.clamp(4, 96) };
        }
        a.bold = self.bold.or(a.bold);
        a.italic = self.italic.or(a.italic);
    }
}

fn put(list: &mut Vec<Adjusted>, of: Target, how: Adjust) {
    list.retain(|a| a.of != of);
    if !how.is_default() {
        list.push(Adjusted { of, how });
    }
}

impl crate::Event {
    pub fn adjust_of(&self, of: Target) -> Adjust {
        self.adjust.iter().find(|a| a.of == of).map_or_else(Adjust::default, |a| a.how)
    }

    pub fn set_adjust_of(&mut self, of: Target, how: Adjust) {
        put(&mut self.adjust, of, how);
    }

    /// Whether the element an adjustment would be for is there.
    fn has(&self, of: Target) -> bool {
        match of {
            Target::Note => true,
            Target::Dynamic => self.dynamic.is_some(),
            Target::Text => self.text.is_some(),
            Target::Expression => self.expression.is_some(),
            Target::System => self.system_text.is_some(),
        }
    }
}

impl Score {
    fn spanner_of(&mut self, item: &Item) -> Option<&mut Spanner> {
        let Item::Spanner { part, kind, voice, start, end } = *item else { return None };
        self.parts.get_mut(part)?.spanners.iter_mut().find(|s| s.kind == kind && s.voice == voice && s.start == start && s.end == end)
    }

    /// Change how several elements are drawn, as one step. Fails when none of them exists or nothing changes.
    pub fn set_adjust(&mut self, items: &[Item], patch: Patch) -> Result<(), EditError> {
        self.set_adjust_in(None, items, patch)
    }

    /// The same for the part of the instrument `view` belongs to, or for the full score (`None`).
    pub fn set_adjust_in(&mut self, view: Option<usize>, items: &[Item], patch: Patch) -> Result<(), EditError> {
        let staves = view.map(|v| self.instrument_staves(v));
        let outside = |part: usize| staves.as_ref().is_some_and(|r| !r.contains(&part));
        let mut changed = false;
        for item in items {
            match *item {
                Item::Event { at, of } => {
                    if outside(at.part) {
                        continue;
                    }
                    let Some(e) = self.event_mut(at).filter(|e| e.has(of)) else { continue };
                    let list = if staves.is_some() { &e.part_adjust } else { &e.adjust };
                    let before = list.iter().find(|a| a.of == of).map_or_else(Adjust::default, |a| a.how);
                    let mut how = before;
                    patch.apply(&mut how);
                    // a note or rest stays where the music puts it
                    if of == Target::Note {
                        how = Adjust { hidden: how.hidden, color: how.color, ..Adjust::default() };
                    }
                    // a dynamic is drawn with music symbols
                    if of == Target::Dynamic {
                        (how.size, how.bold, how.italic) = (0, None, None);
                    }
                    changed |= how != before;
                    put(if staves.is_some() { &mut e.part_adjust } else { &mut e.adjust }, of, how);
                }
                Item::Spanner { part, kind, .. } => {
                    // the endings of the repeats are seen in every part
                    if outside(part) && kind != SpannerKind::Volta {
                        continue;
                    }
                    let in_part = staves.is_some();
                    let Some(s) = self.spanner_of(item) else { continue };
                    let how = if in_part { &mut s.part_adjust } else { &mut s.adjust };
                    let before = *how;
                    patch.apply(how);
                    (how.size, how.bold, how.italic) = (0, None, None);
                    changed |= *how != before;
                }
                Item::Rehearsal { measure } => {
                    // the mark is the same in every staff, and so is its place
                    let range = staves.clone().unwrap_or(0..self.parts.len());
                    for p in &mut self.parts[range] {
                        let Some(m) = p.measures.get_mut(measure).filter(|m| m.rehearsal.is_some()) else { continue };
                        let how = if staves.is_some() { &mut m.part_rehearsal_adjust } else { &mut m.rehearsal_adjust };
                        let before = *how;
                        patch.apply(how);
                        changed |= *how != before;
                    }
                }
            }
        }
        if changed {
            Ok(())
        } else {
            Err(EditError::OutOfRange)
        }
    }

    /// Drop the adjustments of elements that are gone, so that a new one does not inherit them.
    pub(crate) fn prune_adjustments(&mut self) {
        for m in self.parts.iter_mut().flat_map(|p| p.measures.iter_mut()) {
            if m.rehearsal.is_none() {
                m.rehearsal_adjust = Adjust::default();
                m.part_rehearsal_adjust = Adjust::default();
            }
            for e in m.events.iter_mut().chain(m.voices.iter_mut().flatten()) {
                if !e.adjust.is_empty() {
                    let mut keep = std::mem::take(&mut e.adjust);
                    keep.retain(|a| e.has(a.of));
                    e.adjust = keep;
                }
                if !e.part_adjust.is_empty() {
                    let mut keep = std::mem::take(&mut e.part_adjust);
                    keep.retain(|a| e.has(a.of));
                    e.part_adjust = keep;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Dynamic, Pitch, Spanner, TimeSig};

    fn score() -> Score {
        let mut s = Score::new("a", TimeSig { num: 4, den: 4 }, 0, 4);
        s.put_note(0, 0, 0, 0, 480, vec![Pitch { step: 0, alter: 0, octave: 5 }]).unwrap();
        s.put_note(0, 0, 0, 480, 480, vec![Pitch { step: 1, alter: 0, octave: 5 }]).unwrap();
        s.set_dynamic(0, 0, 0, 0, Some(Dynamic::F)).unwrap();
        s
    }

    const FIRST: EventRef = EventRef { part: 0, voice: 0, measure: 0, start: 0 };

    #[test]
    fn adjusts_marks_notes_and_lines() {
        let mut s = score();
        let mark = Item::Event { at: FIRST, of: Target::Dynamic };
        s.set_adjust(&[mark], Patch { x: Some(5), y: Some(-12), ..Default::default() }).unwrap();
        s.set_adjust(&[mark], Patch { y: Some(-3), relative: true, ..Default::default() }).unwrap();
        assert_eq!(s.event(FIRST).unwrap().adjust_of(Target::Dynamic), Adjust { x: 5, y: -15, ..Default::default() });
        // a note cannot be moved, only hidden or coloured
        let note = Item::Event { at: FIRST, of: Target::Note };
        s.set_adjust(&[note], Patch { x: Some(9), hidden: Some(true), color: Some(ColorChoice::Rgb([200, 0, 0])), ..Default::default() }).unwrap();
        assert_eq!(s.event(FIRST).unwrap().adjust_of(Target::Note), Adjust { hidden: true, color: Some([200, 0, 0]), ..Default::default() });
        s.set_adjust(&[note], Patch { color: Some(ColorChoice::Usual([])), ..Default::default() }).unwrap();
        assert_eq!(s.event(FIRST).unwrap().adjust_of(Target::Note).color, None);

        let (start, end) = (SpPos { measure: 0, tick: 0 }, SpPos { measure: 0, tick: 480 });
        s.toggle_spanner(0, Spanner { kind: SpannerKind::Slur, voice: 0, start, end, endings: 0, adjust: Adjust::default(), part_adjust: Default::default() }).unwrap();
        let slur = Item::Spanner { part: 0, kind: SpannerKind::Slur, voice: 0, start, end };
        s.set_adjust(&[slur], Patch { bulge: Some(8), x2: Some(5000), ..Default::default() }).unwrap();
        assert_eq!((s.parts[0].spanners[0].adjust.bulge, s.parts[0].spanners[0].adjust.x2), (8, LIMIT));
        s.set_adjust(&[slur], Patch { reset: true, ..Default::default() }).unwrap();
        assert!(s.parts[0].spanners[0].adjust.is_default());
        // nothing to change
        assert!(s.set_adjust(&[slur], Patch { reset: true, ..Default::default() }).is_err());
        assert!(s.set_adjust(&[Item::Rehearsal { measure: 0 }], Patch { y: Some(1), ..Default::default() }).is_err());
    }

    #[test]
    fn an_adjustment_leaves_with_its_element_and_survives_the_file() {
        let mut s = score();
        s.set_rehearsal(1, "A").unwrap();
        let items = [Item::Event { at: FIRST, of: Target::Dynamic }, Item::Rehearsal { measure: 1 }];
        s.set_adjust(&items, Patch { y: Some(-20), ..Default::default() }).unwrap();
        let back: Score = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back, s);
        s.set_dynamic(0, 0, 0, 0, None).unwrap();
        s.set_rehearsal(1, "").unwrap();
        s.prune_adjustments();
        assert!(s.event(FIRST).unwrap().adjust.is_empty());
        assert!(s.parts[0].measures[1].rehearsal_adjust.is_default());
        // what the interface sends
        let p: Patch = serde_json::from_str(r#"{"color":[],"hidden":true}"#).unwrap();
        assert_eq!(p.color, Some(ColorChoice::Usual([])));
        assert_eq!(Adjust::parse_color("#FF102030"), Some([0x10, 0x20, 0x30]));
        assert_eq!(Adjust::parse_color("red"), None);
    }
}

#[cfg(test)]
mod format_tests {
    use super::*;
    use crate::io::{export_musicxml, import_musicxml};
    use crate::mscx::import_mscx;
    use crate::mscx_write::export_mscx;
    use crate::{Dynamic, Pitch, TimeSig};

    /// Everything that can be adjusted, adjusted.
    fn adjusted() -> Score {
        let mut s = Score::new("a", TimeSig { num: 4, den: 4 }, 0, 4);
        for k in 0..4 {
            s.put_note(0, 0, 0, k * 480, 480, vec![Pitch { step: k as u8, alter: 0, octave: 5 }]).unwrap();
            s.put_note(0, 0, 1, k * 480, 480, vec![Pitch { step: k as u8, alter: 0, octave: 4 }]).unwrap();
        }
        let at = |measure, start| EventRef { part: 0, voice: 0, measure, start };
        s.set_dynamic(0, 0, 0, 0, Some(Dynamic::F)).unwrap();
        s.set_text_of(0, 0, 0, 480, crate::engraving::TextKind::Staff, "pizz.").unwrap();
        s.set_text_of(0, 0, 0, 960, crate::engraving::TextKind::Expression, "dolce").unwrap();
        s.set_text_of(0, 0, 0, 1440, crate::engraving::TextKind::System, "Coro").unwrap();
        s.set_rehearsal(1, "A").unwrap();
        let spans = [(SpannerKind::Slur, (0, 0), (0, 960)), (SpannerKind::Crescendo, (1, 0), (1, 1440))];
        for (kind, a, b) in spans {
            s.toggle_spanner(0, Spanner { kind, voice: 0, start: SpPos { measure: a.0, tick: a.1 }, end: SpPos { measure: b.0, tick: b.1 }, endings: 0, adjust: Adjust::default(), part_adjust: Default::default() }).unwrap();
        }
        let moved = Patch { x: Some(5), y: Some(-20), color: Some(ColorChoice::Rgb([200, 30, 30])), ..Default::default() };
        let marks = [(0, 0, Target::Dynamic), (0, 480, Target::Text), (0, 960, Target::Expression), (0, 1440, Target::System)];
        let mut items: Vec<Item> = marks.iter().map(|&(m, t, of)| Item::Event { at: at(m, t), of }).collect();
        items.push(Item::Rehearsal { measure: 1 });
        s.set_adjust(&items, moved).unwrap();
        s.set_adjust(&[Item::Event { at: at(1, 480), of: Target::Note }], Patch { hidden: Some(true), color: Some(ColorChoice::Rgb([0, 90, 0])), ..Default::default() }).unwrap();
        for (kind, a, b) in spans {
            let item = Item::Spanner { part: 0, kind, voice: 0, start: SpPos { measure: a.0, tick: a.1 }, end: SpPos { measure: b.0, tick: b.1 } };
            let shape = Patch { x: Some(3), y: Some(-7), x2: Some(12), y2: Some(4), bulge: (kind == SpannerKind::Slur).then_some(9), ..Default::default() };
            s.set_adjust(&[item], shape).unwrap();
        }
        s
    }

    type Found = (Vec<(usize, u32, Target, Adjust)>, Vec<(SpannerKind, Adjust)>, Adjust);

    fn found(s: &Score) -> Found {
        let mut events = Vec::new();
        for (m, measure) in s.parts[0].measures.iter().enumerate() {
            for e in &measure.events {
                let mut own: Vec<_> = e.adjust.iter().map(|a| (m, e.start, a.of, a.how)).collect();
                own.sort_by_key(|a| format!("{:?}", a.2));
                events.extend(own);
            }
        }
        let mut lines: Vec<_> = s.parts[0].spanners.iter().map(|sp| (sp.kind, sp.adjust)).collect();
        lines.sort_by_key(|l| format!("{:?}", l.0));
        (events, lines, s.parts[0].measures[1].rehearsal_adjust)
    }

    #[test]
    fn musicxml_keeps_the_adjustments() {
        let s = adjusted();
        let xml = export_musicxml(&s);
        assert!(xml.contains("relative-x=\"5\" relative-y=\"20\" color=\"#C81E1E\"") && xml.contains("print-object=\"no\""), "{xml}");
        let back = import_musicxml(&xml).unwrap().score;
        assert_eq!(found(&back), found(&s));
    }

    #[test]
    fn musescore_files_keep_the_adjustments() {
        let s = adjusted();
        let back = import_mscx(&export_mscx(&s)).unwrap().score;
        assert_eq!(found(&back), found(&s));
    }
}
