//! Fretted instruments: tuning and capo.
//!
//! The capo follows MuseScore: what is written (notes and fret numbers) is what the hand does, as if the capo were the
//! nut, and everything sounds `capo` semitones higher. Only `io::sounds` adds it.

use crate::tab::{self, Fret, MAX_FRET};
use crate::{Content, EditError, ExtraPlace, Pitch, Score, MAX_VOICES};

/// Highest fret a capo is put on.
pub const MAX_CAPO: u8 = 12;

impl Score {
    /// Tuning (open strings, as `Part::tuning`; `None` takes the tablature away) and capo of an instrument of one
    /// staff. With `keep_frets` the fingering stays and the notes change with the strings; without it the notes stay
    /// and the frets are worked out again.
    pub fn set_guitar(&mut self, part: usize, tuning: Option<Vec<u8>>, capo: u8, keep_frets: bool) -> Result<(), EditError> {
        let Some(p) = self.parts.get(part) else { return Err(EditError::OutOfRange) };
        let bad = tuning.as_ref().is_some_and(|t| t.is_empty() || t.len() > 8 || t.iter().any(|&m| m > 127));
        if p.percussion || self.instrument_staves(part).len() > 1 || capo > MAX_CAPO || bad {
            return Err(EditError::OutOfRange);
        }
        let keep = match (&p.tuning, &tuning) {
            (Some(old), Some(new)) if keep_frets && old != new => {
                // a fingering only carries over to the same number of strings
                if old.len() != new.len() {
                    return Err(EditError::OutOfRange);
                }
                Some((old.clone(), new.clone()))
            }
            _ => None,
        };
        if let Some((old, new)) = keep {
            self.retune_notes(part, &old, &new);
        }
        let p = &mut self.parts[part];
        p.capo = capo;
        p.tuning = tuning;
        if p.tuning.is_none() {
            p.tab_only = false;
        }
        p.unpin_unplayable();
        Ok(())
    }

    /// Move every note by what its string moved, and pin it to that string.
    fn retune_notes(&mut self, part: usize, old: &[u8], new: &[u8]) {
        let n = old.len();
        let sharps: Vec<bool> = (0..self.parts[part].measures.len()).map(|m| self.part_key_at(part, m) >= 0).collect();
        let positions: Vec<_> = (0..MAX_VOICES).map(|v| self.tab_positions(part, v)).collect();
        // how far the string moved; strings are numbered from the last one listed
        let moved = |f: &Fret| new[n - f.string as usize] as i32 - old[n - f.string as usize] as i32;
        for (mi, m) in self.parts[part].measures.iter_mut().enumerate() {
            let flats = !sharps[mi];
            let respell = |p: &Pitch, by: i32| if by == 0 { *p } else { Pitch::from_midi((p.midi() + by).clamp(0, 127), !flats) };
            for (v, events) in std::iter::once(&mut m.events).chain(m.voices.iter_mut()).enumerate() {
                for e in events.iter_mut() {
                    let Content::Note { pitches, .. } = &mut e.content else { continue };
                    let Some(frets) = positions.get(v).and_then(|p| p.get(&(mi, e.start))) else { continue };
                    let before: Vec<i32> = pitches.iter().map(Pitch::midi).collect();
                    let mut notes: Vec<(Pitch, u8)> = pitches.iter().zip(frets).map(|(p, f)| f.as_ref().map_or((*p, 0), |f| (respell(p, moved(f)), f.string))).collect();
                    // what MuseScore keeps about a note goes with it
                    for x in e.extras.iter_mut() {
                        if let ExtraPlace::Note(midi) = x.place {
                            if let Some(i) = before.iter().position(|&b| b == midi) {
                                x.place = ExtraPlace::Note(notes[i].0.midi());
                            }
                        }
                    }
                    // grace notes keep their fingering too
                    let mut hand = frets.iter().flatten().next().map_or(3.0, |f| f.fret as f64);
                    for g in e.grace.iter_mut() {
                        let midis: Vec<i32> = g.pitches.iter().map(Pitch::midi).collect();
                        let at = tab::assign(old, &midis, &[], &mut hand);
                        for (p, f) in g.pitches.iter_mut().zip(at) {
                            if let Some(f) = f {
                                *p = respell(p, moved(&f));
                            }
                        }
                    }
                    notes.sort_by_key(|(p, _)| (p.midi(), p.step));
                    notes.dedup_by_key(|(p, _)| p.midi());
                    *pitches = notes.iter().map(|x| x.0).collect();
                    e.strings = notes.iter().map(|x| x.1).collect();
                }
            }
        }
    }
}

