//! Edits over a selection: any set of events (several parts, voices and measures) changed as one step.

use serde::{Deserialize, Serialize};

use crate::{Artic, Content, Dynamic, EditError, Event, Pitch, Score, SpPos, Spanner};

/// One event of the score.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventRef {
    pub part: usize,
    pub voice: usize,
    pub measure: usize,
    pub start: u32,
}

/// The stretch of one voice that a "remove expression" acts on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceSpan {
    pub part: usize,
    pub voice: usize,
    pub from: SpPos,
    pub to: SpPos,
}

impl Score {
    pub(crate) fn event(&self, r: EventRef) -> Option<&Event> {
        self.parts.get(r.part)?.measures.get(r.measure)?.voice(r.voice)?.iter().find(|e| e.start == r.start)
    }

    pub(crate) fn event_mut(&mut self, r: EventRef) -> Option<&mut Event> {
        self.parts.get_mut(r.part)?.measures.get_mut(r.measure)?.voice_mut(r.voice)?.iter_mut().find(|e| e.start == r.start)
    }

    /// The references that point to a note or chord.
    pub(crate) fn notes_of(&self, refs: &[EventRef]) -> Vec<EventRef> {
        refs.iter().copied().filter(|&r| matches!(self.event(r).map(|e| &e.content), Some(Content::Note { .. }))).collect()
    }

    /// Turn every selected note into a rest. Selected rests are left as they are, so a selection of rests changes nothing.
    pub fn delete_events(&mut self, refs: &[EventRef]) -> Result<(), EditError> {
        // deleting only merges rests, so the notes still to delete keep their place
        for r in self.notes_of(refs) {
            if self.event(r).is_some() {
                self.delete_event(r.part, r.voice, r.measure, r.start)?;
            }
        }
        Ok(())
    }

    /// Move every selected note by `semitones`. Percussion parts are left alone unless nothing else is selected.
    /// Nothing changes if any note would leave the MIDI range.
    pub fn transpose_events(&mut self, refs: &[EventRef], semitones: i32) -> Result<(), EditError> {
        let mut notes = self.notes_of(refs);
        if notes.iter().any(|r| !self.parts[r.part].percussion) {
            notes.retain(|r| !self.parts[r.part].percussion);
        }
        if notes.is_empty() || semitones == 0 {
            return Err(EditError::OutOfRange);
        }
        let fits = |p: &Pitch| (0..=127).contains(&(p.midi() + semitones));
        if !notes.iter().all(|&r| matches!(self.event(r).map(|e| &e.content), Some(Content::Note { pitches, .. }) if pitches.iter().all(fits))) {
            return Err(EditError::OutOfRange);
        }
        for r in notes {
            self.transpose_event(r.part, r.voice, r.measure, r.start, semitones)?;
            if let Some(e) = self.event_mut(r) {
                for q in e.grace.iter_mut().flat_map(|g| g.pitches.iter_mut()) {
                    *q = crate::Pitch::from_midi((q.midi() + semitones).clamp(0, 127), semitones > 0);
                }
            }
        }
        Ok(())
    }

    /// Add the articulation to every selected note, or remove it when all of them have it. Returns true when added.
    pub fn toggle_articulation_events(&mut self, refs: &[EventRef], a: Artic) -> Result<bool, EditError> {
        let notes = self.notes_of(refs);
        if notes.is_empty() {
            return Err(EditError::OutOfRange);
        }
        let all_have = notes.iter().all(|&r| self.event(r).is_some_and(|e| e.articulations.contains(&a)));
        for r in notes {
            let e = self.event_mut(r).ok_or(EditError::OutOfRange)?;
            if all_have {
                e.articulations.retain(|x| *x != a);
            } else if !e.articulations.contains(&a) {
                e.articulations.push(a);
            }
        }
        Ok(!all_have)
    }

    /// Put the dynamic on every referenced event, or remove it when all of them already have it.
    pub fn set_dynamic_events(&mut self, refs: &[EventRef], d: Option<Dynamic>) -> Result<(), EditError> {
        if refs.is_empty() || refs.iter().any(|&r| self.event(r).is_none()) {
            return Err(EditError::OutOfRange);
        }
        let all_have = refs.iter().all(|&r| self.event(r).is_some_and(|e| e.dynamic == d));
        for &r in refs {
            self.event_mut(r).ok_or(EditError::OutOfRange)?.dynamic = if all_have { None } else { d };
        }
        Ok(())
    }

    /// Spanners of several parts at once: add the missing ones, or remove them all when every one exists.
    /// Returns true when added.
    pub fn toggle_spanners(&mut self, list: &[(usize, Spanner)]) -> Result<bool, EditError> {
        if list.is_empty() {
            return Err(EditError::OutOfRange);
        }
        let all_exist = list.iter().all(|(p, sp)| self.parts.get(*p).is_some_and(|part| part.spanners.iter().any(|x| x.same_line(sp))));
        for (p, sp) in list {
            if all_exist {
                self.toggle_spanner(*p, *sp)?;
            } else {
                self.add_spanner(*p, *sp)?;
            }
        }
        Ok(!all_exist)
    }

