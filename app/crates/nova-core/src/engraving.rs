//! Manual stems and beams, rehearsal marks, measure numbering and the kinds of text.

use serde::{Deserialize, Serialize};

use crate::selection::EventRef;
use crate::{Content, EditError, Event, Score, TimeSig};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StemDir {
    Up,
    Down,
}

impl StemDir {
    pub fn name(self) -> &'static str {
        match self {
            StemDir::Up => "up",
            StemDir::Down => "down",
        }
    }

    pub fn from_name(s: &str) -> Option<StemDir> {
        match s {
            "up" => Some(StemDir::Up),
            "down" => Some(StemDir::Down),
            _ => None,
        }
    }
}

/// How a note joins the beams, when not left to the automatic rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BeamMode {
    /// A new beam starts here.
    Begin,
    /// It continues the beam before it, even across a beat.
    Mid,
    /// No beam: its own flag.
    None,
}

impl BeamMode {
    pub fn mscx(self) -> &'static str {
        match self {
            BeamMode::Begin => "begin",
            BeamMode::Mid => "mid",
            BeamMode::None => "no",
        }
    }

    pub fn from_mscx(s: &str) -> Option<BeamMode> {
        match s {
            "begin" | "begin32" | "begin64" => Some(BeamMode::Begin),
            "mid" => Some(BeamMode::Mid),
            "no" => Some(BeamMode::None),
            _ => Option::None,
        }
    }

    pub fn from_name(s: &str) -> Option<BeamMode> {
        match s {
            "begin" => Some(BeamMode::Begin),
            "mid" => Some(BeamMode::Mid),
            "none" => Some(BeamMode::None),
            _ => Option::None,
        }
    }
}

/// Which measure numbers are printed; without a setting, every one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Numbering {
    /// Every measure, asked for explicitly (what NovaScore does anyway).
    All,
    /// The first of each system.
    System,
    Five,
    Ten,
    Hidden,
}

/// Values of `showMeasureNumber`, `measureNumberSystem` and `measureNumberInterval` in a MuseScore style.
const NUMBER_TAGS: [&str; 3] = ["showMeasureNumber", "measureNumberSystem", "measureNumberInterval"];

impl Numbering {
    fn style_values(self) -> [u8; 3] {
        match self {
            Numbering::All => [1, 0, 1],
            Numbering::System => [1, 1, 5],
            Numbering::Five => [1, 0, 5],
            Numbering::Ten => [1, 0, 10],
            Numbering::Hidden => [0, 1, 5],
        }
    }

    /// The numbering a MuseScore style file asks for, when it says anything about it.
    pub fn from_style(style: &str) -> Option<Numbering> {
        let value = |tag: &str| style.split_once(&format!("<{tag}>"))?.1.split_once('<')?.0.trim().parse::<u32>().ok();
        let [show, system, interval] = NUMBER_TAGS.map(value);
        if show == Some(0) {
            Some(Numbering::Hidden)
        } else if system == Some(1) {
            Some(Numbering::System)
        } else if system == Some(0) {
            match interval {
                Some(5) => Some(Numbering::Five),
                Some(10) => Some(Numbering::Ten),
                _ => Some(Numbering::All),
            }
        } else {
            Option::None
        }
    }

    /// A MuseScore style file with this numbering, made from the one the score came with, if any.
    pub fn apply_to_style(self, style: Option<&str>) -> String {
        let mut out = style.map_or_else(|| "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<museScore version=\"4.60\">\n  <Style>\n    </Style>\n  </museScore>\n".to_string(), str::to_string);
        for (tag, value) in NUMBER_TAGS.iter().zip(self.style_values()) {
            let (open, close) = (format!("<{tag}>"), format!("</{tag}>"));
            match (out.find(&open), out.find(&close)) {
                (Some(a), Some(b)) if a < b => out.replace_range(a + open.len()..b, &value.to_string()),
                _ => {
                    if let Some(at) = out.find("</Style>") {
                        out.insert_str(at, &format!("{open}{value}{close}\n    "));
                    }
                }
            }
        }
        out
    }

    pub fn from_name(s: &str) -> Option<Numbering> {
        match s {
            "all" => Some(Numbering::All),
            "system" => Some(Numbering::System),
            "five" => Some(Numbering::Five),
            "ten" => Some(Numbering::Ten),
            "hidden" => Some(Numbering::Hidden),
            _ => None,
        }
    }
}

