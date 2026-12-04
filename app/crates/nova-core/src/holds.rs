//! Fermatas, breath marks and caesuras.

use serde::{Deserialize, Serialize};

use crate::selection::EventRef;
use crate::{EditError, ExtraPlace, Score};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Fermata {
    Normal,
    /// Angled sign: a shorter hold.
    Short,
    /// Square sign: a longer hold.
    Long,
}

impl Fermata {
    /// How many times longer the held note sounds.
    pub fn stretch(self) -> f64 {
        match self {
            Fermata::Short => 1.5,
            Fermata::Normal => 2.0,
            Fermata::Long => 3.0,
        }
    }

    /// MuseScore symbol name; the second and fourth voices write it below the staff.
    pub fn mscx_name(self, below: bool) -> String {
        let kind = match self {
            Fermata::Normal => "",
            Fermata::Short => "Short",
            Fermata::Long => "Long",
        };
        format!("fermata{kind}{}", if below { "Below" } else { "Above" })
    }

    pub fn from_mscx(name: &str) -> Option<Fermata> {
        match name.strip_suffix("Above").or_else(|| name.strip_suffix("Below"))? {
            "fermata" => Some(Fermata::Normal),
            "fermataShort" => Some(Fermata::Short),
            "fermataLong" => Some(Fermata::Long),
            _ => None,
        }
    }

    /// Content of the MusicXML <fermata> element.
    pub fn xml_name(self) -> &'static str {
        match self {
            Fermata::Normal => "normal",
            Fermata::Short => "angled",
            Fermata::Long => "square",
        }
    }

    pub fn from_xml(name: &str) -> Option<Fermata> {
        match name {
            "" | "normal" => Some(Fermata::Normal),
            "angled" => Some(Fermata::Short),
            "square" => Some(Fermata::Long),
            _ => None,
        }
    }
}

/// A pause written after a note.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Breath {
    Comma,
    Caesura,
}

impl Breath {
    pub fn mscx_name(self) -> &'static str {
        match self {
            Breath::Comma => "breathMarkComma",
            Breath::Caesura => "caesura",
        }
    }

    pub fn from_mscx(name: &str) -> Option<Breath> {
        match name {
            "breathMarkComma" => Some(Breath::Comma),
            "caesura" => Some(Breath::Caesura),
            _ => None,
        }
    }

    /// Sounding length of a note of `ticks` followed by this mark: it is released early, no time is added.
    pub fn shorten(self, ticks: u32) -> u32 {
        match self {
            Breath::Comma => ticks - (ticks / 4).min(120),
            Breath::Caesura => ticks - (ticks / 2).min(240),
        }
    }
}

/// One of the signs, as the interface names them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hold {
    Fermata(Fermata),
    Breath(Breath),
}

impl Hold {
    pub fn from_name(name: &str) -> Option<Hold> {
        Some(match name {
            "comma" => Hold::Breath(Breath::Comma),
            "caesura" => Hold::Breath(Breath::Caesura),
            other => Hold::Fermata(Fermata::from_xml(other).filter(|_| !other.is_empty())?),
        })
    }
}

impl Score {
    pub fn toggle_hold(&mut self, refs: &[EventRef], hold: Hold) -> Result<bool, EditError> {
        match hold {
            Hold::Fermata(f) => self.toggle_fermata(refs, f),
            Hold::Breath(b) => self.toggle_breath(refs, b),
        }
    }

    fn has_all(&self, refs: &[EventRef], has: impl Fn(&crate::Event) -> bool) -> Result<bool, EditError> {
        if refs.is_empty() || refs.iter().any(|&r| self.event(r).is_none()) {
            return Err(EditError::OutOfRange);
        }
        Ok(refs.iter().all(|&r| self.event(r).is_some_and(&has)))
    }

    /// Put the fermata on every referenced note or rest, or remove it when all of them have it. True when added.
    pub fn toggle_fermata(&mut self, refs: &[EventRef], f: Fermata) -> Result<bool, EditError> {
        let all = self.has_all(refs, |e| e.fermata == Some(f))?;
        for &r in refs {
            let e = self.event_mut(r).ok_or(EditError::OutOfRange)?;
            e.fermata = (!all).then_some(f);
            // whatever MuseScore had written there is replaced
            e.extras.retain(|x| !x.xml.starts_with("<Fermata"));
        }
        Ok(!all)
    }

    /// The same for a breath mark or caesura.
    pub fn toggle_breath(&mut self, refs: &[EventRef], b: Breath) -> Result<bool, EditError> {
        let all = self.has_all(refs, |e| e.breath == Some(b))?;
        for &r in refs {
            let e = self.event_mut(r).ok_or(EditError::OutOfRange)?;
            e.breath = (!all).then_some(b);
            e.extras.retain(|x| !(x.place == ExtraPlace::After && x.xml.starts_with("<Breath")));
            // kept MuseScore markup of a breath travels before the next event of the voice
            let (end, len) = (r.start + e.ticks, self.measure_len(r.measure));
            let next = if end < len { EventRef { start: end, ..r } } else { EventRef { measure: r.measure + 1, start: 0, ..r } };
            if let Some(n) = self.event_mut(next) {
                n.extras.retain(|x| !(x.place == ExtraPlace::Before && x.xml.starts_with("<Breath")));
            }
        }
        Ok(!all)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Content, Pitch, TimeSig, PPQ};

