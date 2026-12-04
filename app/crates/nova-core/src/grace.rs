//! Grace notes (acciaccaturas and appoggiaturas): small notes before a note that take no room in the measure.

use serde::{Deserialize, Serialize};

use crate::pitches::{apply, PitchEdit};
use crate::{Content, EditError, Event, Pitch, Score};

/// More than this before one note is not written by anyone.
pub const MAX_GRACES: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Grace {
    /// Sounding pitches, like the ones of a note.
    pub pitches: Vec<Pitch>,
    /// Written value (eighth, sixteenth...).
    pub ticks: u32,
    /// Crossed stem: an acciaccatura.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub slash: bool,
    /// Slurred to the main note.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub slur: bool,
}

/// The kinds offered by the interface, with MuseScore's names.
pub const KINDS: [(&str, u32, bool); 5] = [("acciaccatura", 240, true), ("appoggiatura", 240, false), ("grace4", 480, false), ("grace16", 120, false), ("grace32", 60, false)];

impl Grace {
    /// MuseScore's element that marks a chord as this grace note.
    pub fn mscx_tag(&self) -> &'static str {
        if self.slash {
            return "acciaccatura";
        }
        match self.ticks {
            480.. => "grace4",
            240.. => "appoggiatura",
            120.. => "grace16",
            _ => "grace32",
        }
    }
}

/// How long the grace notes of an event of `ticks` take from it when played: `(each, all of them)`.
/// They start on the beat; crossed ones as short as possible, the others with their written value, never more than
/// half of the main note.
pub fn timing(graces: &[Grace], ticks: u32) -> (u32, u32) {
    let n = graces.len() as u32;
    if n == 0 {
        return (0, 0);
    }
    let wanted = if graces.iter().all(|g| g.slash) { 60 * n } else { graces.iter().map(|g| g.ticks).sum() };
    let each = (wanted.min(ticks / 2) / n).max(1);
    (each, each * n)
}

impl Score {
    fn graced(&mut self, part: usize, voice: usize, m: usize, start: u32) -> Result<&mut Event, EditError> {
        let e = self.voice_events_mut(part, voice, m)?.iter_mut().find(|e| e.start == start).ok_or(EditError::OutOfRange)?;
        match e.content {
            Content::Note { .. } => Ok(e),
            Content::Rest => Err(EditError::OutOfRange),
        }
    }

    /// Add a grace note next to the main note, on its highest pitch. Returns its index.
    pub fn add_grace(&mut self, part: usize, voice: usize, m: usize, start: u32, kind: &str) -> Result<usize, EditError> {
        let &(_, ticks, slash) = KINDS.iter().find(|k| k.0 == kind).ok_or(EditError::OutOfRange)?;
        let e = self.graced(part, voice, m, start)?;
        let Content::Note { pitches, .. } = &e.content else { return Err(EditError::OutOfRange) };
        let top = *pitches.iter().max_by_key(|p| p.midi()).ok_or(EditError::OutOfRange)?;
        if e.grace.len() >= MAX_GRACES {
            return Err(EditError::OutOfRange);
        }
        // the first one gets the slur it nearly always has; the others join under it
        let slur = e.grace.is_empty();
        e.grace.push(Grace { pitches: vec![top], ticks, slash, slur });
        Ok(e.grace.len() - 1)
    }

    /// Change the pitch of one grace note.
    pub fn edit_grace(&mut self, part: usize, voice: usize, m: usize, start: u32, index: usize, edit: PitchEdit) -> Result<(), EditError> {
        let transpose = self.parts.get(part).and_then(|p| p.transpose);
        let g = self.graced(part, voice, m, start)?.grace.get_mut(index).ok_or(EditError::OutOfRange)?;
        let new: Option<Vec<Pitch>> = match edit {
            // a new pitch replaces the whole grace chord
            PitchEdit::Set(q) => apply(q, PitchEdit::Set(q), transpose).map(|p| vec![p]),
            other => g.pitches.iter().map(|&p| apply(p, other, transpose)).collect(),
        };
        g.pitches = new.ok_or(EditError::OutOfRange)?;
        Ok(())
    }

    pub fn remove_grace(&mut self, part: usize, voice: usize, m: usize, start: u32, index: usize) -> Result<(), EditError> {
        let e = self.graced(part, voice, m, start)?;
        if index >= e.grace.len() {
            return Err(EditError::OutOfRange);
        }
        e.grace.remove(index);
        Ok(())
    }