/// The three kinds of free text of an event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TextKind {
    /// Above its staff.
    Staff,
    /// Above the whole system.
    System,
    /// In italics below its staff.
    Expression,
}

/// Ticks covered by one beaming group (as the interface draws them).
pub fn beam_span(num: u32, den: u32) -> u32 {
    if den == 8 {
        if num == 3 {
            1440
        } else {
            720
        }
    } else {
        1920 / den.max(1)
    }
}

fn beamable(e: &Event) -> bool {
    matches!(e.content, Content::Note { .. }) && e.notated_ticks() < 480 && !matches!(e.tremolo, Some(crate::effects::Tremolo::Pair(_)))
}

/// For each event of a voice in a measure, whether it is beamed to the one before it. `offset` shifts the beats of a
/// pick-up measure; `manual` takes the chosen beam modes into account. Mirrors the grouping of `layout.ts`.
pub fn joins(events: &[Event], span: u32, offset: u32, manual: bool) -> Vec<bool> {
    let mut out = vec![false; events.len()];
    let mut open = false;
    for (k, e) in events.iter().enumerate() {
        let mode = e.beam.filter(|_| manual);
        if !beamable(e) || mode == Some(BeamMode::None) {
            open = false;
            continue;
        }
        if open {
            let prev = &events[k - 1];
            let contiguous = prev.start + prev.ticks == e.start;
            let same_beat = (prev.start + offset) / span == (e.start + offset) / span;
            out[k] = contiguous && mode != Some(BeamMode::Begin) && (same_beat || mode == Some(BeamMode::Mid));
        }
        open = true;
    }
    out
}

/// The beam modes that make a voice join as `wanted` (which events are beamed to the one before), given which of them
/// the file marks as starting a beam.
pub fn modes_for(events: &[Event], span: u32, offset: u32, wanted: &[bool], begins: &[bool]) -> Vec<Option<BeamMode>> {
    let auto = joins(events, span, offset, false);
    (0..events.len())
        .map(|k| match (wanted[k], auto[k]) {
            (true, false) => Some(BeamMode::Mid),
            (false, true) => Some(if begins[k] { BeamMode::Begin } else { BeamMode::None }),
            _ => None,
        })
        .collect()
}

impl Score {
    /// Turn the beams written in a file into manual modes, only where they differ from the automatic grouping.
    /// `marks` gives, per event position, the `<beam>` value of the file.
    pub(crate) fn set_file_beams(&mut self, marks: &std::collections::HashMap<(usize, usize, usize, u32), String>) {
        let plan: Vec<(TimeSig, u32, u32)> = (0..self.parts.iter().map(|p| p.measures.len()).max().unwrap_or(0)).map(|m| (self.time_at(m), self.measure_len(m), beam_span(self.time_at(m).num as u32, self.time_at(m).den as u32))).collect();
        for (pi, part) in self.parts.iter_mut().enumerate() {
            for (mi, measure) in part.measures.iter_mut().enumerate() {
                let (time, len, span) = plan[mi];
                let offset = if mi == 0 { (time.num as u32 * 1920 / time.den as u32).saturating_sub(len) } else { 0 };
                for v in 0..crate::MAX_VOICES {
                    let Some(events) = measure.voice(v).cloned() else { continue };
                    let mark = |e: &Event| marks.get(&(pi, mi, v, e.start)).map(String::as_str);
                    if events.iter().all(|e| mark(e).is_none()) {
                        continue;
                    }
                    let wanted: Vec<bool> = events.iter().map(|e| matches!(mark(e), Some("continue" | "end"))).collect();
                    let begins: Vec<bool> = events.iter().map(|e| mark(e) == Some("begin")).collect();
                    let modes = modes_for(&events, span, offset, &wanted, &begins);
                    for (e, mode) in events.iter().zip(modes) {
                        let target = measure.voice_mut(v).and_then(|list| list.iter_mut().find(|x| x.start == e.start));
                        if let (Some(mode), Some(target)) = (mode, target) {
                            target.beam = Some(mode);
                        }
                    }
                }
            }
        }
    }

