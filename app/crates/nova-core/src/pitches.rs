//! Editing single pitches: accidentals, enharmonic spelling, moving or removing one note of a chord.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{Content, EditError, ExtraPlace, Pitch, Score, Transpose};

const SEMI: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PitchEdit {
    /// Give the note this accidental (-2..=2), keeping its place on the staff.
    Alter(i8),
    /// Next spelling of the same sound (C♯ → D♭ → B𝄪 → C♯).
    Enharmonic,
    /// Move by semitones, spelled with sharps upwards and flats downwards.
    Move(i32),
    /// Become exactly this sounding pitch (a note dragged to another line).
    Set(Pitch),
}

/// The new sounding pitch; `None` when it cannot be done. Accidentals and spelling are those the player reads.
pub(crate) fn apply(p: Pitch, edit: PitchEdit, transpose: Option<Transpose>) -> Option<Pitch> {
    let written = transpose.map_or(p, |t| t.to_written(p));
    // a written spelling is only usable if its sounding one reads back the same
    let sounding = |w: Pitch| match transpose {
        None => Some(w),
        Some(t) => Some(t.to_sounding(w)).filter(|&s| t.to_written(s) == w),
    };
    let new = match edit {
        PitchEdit::Alter(alter) if (-2..=2).contains(&alter) => sounding(Pitch { alter, ..written }),
        PitchEdit::Alter(_) => None,
        PitchEdit::Enharmonic => {
            let midi = written.midi();
            let place = |q: &Pitch| q.octave as i32 * 7 + q.step as i32;
            let mut all: Vec<Pitch> = (0..7u8)
                .flat_map(|step| (-2..=2i8).map(move |alter| (step, alter)))
                .filter_map(|(step, alter)| {
                    let c = midi - alter as i32 - SEMI[step as usize];
                    (c.rem_euclid(12) == 0).then(|| Pitch { step, alter, octave: (c.div_euclid(12) - 1) as i8 })
                })
                .collect();
            all.sort_by_key(place);
            let after = all.iter().position(|q| place(q) > place(&written)).unwrap_or(0);
            all.rotate_left(after);
            all.into_iter().filter(|&q| q != written).find_map(sounding)
        }
        PitchEdit::Move(semitones) => Some(Pitch::from_midi(p.midi() + semitones, semitones > 0)),
        PitchEdit::Set(q) => Some(q).filter(|q| q.step < 7 && (-2..=2).contains(&q.alter)),
    };
    new.filter(|q| (0..=127).contains(&q.midi()))
}

impl Score {
    /// Events of one voice of a part in order, as (measure, index).
    fn voice_positions(&self, part: usize, voice: usize) -> Vec<(usize, usize)> {
        self.parts[part]
            .measures
            .iter()
            .enumerate()
            .flat_map(|(m, me)| (0..me.voice(voice).map_or(0, |es| es.len())).map(move |i| (m, i)))
            .collect()
    }

    fn position_of(&self, part: usize, voice: usize, m: usize, start: u32) -> Result<(Vec<(usize, usize)>, usize), EditError> {
        let events = self.parts.get(part).and_then(|p| p.measures.get(m)).and_then(|me| me.voice(voice)).ok_or(EditError::OutOfRange)?;
        let i = events.iter().position(|e| e.start == start).ok_or(EditError::OutOfRange)?;
        let all = self.voice_positions(part, voice);
        let at = all.iter().position(|&x| x == (m, i)).ok_or(EditError::OutOfRange)?;
        Ok((all, at))
    }

    fn content(&self, part: usize, voice: usize, at: (usize, usize)) -> &Content {
        &self.parts[part].measures[at.0].voice(voice).expect("listed voice")[at.1].content
    }

    /// Change one pitch of a note (`which`, its MIDI number) or all of them (`None`). Notes tied to it change with it,
    /// so the tie is kept. Refused when two notes of a chord would end up on the same sound.
    pub fn edit_pitch(&mut self, part: usize, voice: usize, m: usize, start: u32, which: Option<i32>, edit: PitchEdit) -> Result<(), EditError> {
        let (all, at) = self.position_of(part, voice, m, start)?;
        let Content::Note { pitches, .. } = self.content(part, voice, all[at]) else { return Err(EditError::OutOfRange) };
        let chosen: Vec<i32> = pitches.iter().map(|p| p.midi()).filter(|&x| which.is_none_or(|w| w == x)).collect();
        if chosen.is_empty() {
            return Err(EditError::OutOfRange);
        }
        // is the note at `a` tied to the same sound at `a + 1`?
        let tied = |a: usize, midi: i32| {
            let has = |i: usize| matches!(self.content(part, voice, all[i]), Content::Note { pitches, .. } if pitches.iter().any(|p| p.midi() == midi));
            a + 1 < all.len()
                && all[a + 1].0 - all[a].0 <= 1
                && matches!(self.content(part, voice, all[a]), Content::Note { tie: true, .. })
                && has(a)
                && has(a + 1)
        };
        let mut changes: BTreeMap<usize, Vec<i32>> = BTreeMap::new();
        for midi in chosen {
            let mut first = at;
            while first > 0 && tied(first - 1, midi) {
                first -= 1;
            }
            let mut last = at;
            while tied(last, midi) {
                last += 1;
            }
            for i in first..=last {
                changes.entry(i).or_default().push(midi);
            }
        }
        let transpose = self.parts[part].transpose;
        for (i, midis) in changes {
            let (mi, ei) = all[i];
            let e = &mut self.parts[part].measures[mi].voice_mut(voice).expect("listed voice")[ei];
            let Content::Note { pitches, tie } = &e.content else { continue };
            let mut new = pitches.clone();
            for p in new.iter_mut().filter(|p| midis.contains(&p.midi())) {
                *p = apply(*p, edit, transpose).ok_or(EditError::OutOfRange)?;
            }
            let content = Content::note(new, *tie);
            if matches!(&content, Content::Note { pitches: n, .. } if n.len() != pitches.len()) {
                return Err(EditError::OutOfRange);
            }
            e.content = content;
            if edit != PitchEdit::Enharmonic {
                e.extras.retain(|x| !matches!(x.place, ExtraPlace::Note(_)));
                e.strings.clear();
            }
        }
        Ok(())
    }