    /// Put or remove the slur from the grace notes of an event to its main note.
    pub fn toggle_grace_slur(&mut self, part: usize, voice: usize, m: usize, start: u32) -> Result<(), EditError> {
        let e = self.graced(part, voice, m, start)?;
        let had = e.grace.iter().any(|g| g.slur);
        if e.grace.is_empty() {
            return Err(EditError::OutOfRange);
        }
        for (i, g) in e.grace.iter_mut().enumerate() {
            g.slur = !had && i == 0;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::selection::EventRef;
    use crate::{TimeSig, PPQ};

    fn note(step: u8, alter: i8, octave: i8) -> Pitch {
        Pitch { step, alter, octave }
    }

    fn score() -> Score {
        let mut s = Score::new("t", TimeSig { num: 4, den: 4 }, 0, 2);
        s.put_note(0, 0, 0, 0, PPQ, vec![note(0, 0, 5)]).unwrap();
        s.put_note(0, 0, 0, PPQ, PPQ, vec![note(2, 0, 5)]).unwrap();
        s
    }

    fn graces(s: &Score) -> Vec<(u32, Vec<Grace>)> {
        s.parts[0].measures.iter().flat_map(|m| m.events.iter().filter(|e| !e.grace.is_empty()).map(|e| (e.start, e.grace.clone()))).collect()
    }

    fn midis(s: &Score) -> Vec<i32> {
        graces(s).iter().flat_map(|g| g.1.iter().flat_map(|x| x.pitches.iter().map(|p| p.midi()))).collect()
    }

    #[test]
    fn add_edit_and_remove() {
        let mut s = score();
        assert_eq!(s.add_grace(0, 0, 0, 0, "acciaccatura"), Ok(0));
        assert_eq!(s.add_grace(0, 0, 0, 0, "grace16"), Ok(1));
        assert!(s.add_grace(0, 0, 1, 0, "appoggiatura").is_err(), "not on a rest");
        assert!(s.add_grace(0, 0, 0, 0, "nada").is_err());
        s.edit_grace(0, 0, 0, 0, 1, PitchEdit::Set(note(1, 0, 5))).unwrap();
        s.edit_grace(0, 0, 0, 0, 1, PitchEdit::Alter(1)).unwrap();
        s.edit_grace(0, 0, 0, 0, 0, PitchEdit::Move(-1)).unwrap();
        assert_eq!(midis(&s), vec![71, 75]);
        let g = &graces(&s)[0].1;
        assert_eq!((g[0].slash, g[0].slur, g[1].ticks, g[1].slur), (true, true, 120, false));
        s.toggle_grace_slur(0, 0, 0, 0).unwrap();
        assert!(graces(&s)[0].1.iter().all(|x| !x.slur));
        s.remove_grace(0, 0, 0, 0, 0).unwrap();
        assert!(s.remove_grace(0, 0, 0, 0, 5).is_err());
        assert_eq!(midis(&s), vec![75]);
        // the measure keeps its content, and deleting the note takes the grace with it
        assert_eq!(s.parts[0].measures[0].events.iter().map(|e| e.ticks).sum::<u32>(), 4 * PPQ);
        s.delete_event(0, 0, 0, 0).unwrap();
        assert!(graces(&s).is_empty());
    }

    #[test]
    fn they_go_with_the_note_when_a_passage_is_transposed_or_its_value_changes() {
        let mut s = score();
        s.add_grace(0, 0, 0, 0, "appoggiatura").unwrap();
        s.transpose_events(&[EventRef { part: 0, voice: 0, measure: 0, start: 0 }], 2).unwrap();
        assert_eq!(midis(&s), vec![74]);
        s.transpose_range(0, 1, -2).unwrap();
        assert_eq!(midis(&s), vec![72]);
        // moving one note alone leaves the grace where it is
        s.transpose_event(0, 0, 0, 0, 4).unwrap();
        assert_eq!(midis(&s), vec![72]);
        s.set_duration(0, 0, 0, 0, 2 * PPQ).unwrap();
        s.make_tuplet(0, 0, 0, 0, 3, 2).unwrap();
        assert_eq!(graces(&s).iter().map(|g| g.0).collect::<Vec<_>>(), vec![0]);
    }

    #[test]
    fn they_are_played_on_the_beat_out_of_the_main_note() {
        let mut s = score();
        s.add_grace(0, 0, 0, 0, "acciaccatura").unwrap();
        s.add_grace(0, 0, 0, PPQ, "appoggiatura").unwrap();
        let heard: Vec<(u32, u32, i32)> = crate::io::sounds(&s).iter().map(|x| (x.start, x.ticks, x.midi)).collect();
        assert_eq!(heard, vec![(0, 60, 72), (60, PPQ - 60, 72), (PPQ, 240, 76), (PPQ + 240, 240, 76)]);
    }

    #[test]
    fn they_survive_musicxml_and_mscz() {
        let mut s = score();
        s.add_grace(0, 0, 0, 0, "acciaccatura").unwrap();
        s.edit_grace(0, 0, 0, 0, 0, PitchEdit::Set(note(1, 0, 5))).unwrap();
        for kind in ["grace16", "grace32", "grace4"] {
            s.add_grace(0, 0, 0, PPQ, kind).unwrap();
        }
        s.toggle_grace_slur(0, 0, 0, PPQ).unwrap();
        let xml = crate::io::export_musicxml(&s);
        let from_xml = crate::io::import_musicxml(&xml).unwrap().score;
        assert_eq!(graces(&from_xml), graces(&s), "{xml}");
        let from_mscz = crate::mscx::import_mscz(&crate::mscx_write::export_mscz(&s, "t").unwrap()).unwrap();
        assert_eq!(graces(&from_mscz.score), graces(&s));
    }

    #[test]
    fn the_sample_file_is_read() {
        let r = crate::io::import_musicxml(include_str!("../../../../samples/adornos.musicxml")).unwrap();
        let g = graces(&r.score);
        assert_eq!(g.iter().map(|x| x.1.len()).collect::<Vec<_>>(), vec![1, 1, 3, 1, 1, 1]);
        assert!(g[0].1[0].slash && g[0].1[0].slur && !g[1].1[0].slash);
        assert_eq!(g[4].1[0].pitches.len(), 2);
    }

    #[test]
    fn an_old_file_without_the_field_opens() {
        let text = serde_json::to_string(&score()).unwrap();
        assert!(!text.contains("grace") && Score::from_nova(&text).is_ok());
    }
}