    fn notes_among(&self, refs: &[EventRef]) -> Result<Vec<EventRef>, EditError> {
        let notes = self.notes_of(refs);
        if notes.is_empty() {
            return Err(EditError::OutOfRange);
        }
        Ok(notes)
    }

    /// Fix the stem direction of the selected notes, or leave it automatic (`None`).
    pub fn set_stem(&mut self, refs: &[EventRef], dir: Option<StemDir>) -> Result<(), EditError> {
        for r in self.notes_among(refs)? {
            let e = self.event_mut(r).ok_or(EditError::OutOfRange)?;
            e.stem = dir;
            e.extras.retain(|x| !x.xml.starts_with("<StemDirection") && !x.xml.starts_with("<Beam"));
        }
        Ok(())
    }

    /// Choose how the selected notes join the beams, or leave it automatic (`None`).
    pub fn set_beam(&mut self, refs: &[EventRef], mode: Option<BeamMode>) -> Result<(), EditError> {
        for r in self.notes_among(refs)? {
            self.event_mut(r).ok_or(EditError::OutOfRange)?.beam = mode;
        }
        Ok(())
    }

    /// The letter a new rehearsal mark of this measure would take: A, B... Z, AA, BB...
    pub fn next_rehearsal(&self, measure: usize) -> String {
        let before = self.parts.first().map_or(0, |p| p.measures.iter().take(measure).filter(|m| m.rehearsal.is_some()).count());
        let letter = (b'A' + (before % 26) as u8) as char;
        std::iter::repeat_n(letter, before / 26 + 1).collect()
    }

    /// Put, change or (with an empty text) remove the rehearsal mark of a measure.
    pub fn set_rehearsal(&mut self, measure: usize, text: &str) -> Result<(), EditError> {
        if self.parts.is_empty() || self.parts.iter().any(|p| measure >= p.measures.len()) {
            return Err(EditError::OutOfRange);
        }
        let text = text.trim();
        for p in &mut self.parts {
            let m = &mut p.measures[measure];
            m.rehearsal = (!text.is_empty()).then(|| text.to_string());
            m.extras.retain(|x| !x.starts_with("<RehearsalMark"));
        }
        Ok(())
    }

    /// Put, change or (with an empty text) remove one of the texts of an event.
    pub fn set_text_of(&mut self, part: usize, voice: usize, m: usize, start: u32, kind: TextKind, text: &str) -> Result<(), EditError> {
        let events = self.voice_events_mut(part, voice, m)?;
        let e = events.iter_mut().find(|e| e.start == start).ok_or(EditError::OutOfRange)?;
        let text = text.trim();
        let value = (!text.is_empty()).then(|| text.to_string());
        let tag = match kind {
            TextKind::Staff => {
                e.text = value;
                "<StaffText"
            }
            TextKind::System => {
                e.system_text = value;
                "<SystemText"
            }
            TextKind::Expression => {
                e.expression = value;
                "<Expression"
            }
        };
        e.extras.retain(|x| !x.xml.starts_with(tag));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Pitch, TimeSig};

    fn score() -> Score {
        let mut s = Score::new("t", TimeSig { num: 4, den: 4 }, 0, 4);
        for i in 0..8u32 {
            s.put_note(0, 0, 0, i * 240, 240, vec![Pitch { step: (i % 7) as u8, alter: 0, octave: 5 }]).unwrap();
        }
        s
    }

    fn at(measure: usize, start: u32) -> EventRef {
        EventRef { part: 0, voice: 0, measure, start }
    }

    fn marks(s: &Score) -> Vec<(Option<StemDir>, Option<BeamMode>, Option<String>, Option<String>, Option<String>)> {
        s.parts[0].measures.iter().flat_map(|m| m.events.iter().map(|e| (e.stem, e.beam, e.text.clone(), e.system_text.clone(), e.expression.clone()))).collect()
    }

    fn marked() -> Score {
        let mut s = score();
        s.set_stem(&[at(0, 960), at(0, 1200)], Some(StemDir::Up)).unwrap();
        s.set_beam(&[at(0, 480)], Some(BeamMode::Mid)).unwrap(); // joins across the second beat
        s.set_beam(&[at(0, 1200)], Some(BeamMode::Begin)).unwrap();
        s.set_beam(&[at(0, 1440)], Some(BeamMode::Mid)).unwrap(); // and joins what follows
        s.set_beam(&[at(0, 1680)], Some(BeamMode::None)).unwrap();
        s.set_rehearsal(0, &s.next_rehearsal(0)).unwrap();
        s.set_rehearsal(2, &s.next_rehearsal(2)).unwrap();
        s.set_text_of(0, 0, 0, 0, TextKind::System, "Allegro").unwrap();
        s.set_text_of(0, 0, 0, 480, TextKind::Expression, "dolce").unwrap();
        s.set_text_of(0, 0, 0, 480, TextKind::Staff, "pizz.").unwrap();
        s
    }