impl crate::Part {
    /// Let go of the chosen strings that can no longer play their note.
    fn unpin_unplayable(&mut self) {
        let Some(tuning) = self.tuning.clone() else { return };
        let n = tuning.len();
        for m in &mut self.measures {
            for e in m.events.iter_mut().chain(m.voices.iter_mut().flatten()) {
                let Content::Note { pitches, .. } = &e.content else { continue };
                for (string, p) in e.strings.iter_mut().zip(pitches) {
                    let fits = *string >= 1 && (*string as usize) <= n && (0..=MAX_FRET).contains(&(p.midi() - tuning[n - *string as usize] as i32));
                    if !fits {
                        *string = 0;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{TimeSig, PPQ};

    /// A guitar with the open sixth string (E2) and the third string at the second fret (A3).
    fn guitar() -> Score {
        let mut s = Score::new_piano("g", TimeSig { num: 4, den: 4 }, 0, 2);
        s.parts.truncate(1);
        s.parts[0].joined = false;
        s.parts[0].tuning = Some(tab::GUITAR.to_vec());
        for (start, midi) in [(0, 40), (480, 57)] {
            s.put(0, 0, 0, start, PPQ, Content::Note { pitches: vec![Pitch::from_midi(midi, true)], tie: false }).unwrap();
        }
        s
    }

    fn midis(s: &Score) -> Vec<i32> {
        s.parts[0].measures[0].events.iter().filter_map(|e| if let Content::Note { pitches, .. } = &e.content { Some(pitches[0].midi()) } else { None }).collect()
    }

    fn frets(s: &Score) -> Vec<Option<(u8, u8)>> {
        let at = s.tab_positions(0, 0);
        [0, 480].iter().map(|&t| at[&(0, t)][0].map(|f| (f.string, f.fret))).collect()
    }

    const DROP_D: [u8; 6] = [38, 45, 50, 55, 59, 64];

    #[test]
    fn a_capo_raises_what_sounds_and_nothing_else() {
        let mut s = guitar();
        let before = frets(&s);
        s.set_guitar(0, s.parts[0].tuning.clone(), 3, false).unwrap();
        assert_eq!(midis(&s), [40, 57]);
        assert_eq!(frets(&s), before);
        assert_eq!(crate::io::sounds(&s).iter().map(|x| x.midi).collect::<Vec<_>>(), [43, 60]);
        assert!(s.set_guitar(0, None, MAX_CAPO + 1, false).is_err());
    }

    #[test]
    fn retuning_keeps_the_sound_or_the_frets() {
        let mut s = guitar();
        assert_eq!(frets(&s), [Some((6, 0)), Some((3, 2))]);
        s.set_guitar(0, Some(DROP_D.to_vec()), 0, false).unwrap();
        assert_eq!(midis(&s), [40, 57], "the same notes");
        assert_eq!(frets(&s)[0], Some((6, 2)), "now two frets up the sixth string");

        let mut s = guitar();
        s.set_guitar(0, Some(DROP_D.to_vec()), 0, true).unwrap();
        assert_eq!(midis(&s), [38, 57], "only the note of the string that moved changes");
        assert_eq!(frets(&s), [Some((6, 0)), Some((3, 2))]);
        assert!(s.set_guitar(0, Some(tab::BASS.to_vec()), 0, true).is_err(), "not onto another number of strings");
    }

    #[test]
    fn a_chosen_string_that_no_longer_reaches_is_let_go() {
        let mut s = guitar();
        s.set_string(0, 0, 0, 0, 40, 6).unwrap();
        // the sixth string raised above the note
        s.set_guitar(0, Some(vec![45, 45, 50, 55, 59, 64]), 0, false).unwrap();
        assert_eq!(s.parts[0].measures[0].events[0].strings, [0]);
    }
}

#[cfg(test)]
mod file_tests {
    use super::*;
    use crate::{TimeSig, PPQ};

    fn with_capo(tab_only: bool) -> Score {
        let mut s = Score::new_piano("g", TimeSig { num: 4, den: 4 }, 0, 2);
        s.parts.truncate(1);
        s.parts[0].joined = false;
        s.parts[0].tuning = Some(vec![38, 45, 50, 55, 59, 64]);
        s.parts[0].tab_only = tab_only;
        s.put(0, 0, 0, 0, PPQ, Content::Note { pitches: vec![Pitch::from_midi(50, true)], tie: false }).unwrap();
        s.set_guitar(0, s.parts[0].tuning.clone(), 2, false).unwrap();
        s
    }

    fn same(a: &Score, b: &Score) {
        assert_eq!((b.parts.len(), b.parts[0].capo, &b.parts[0].tuning, b.parts[0].tab_only), (1, 2, &a.parts[0].tuning, a.parts[0].tab_only));
        assert_eq!(crate::io::sounds(b).iter().map(|x| x.midi).collect::<Vec<_>>(), [52]);
    }

    #[test]
    fn capo_and_tuning_go_to_musescore_and_back() {
        for tab_only in [false, true] {
            let s = with_capo(tab_only);
            let text = crate::mscx_write::export_mscx(&s);
            assert_eq!(text.matches("<Capo>").count(), if tab_only { 1 } else { 2 });
            let back = crate::mscx::import_mscx(&text).unwrap().score;
            same(&s, &back);
            // written again it is still there once per staff
            let again = crate::mscx_write::export_mscx(&back);
            assert_eq!(again.matches("<Capo>").count(), text.matches("<Capo>").count(), "{tab_only}");
        }
    }

    #[test]
    fn capo_and_tuning_go_to_musicxml_and_back() {
        let s = with_capo(false);
        let xml = crate::io::export_musicxml(&s);
        assert!(xml.contains("<capo>2</capo>"));
        same(&s, &crate::io::import_musicxml(&xml).unwrap().score);
        // without a tablature too
        let mut bare = with_capo(false);
        bare.parts[0].tuning = None;
        assert_eq!(crate::io::import_musicxml(&crate::io::export_musicxml(&bare)).unwrap().score.parts[0].capo, 2);
    }

    #[test]
    fn a_guitar_an_octave_below_lists_its_strings_as_musescore_does() {
        let mut s = with_capo(false);
        s.parts[0].transpose = Some(crate::Transpose { diatonic: -7, chromatic: -12 });
        let text = crate::mscx_write::export_mscx(&s);
        assert!(text.contains("<string>50</string>"), "the dropped sixth string, an octave up");
        same(&s, &crate::mscx::import_mscx(&text).unwrap().score);
        // a file NovaScore wrote before listed them as they sound: its frets say so
        let mut old = text.clone();
        for m in [38, 45, 50, 55, 59, 64] {
            old = old.replacen(&format!("<string>{}</string>", m + 12), &format!("<string>{m}</string>"), 1);
        }
        assert!(old.contains("<string>38</string>"));
        same(&s, &crate::mscx::import_mscx(&old).unwrap().score);
    }
}