    fn score() -> Score {
        let mut s = Score::new("t", TimeSig { num: 4, den: 4 }, 0, 3);
        for beat in 0..4u32 {
            s.put_note(0, 0, 0, beat * PPQ, PPQ, vec![Pitch { step: beat as u8, alter: 0, octave: 5 }]).unwrap();
        }
        s
    }

    fn at(measure: usize, start: u32) -> EventRef {
        EventRef { part: 0, voice: 0, measure, start }
    }

    fn marks(s: &Score) -> Vec<(Option<Fermata>, Option<Breath>)> {
        s.parts[0].measures.iter().flat_map(|m| m.events.iter().map(|e| (e.fermata, e.breath))).collect()
    }

    #[test]
    fn toggling_on_notes_and_rests() {
        let mut s = score();
        assert!(s.toggle_fermata(&[at(0, 0), at(1, 0)], Fermata::Normal).unwrap());
        // another kind replaces; the same one on all of them removes
        assert!(s.toggle_fermata(&[at(0, 0)], Fermata::Long).unwrap());
        assert!(s.toggle_breath(&[at(0, PPQ)], Breath::Comma).unwrap());
        assert_eq!(marks(&s)[..2], [(Some(Fermata::Long), None), (None, Some(Breath::Comma))]);
        assert!(!s.toggle_fermata(&[at(1, 0)], Fermata::Normal).unwrap());
        assert!(!s.toggle_breath(&[at(0, PPQ)], Breath::Comma).unwrap());
        assert!(s.toggle_fermata(&[at(0, 7)], Fermata::Normal).is_err() && s.toggle_breath(&[], Breath::Comma).is_err());
    }

    #[test]
    fn they_stay_when_the_note_is_deleted() {
        let mut s = score();
        s.toggle_fermata(&[at(0, PPQ)], Fermata::Short).unwrap();
        s.delete_event(0, 0, 0, PPQ).unwrap();
        s.delete_event(0, 0, 0, 0).unwrap();
        let e: Vec<_> = s.parts[0].measures[0].events.iter().map(|e| (e.start, e.content == Content::Rest, e.fermata)).collect();
        assert_eq!(e[..2], [(0, true, None), (PPQ, true, Some(Fermata::Short))]);
    }

    #[test]
    fn they_follow_a_change_of_value_and_a_tuplet() {
        let mut s = score();
        s.toggle_fermata(&[at(0, 0)], Fermata::Normal).unwrap();
        s.toggle_breath(&[at(0, 0)], Breath::Comma).unwrap();
        s.set_duration(0, 0, 0, 0, 2 * PPQ).unwrap();
        assert_eq!(marks(&s)[0], (Some(Fermata::Normal), Some(Breath::Comma)));
        s.make_tuplet(0, 0, 0, 0, 3, 2).unwrap();
        assert_eq!(marks(&s)[..3], [(Some(Fermata::Normal), None), (None, None), (None, Some(Breath::Comma))]);
    }

    #[test]
    fn a_fermata_slows_the_clock_and_a_breath_shortens_the_note() {
        let mut s = score();
        s.tempo = 120;
        s.toggle_fermata(&[at(0, PPQ)], Fermata::Normal).unwrap();
        assert_eq!(s.tempo_map(), vec![(0, 120), (PPQ, 60), (2 * PPQ, 120)]);
        s.toggle_breath(&[at(0, 0)], Breath::Comma).unwrap();
        s.toggle_breath(&[at(0, 3 * PPQ)], Breath::Caesura).unwrap();
        let lengths: Vec<u32> = crate::io::sounds(&s).iter().map(|x| x.ticks).collect();
        assert_eq!(lengths, vec![PPQ - 120, PPQ, PPQ, PPQ - 240]);
    }

    #[test]
    fn they_survive_musicxml_and_mscz() {
        let mut s = score();
        s.toggle_fermata(&[at(0, 0)], Fermata::Normal).unwrap();
        s.toggle_fermata(&[at(0, PPQ)], Fermata::Short).unwrap();
        s.toggle_fermata(&[at(0, 2 * PPQ)], Fermata::Long).unwrap();
        s.toggle_fermata(&[at(1, 0)], Fermata::Normal).unwrap();
        s.toggle_breath(&[at(0, PPQ)], Breath::Comma).unwrap();
        s.toggle_breath(&[at(0, 3 * PPQ)], Breath::Caesura).unwrap();
        let xml = crate::io::export_musicxml(&s);
        let bytes = crate::mscx_write::export_mscz(&s, "t").unwrap();
        let from_mscz = crate::mscx::import_mscz(&bytes).unwrap();
        assert_eq!(marks(&crate::io::import_musicxml(&xml).unwrap().score), marks(&s), "{xml}");
        assert_eq!(marks(&from_mscz.score), marks(&s));
        assert!(!from_mscz.warnings.iter().any(|w| w.contains("calderones")), "{:?}", from_mscz.warnings);
        // and once more, without piling up copies
        let again = crate::mscx_write::export_mscx(&from_mscz.score);
        assert_eq!((again.matches("<Fermata>").count(), again.matches("<Breath>").count()), (4, 2));
    }

    #[test]
    fn an_old_file_without_the_fields_opens() {
        let s = score();
        let text = serde_json::to_string(&s).unwrap();
        assert!(!text.contains("fermata") && !text.contains("breath"));
        assert!(Score::from_nova(&text).is_ok());
    }
}