    fn rehearsals(s: &Score) -> Vec<(usize, String)> {
        s.parts[0].measures.iter().enumerate().filter_map(|(i, m)| m.rehearsal.clone().map(|r| (i, r))).collect()
    }

    #[test]
    fn automatic_and_manual_groups() {
        let s = marked();
        let events = &s.parts[0].measures[0].events;
        let auto = joins(events, 480, 0, false);
        assert_eq!(auto, [false, true, false, true, false, true, false, true]);
        assert_eq!(joins(events, 480, 0, true), [false, true, true, true, false, false, true, false]);
        // and the modes can be told back from the groups
        let manual = joins(events, 480, 0, true);
        let begins: Vec<bool> = (0..8).map(|k| !manual[k] && manual.get(k + 1) == Some(&true)).collect();
        let mut again = events.clone();
        for (e, m) in again.iter_mut().zip(modes_for(events, 480, 0, &manual, &begins)) {
            e.beam = m;
        }
        assert_eq!(joins(&again, 480, 0, true), manual);
    }

    #[test]
    fn rehearsal_letters_and_measures() {
        let mut s = marked();
        assert_eq!(rehearsals(&s), vec![(0, "A".to_string()), (2, "B".to_string())]);
        assert_eq!(s.next_rehearsal(3), "C");
        s.insert_measures(1, 2).unwrap();
        assert_eq!(rehearsals(&s)[1].0, 4);
        s.set_rehearsal(4, "  ").unwrap();
        assert_eq!(rehearsals(&s).len(), 1);
        assert!(s.set_rehearsal(99, "Z").is_err());
        assert!(s.set_stem(&[at(1, 0)], Some(StemDir::Up)).is_err(), "a rest has no stem");
    }

    #[test]
    fn deleting_a_note_keeps_its_texts() {
        let mut s = marked();
        s.delete_event(0, 0, 0, 480).unwrap();
        let m = marks(&s);
        assert!(m.iter().any(|x| x.2.as_deref() == Some("pizz.") && x.4.as_deref() == Some("dolce")));
    }

    #[test]
    fn they_survive_musicxml_and_mscz() {
        let mut s = marked();
        s.numbering = Some(Numbering::System);
        let xml = crate::io::export_musicxml(&s);
        let from_xml = crate::io::import_musicxml(&xml).unwrap().score;
        assert_eq!(marks(&from_xml), marks(&s), "{xml}");
        assert_eq!(rehearsals(&from_xml), rehearsals(&s));
        assert_eq!(from_xml.numbering, s.numbering);
        let from_mscz = crate::mscx::import_mscz(&crate::mscx_write::export_mscz(&s, "t").unwrap()).unwrap().score;
        assert_eq!(marks(&from_mscz), marks(&s));
        assert_eq!(rehearsals(&from_mscz), rehearsals(&s));
        let again = crate::mscx_write::export_mscx(&from_mscz);
        assert_eq!((again.matches("<RehearsalMark>").count(), again.matches("<SystemText>").count(), again.matches("<Expression>").count()), (2, 1, 1));
    }

    #[test]
    fn stems_of_files_from_other_programs_are_left_automatic() {
        let xml = crate::io::export_musicxml(&marked()).replace("<software>NovaScore</software>", "<software>Otro</software>");
        let s = crate::io::import_musicxml(&xml).unwrap().score;
        assert!(marks(&s).iter().all(|m| m.0.is_none() && m.1.is_none()));
    }

    #[test]
    fn an_old_file_without_the_fields_opens() {
        let text = serde_json::to_string(&score()).unwrap();
        assert!(["\"stem\"", "\"beam\"", "rehearsal", "numbering", "expression", "system_text"].iter().all(|k| !text.contains(k)));
        assert!(Score::from_nova(&text).is_ok());
    }
}