    /// Remove one pitch from a chord; removing the last pitch turns the event into a rest. Ties left without a
    /// note to reach are dropped.
    pub fn remove_pitch(&mut self, part: usize, voice: usize, m: usize, start: u32, midi: i32) -> Result<(), EditError> {
        let (all, at) = self.position_of(part, voice, m, start)?;
        let Content::Note { pitches, .. } = self.content(part, voice, all[at]) else { return Err(EditError::OutOfRange) };
        if !pitches.iter().any(|p| p.midi() == midi) {
            return Err(EditError::OutOfRange);
        }
        if pitches.len() == 1 {
            self.delete_event(part, voice, m, start)?;
        } else {
            let (mi, ei) = all[at];
            let e = &mut self.parts[part].measures[mi].voice_mut(voice).expect("listed voice")[ei];
            if let Content::Note { pitches, .. } = &mut e.content {
                pitches.retain(|p| p.midi() != midi);
            }
            e.extras.retain(|x| !matches!(x.place, ExtraPlace::Note(_)));
            e.strings.clear();
        }
        // deleting may have changed the events of the voice
        let all = self.voice_positions(part, voice);
        let here = all.iter().position(|&(mi, ei)| mi == m && self.parts[part].measures[mi].voice(voice).is_some_and(|es| es[ei].start == start));
        let Some(here) = here else { return Ok(()) };
        for i in here.saturating_sub(1)..=here {
            let next: Vec<i32> = match all.get(i + 1).map(|&x| self.content(part, voice, x)) {
                Some(Content::Note { pitches, .. }) => pitches.iter().map(|p| p.midi()).collect(),
                _ => Vec::new(),
            };
            let (mi, ei) = all[i];
            if let Content::Note { pitches, tie } = &mut self.parts[part].measures[mi].voice_mut(voice).expect("listed voice")[ei].content {
                *tie = *tie && pitches.iter().any(|p| next.contains(&p.midi()));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{TimeSig, PPQ};

    fn p(step: u8, alter: i8, octave: i8) -> Pitch {
        Pitch { step, alter, octave }
    }

    fn score(chord: Vec<Pitch>) -> Score {
        let mut s = Score::new("t", TimeSig { num: 4, den: 4 }, 0, 2);
        s.put_note(0, 0, 0, 0, PPQ * 4, chord).unwrap();
        s
    }

    fn notes(s: &Score, m: usize) -> (Vec<Pitch>, bool) {
        match &s.parts[0].measures[m].events[0].content {
            Content::Note { pitches, tie } => (pitches.clone(), *tie),
            Content::Rest => (Vec::new(), false),
        }
    }

    #[test]
    fn accidentals_apply_to_one_note_or_the_chord() {
        let mut s = score(vec![p(0, 0, 4), p(2, 0, 4)]);
        s.edit_pitch(0, 0, 0, 0, Some(60), PitchEdit::Alter(2)).unwrap();
        assert_eq!(notes(&s, 0).0, vec![p(0, 2, 4), p(2, 0, 4)]);
        s.edit_pitch(0, 0, 0, 0, None, PitchEdit::Alter(-2)).unwrap();
        assert_eq!(notes(&s, 0).0, vec![p(0, -2, 4), p(2, -2, 4)]);
        // a second note on the same sound is refused: E𝄫 and D are one key
        let mut s = score(vec![p(1, 0, 4), p(2, 0, 4)]);
        assert!(s.edit_pitch(0, 0, 0, 0, Some(64), PitchEdit::Alter(-2)).is_err());
        assert!(s.edit_pitch(0, 0, 0, 0, Some(61), PitchEdit::Alter(1)).is_err());
        assert!(s.edit_pitch(0, 0, 0, 0, None, PitchEdit::Alter(3)).is_err());
    }

    #[test]
    fn enharmonic_cycles_through_the_spellings() {
        let mut s = score(vec![p(0, 1, 4)]);
        let mut seen = Vec::new();
        for _ in 0..3 {
            let midi = notes(&s, 0).0[0].midi();
            s.edit_pitch(0, 0, 0, 0, Some(midi), PitchEdit::Enharmonic).unwrap();
            seen.push(notes(&s, 0).0[0]);
        }
        assert_eq!(seen, vec![p(1, -1, 4), p(6, 2, 3), p(0, 1, 4)]);
        // across the octave: B♯3 is C4
        let mut s = score(vec![p(0, 0, 4)]);
        s.edit_pitch(0, 0, 0, 0, None, PitchEdit::Enharmonic).unwrap();
        assert_eq!(notes(&s, 0).0, vec![p(1, -2, 4)]);
        s.edit_pitch(0, 0, 0, 0, None, PitchEdit::Enharmonic).unwrap();
        assert_eq!(notes(&s, 0).0, vec![p(6, 1, 3)]);
    }

    #[test]
    fn transposing_instruments_change_what_the_player_reads() {
        // a B♭ instrument sounding B♭3 reads C4; a written sharp sounds B3
        let bb = Transpose { diatonic: -1, chromatic: -2 };
        let mut s = score(vec![p(6, -1, 3)]);
        s.parts[0].transpose = Some(bb);
        s.edit_pitch(0, 0, 0, 0, None, PitchEdit::Alter(1)).unwrap();
        assert_eq!(bb.to_written(notes(&s, 0).0[0]), p(0, 1, 4));
        s.edit_pitch(0, 0, 0, 0, None, PitchEdit::Enharmonic).unwrap();
        assert_eq!(bb.to_written(notes(&s, 0).0[0]), p(1, -1, 4));
    }

    #[test]
    fn tied_notes_change_and_are_removed_together() {
        let mut s = score(vec![p(0, 0, 4), p(2, 0, 4)]);
        s.put_note(0, 0, 1, 0, PPQ * 4, vec![p(0, 0, 4), p(2, 0, 4)]).unwrap();
        s.toggle_tie(0, 0, 0, 0).unwrap();
        // from the second note of the tie, the first changes too
        s.edit_pitch(0, 0, 1, 0, Some(60), PitchEdit::Move(1)).unwrap();
        assert_eq!((notes(&s, 0), notes(&s, 1).0), ((vec![p(0, 1, 4), p(2, 0, 4)], true), vec![p(0, 1, 4), p(2, 0, 4)]));
        // removing one keeps the tie of the other; removing that one too drops it
        s.remove_pitch(0, 0, 1, 0, 61).unwrap();
        assert!(notes(&s, 0).1);
        s.remove_pitch(0, 0, 1, 0, 64).unwrap();
        assert_eq!((notes(&s, 0).1, notes(&s, 1).0.len()), (false, 0));
        assert!(s.remove_pitch(0, 0, 0, 0, 99).is_err());
    }

    #[test]
    fn a_note_can_be_set_to_another_pitch() {
        let mut s = score(vec![p(0, 0, 4), p(2, 0, 4)]);
        s.edit_pitch(0, 0, 0, 0, Some(64), PitchEdit::Set(p(4, 1, 4))).unwrap();
        assert_eq!(notes(&s, 0).0, vec![p(0, 0, 4), p(4, 1, 4)]);
        // onto the other note, the whole chord at once, or not a pitch: refused
        assert!(s.edit_pitch(0, 0, 0, 0, Some(60), PitchEdit::Set(p(4, 1, 4))).is_err());
        assert!(s.edit_pitch(0, 0, 0, 0, None, PitchEdit::Set(p(1, 0, 5))).is_err());
        assert!(s.edit_pitch(0, 0, 0, 0, Some(60), PitchEdit::Set(p(7, 0, 4))).is_err());
        assert!(s.edit_pitch(0, 0, 0, 0, Some(60), PitchEdit::Set(p(0, 0, 11))).is_err());
        assert_eq!(notes(&s, 0).0, vec![p(0, 0, 4), p(4, 1, 4)]);
    }

    #[test]
    fn double_accidentals_survive_the_formats() {
        let mut s = score(vec![p(0, 2, 4), p(4, -2, 4)]);
        s.put_note(0, 0, 1, 0, PPQ * 4, vec![p(6, 1, 3), p(1, -2, 4)].into_iter().take(1).collect()).unwrap();
        let xml = crate::io::export_musicxml(&s);
        let from_xml = crate::io::import_musicxml(&xml).unwrap().score;
        let bytes = crate::mscx_write::export_mscz(&s, "t").unwrap();
        let from_mscz = crate::mscx::import_mscz(&bytes).unwrap().score;
        for other in [from_xml, from_mscz] {
            assert_eq!((notes(&other, 0), notes(&other, 1)), (notes(&s, 0), notes(&s, 1)));
        }
    }
}