    /// Remove the slurs, hairpins and lines that overlap each span. Returns how many.
    pub fn remove_spanners_spans(&mut self, spans: &[VoiceSpan]) -> Result<usize, EditError> {
        let mut n = 0;
        for s in spans {
            n += self.remove_spanners_in(s.part, s.voice, s.from, s.to)?;
        }
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Clef, Document, SpannerKind, TimeSig};

    fn pitch(step: u8) -> Pitch {
        Pitch { step, alter: 0, octave: 4 }
    }
    fn r(part: usize, voice: usize, measure: usize, start: u32) -> EventRef {
        EventRef { part, voice, measure, start }
    }
    /// Two parts with a C D in the first measure, and a second voice in the first part.
    fn score() -> Score {
        let mut s = Score::new("t", TimeSig { num: 4, den: 4 }, 0, 2);
        s.add_part("Violín", Clef::Treble, 40, false);
        for p in 0..2 {
            s.put_note(p, 0, 0, 0, 480, vec![pitch(0)]).unwrap();
            s.put_note(p, 0, 0, 480, 480, vec![pitch(1)]).unwrap();
        }
        s.put_note(0, 1, 0, 0, 960, vec![pitch(4)]).unwrap();
        s
    }
    fn all() -> Vec<EventRef> {
        vec![r(0, 0, 0, 0), r(0, 0, 0, 480), r(0, 0, 0, 960), r(0, 1, 0, 0), r(1, 0, 0, 0), r(1, 0, 0, 480)]
    }
    fn notes(s: &Score) -> usize {
        s.parts.iter().flat_map(|p| p.measures.iter()).flat_map(|m| m.events.iter().chain(m.voices.iter().flatten())).filter(|e| matches!(e.content, Content::Note { .. })).count()
    }

    #[test]
    fn delete_over_parts_and_voices_leaves_whole_measure_rests() {
        let mut s = score();
        s.delete_events(&all()).unwrap();
        assert_eq!(notes(&s), 0);
        assert_eq!(s.parts[0].measures[0].events.len(), 1);
        assert!(s.parts[0].measures[0].voice(1).is_none());
        // only rests selected: nothing happens
        let before = s.clone();
        s.delete_events(&[r(0, 0, 0, 0)]).unwrap();
        assert_eq!(s, before);
    }

    #[test]
    fn transpose_moves_every_note_or_none() {
        let mut s = score();
        s.transpose_events(&all(), 2).unwrap();
        assert_eq!(s.event(r(1, 0, 0, 0)).unwrap().content, Content::note(vec![pitch(1)], false));
        let before = s.clone();
        assert!(s.transpose_events(&all(), 100).is_err());
        assert_eq!(s, before);
    }

    #[test]
    fn articulations_and_dynamics_toggle_for_the_whole_set() {
        let mut s = score();
        s.toggle_articulation_events(&[r(0, 0, 0, 0)], Artic::Staccato).unwrap();
        // one of them has it: add to the rest
        assert!(s.toggle_articulation_events(&all(), Artic::Staccato).unwrap());
        assert!(s.event(r(1, 0, 0, 480)).unwrap().articulations.contains(&Artic::Staccato));
        assert!(!s.toggle_articulation_events(&all(), Artic::Staccato).unwrap());
        assert!(s.event(r(0, 0, 0, 0)).unwrap().articulations.is_empty());
        let firsts = [r(0, 0, 0, 0), r(1, 0, 0, 0)];
        s.set_dynamic_events(&firsts, Dynamic::from_name("p")).unwrap();
        assert!(firsts.iter().all(|&f| s.event(f).unwrap().dynamic.is_some()));
        s.set_dynamic_events(&firsts, Dynamic::from_name("p")).unwrap();
        assert!(firsts.iter().all(|&f| s.event(f).unwrap().dynamic.is_none()));
    }

    #[test]
    fn spanners_of_several_parts_toggle_together_and_failures_change_nothing() {
        let sp = Spanner { kind: SpannerKind::Slur, voice: 0, start: SpPos { measure: 0, tick: 0 }, end: SpPos { measure: 0, tick: 480 }, endings: 0, adjust: Default::default(), part_adjust: Default::default() };
        let mut doc = Document::new(score());
        doc.edit(|s| s.toggle_spanner(0, sp).map(|_| ())).unwrap();
        assert!(doc.edit(|s| s.toggle_spanners(&[(0, sp), (1, sp)])).unwrap());
        assert_eq!((doc.score.parts[0].spanners.len(), doc.score.parts[1].spanners.len()), (1, 1));
        assert!(!doc.edit(|s| s.toggle_spanners(&[(0, sp), (1, sp)])).unwrap());
        assert!(doc.score.parts.iter().all(|p| p.spanners.is_empty()));
        // the second entry is invalid: the first one must not stay
        let before = doc.score.clone();
        assert!(doc.edit(|s| s.toggle_spanners(&[(0, sp), (9, sp)])).is_err());
        assert_eq!(doc.score, before);
    }
}
