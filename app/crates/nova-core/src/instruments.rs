//! Instruments with several staves (piano, harp, organ). Every staff stays a `Part`; the staves after the first one
//! of an instrument are marked `joined`. Name, sound and mixer belong to the instrument: all its staves hold the same
//! values. Clefs, notes and slurs belong to each staff.
use crate::{Clef, EditError, Part, Score, TimeSig, Transpose};
use serde::{Deserialize, Serialize};
use std::ops::Range;

/// From a measure on, the player of a part takes another instrument. Notes are stored as they sound, so they keep
/// their pitch; what changes is the sound and how a transposing instrument reads them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstrumentChange {
    pub measure: usize,
    pub name: String,
    pub program: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transpose: Option<Transpose>,
}

impl Part {
    /// The change in force at a measure, if the instrument is no longer the first one.
    pub fn change_at(&self, measure: usize) -> Option<&InstrumentChange> {
        self.instrument_changes.iter().rev().find(|c| c.measure <= measure)
    }

    /// The transposition the part reads at a measure.
    pub fn transpose_at(&self, measure: usize) -> Option<Transpose> {
        self.change_at(measure).map_or(self.transpose, |c| c.transpose)
    }

    /// The sound of the part at a measure.
    pub fn program_at(&self, measure: usize) -> u8 {
        self.change_at(measure).map_or(self.program, |c| c.program)
    }
}

impl Score {
    /// The staves (part indices) of the instrument that `part` belongs to.
    pub fn instrument_staves(&self, part: usize) -> Range<usize> {
        let mut from = part.min(self.parts.len().saturating_sub(1));
        while from > 0 && self.parts[from].joined {
            from -= 1;
        }
        let mut to = from + 1;
        while to < self.parts.len() && self.parts[to].joined {
            to += 1;
        }
        from..to
    }

    /// The staves of every instrument, in order.
    pub fn instruments(&self) -> Vec<Range<usize>> {
        let mut out = Vec::new();
        let mut i = 0;
        while i < self.parts.len() {
            let r = self.instrument_staves(i);
            i = r.end;
            out.push(r);
        }
        out
    }

    /// Make the marks consistent: the first staff continues nothing, a tablature or a drum staff is not joined to a
    /// pitched one, and the joined staves take the name, sound and mixer of the first.
    pub fn unify_instruments(&mut self) {
        for i in 0..self.parts.len() {
            if i == 0 {
                self.parts[0].joined = false;
                continue;
            }
            if !self.parts[i].joined {
                continue;
            }
            let (before, after) = self.parts.split_at_mut(i);
            let (prev, p) = (&before[i - 1], &mut after[0]);
            if prev.percussion != p.percussion || prev.tuning.is_some() || p.tuning.is_some() {
                p.joined = false;
                continue;
            }
            p.name = prev.name.clone();
            p.program = prev.program;
            p.volume = prev.volume;
            (p.pan, p.reverb, p.chorus) = (prev.pan, prev.reverb, prev.chorus);
            p.muted = prev.muted;
            p.solo = prev.solo;
            p.transpose = prev.transpose;
            p.instrument_changes = prev.instrument_changes.clone();
        }
    }

    /// Change instrument from a measure on, or (`None`) take away the change written at that measure.
    pub fn set_instrument_change(&mut self, part: usize, measure: usize, change: Option<InstrumentChange>) -> Result<(), EditError> {
        let Some(p) = self.parts.get(part) else { return Err(EditError::OutOfRange) };
        // drum staves and tablatures are tied to their instrument; the first measure has the part's own
        if p.percussion || p.tuning.is_some() || measure == 0 || measure >= p.measures.len() {
            return Err(EditError::OutOfRange);
        }
        if change.is_none() && !p.instrument_changes.iter().any(|c| c.measure == measure) {
            return Err(EditError::OutOfRange);
        }
        let change = change.map(|c| InstrumentChange {
            measure,
            name: c.name.chars().filter(|c| !c.is_control()).take(100).collect::<String>().trim().to_string(),
            program: c.program.min(127),
            transpose: c.transpose.filter(|t| t.diatonic != 0 || t.chromatic != 0),
        });
        for i in self.instrument_staves(part) {
            let list = &mut self.parts[i].instrument_changes;
            list.retain(|c| c.measure != measure);
            if let Some(c) = &change {
                list.push(c.clone());
                list.sort_by_key(|c| c.measure);
            }
        }
        Ok(())
    }

    /// The staff a note of `part` moved by `cross` is written on: only another pitched staff of the same instrument.
    pub fn cross_target(&self, part: usize, cross: i8) -> Option<usize> {
        let t = part.checked_add_signed(cross as isize)?;
        let ok = cross != 0 && part < self.parts.len() && self.instrument_staves(part).contains(&t) && [part, t].iter().all(|&i| !self.parts[i].percussion && self.parts[i].tuning.is_none());
        ok.then_some(t)
    }

    /// Move the selected notes one staff up or down, within their instrument.
    pub fn move_to_staff(&mut self, refs: &[crate::selection::EventRef], up: bool) -> Result<(), EditError> {
        let mut moved = false;
        for r in self.notes_of(refs) {
            let now = self.parts.get(r.part).and_then(|p| p.measures.get(r.measure)).and_then(|m| m.voice(r.voice)).and_then(|v| v.iter().find(|e| e.start == r.start)).map(|e| e.cross);
            let Some(now) = now else { continue };
            // a mark that no longer points anywhere counts as none
            let now = if self.cross_target(r.part, now).is_some() { now } else { 0 };
            let new = now + if up { -1 } else { 1 };
            if new == 0 || self.cross_target(r.part, new).is_some() {
                let e = self.event_mut(r).ok_or(EditError::OutOfRange)?;
                e.cross = new;
                e.extras.retain(|x| !x.xml.starts_with("<move") && !x.xml.starts_with("<staffMove"));
                moved = true;
            }
        }
        moved.then_some(()).ok_or(EditError::OutOfRange)
    }

    /// Forget the moves that lead to no staff (after joining, separating or removing staves).
    pub fn drop_lost_crosses(&mut self) {
        for i in 0..self.parts.len() {
            let valid: Vec<i8> = [-3, -2, -1, 1, 2, 3].into_iter().filter(|&c| self.cross_target(i, c).is_some()).collect();
            for m in &mut self.parts[i].measures {
                for e in m.events.iter_mut().chain(m.voices.iter_mut().flatten()) {
                    if e.cross != 0 && !valid.contains(&e.cross) {
                        e.cross = 0;
                    }
                }
            }
        }
    }

    /// The score the application starts with: a piano on two staves.
    pub fn new_piano(title: &str, time: TimeSig, fifths: i8, measures: usize) -> Score {
        let mut s = Score::new(title, time, fifths, measures);
        let i = s.add_part("Piano", Clef::Bass, 0, false);
        s.parts[i].joined = true;
        s
    }

    /// Append an instrument with one staff per clef. Returns the index of its first staff.
    pub fn add_instrument(&mut self, name: &str, clefs: &[Clef], program: u8, percussion: bool) -> usize {
        let first = self.add_part(name, clefs.first().copied().unwrap_or(Clef::Treble), program, percussion);
        for &clef in clefs.iter().skip(1) {
            let i = self.add_part(name, clef, program, percussion);
            self.parts[i].joined = true;
        }
        first
    }

    /// Make a staff part of the instrument above it (`true`) or an instrument of its own (`false`).
    pub fn set_joined(&mut self, part: usize, joined: bool) -> Result<(), EditError> {
        if part == 0 || part >= self.parts.len() {
            return Err(EditError::OutOfRange);
        }
        if joined {
            let (a, b) = (&self.parts[part - 1], &self.parts[part]);
            if a.percussion != b.percussion || a.tuning.is_some() || b.tuning.is_some() {
                return Err(EditError::OutOfRange);
            }
        }
        // the MuseScore definition of the instrument no longer describes these staves
        let touched = self.instrument_staves(part).start.min(self.instrument_staves(part - 1).start)..self.instrument_staves(part).end;
        self.parts[touched].iter_mut().for_each(|p| p.ms = None);
        self.parts[part].joined = joined;
        self.unify_instruments();
        self.drop_lost_crosses();
        self.unify_groups();
        Ok(())
    }

    /// Files saved before `joined` existed showed the staves of a piano as "Piano" and "Piano (2)" (and that is how
    /// they were written to MuseScore): join them.
    pub fn upgrade_legacy_staves(&mut self) {
        if self.parts.iter().any(|p| p.joined) {
            return;
        }
        let mut head = 0;
        for i in 1..self.parts.len() {
            let (h, p) = (&self.parts[head], &self.parts[i]);
            let n = i - head + 1;
            let same_ms = matches!((&self.parts[i - 1].ms, &p.ms), (Some(a), Some(b)) if a.group == b.group);
            let by_name = self.parts[i - 1].ms.is_none() && p.ms.is_none() && p.name == format!("{} ({n})", h.name) && p.program == h.program;
            if (same_ms || by_name) && !p.percussion && !h.percussion && p.tuning.is_none() && h.tuning.is_none() && p.transpose == h.transpose {
                let name = h.name.clone();
                let p = &mut self.parts[i];
                p.joined = true;
                if let Some(o) = &mut p.ms {
                    o.name = name.clone();
                }
                p.name = name;
            } else {
                head = i;
            }
        }
        self.unify_instruments();
    }

    /// Read a `.nova` file.
    pub fn from_nova(text: &str) -> Result<Score, serde_json::Error> {
        let mut s: Score = serde_json::from_str(text)?;
        s.upgrade_legacy_staves();
        Ok(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io::{export_midi, export_musicxml, import_midi, import_musicxml, sounds};
    use crate::mscx::import_mscz;
    use crate::mscx_write::export_mscz;
    use crate::{Dynamic, Measure, PartUpdate, Pitch, SpPos, Spanner, SpannerKind, PPQ};

    fn p(step: u8, octave: i8) -> Vec<Pitch> {
        vec![Pitch { step, alter: 0, octave }]
    }

    /// A flute and a two-staff piano with two voices in the upper staff, slurs, hairpins, dynamics and a clef change.
    fn piece() -> Score {
        let mut s = Score::new("Piano a dos pentagramas", TimeSig { num: 4, den: 4 }, 1, 3);
        s.parts[0].name = "Flauta".into();
        s.parts[0].program = 73;
        s.add_instrument("Piano", &[Clef::Treble, Clef::Bass], 0, false);
        for m in 0..3 {
            for b in 0..4u32 {
                s.put_note(0, 0, m, b * PPQ, PPQ, p((b % 7) as u8, 5)).unwrap();
                s.put_note(1, 0, m, b * PPQ, PPQ, p(((b + 2) % 7) as u8, 4)).unwrap();
            }
            s.put_note(1, 1, m, 0, PPQ * 4, p(0, 4)).unwrap();
            s.put_note(2, 0, m, 0, PPQ * 2, p(0, 3)).unwrap();
            s.put_note(2, 0, m, PPQ * 2, PPQ * 2, p(4, 2)).unwrap();
        }
        for part in [1, 2] {
            s.add_spanner(part, Spanner { kind: SpannerKind::Slur, voice: 0, start: SpPos { measure: 0, tick: 0 }, end: SpPos { measure: 0, tick: PPQ * 2 }, endings: 0, adjust: Default::default(), part_adjust: Default::default() }).unwrap();
        }
        s.add_spanner(2, Spanner { kind: SpannerKind::Crescendo, voice: 0, start: SpPos { measure: 1, tick: 0 }, end: SpPos { measure: 1, tick: PPQ * 4 }, endings: 0, adjust: Default::default(), part_adjust: Default::default() }).unwrap();
        s.set_dynamic(2, 0, 0, 0, Some(Dynamic::from_name("p").unwrap())).unwrap();
        s.set_dynamic(1, 0, 2, 0, Some(Dynamic::from_name("f").unwrap())).unwrap();
        s.set_clef_at(2, 2, 0, Clef::Treble).unwrap();
        s.toggle_repeat(1, false).unwrap();
        s
    }

    fn layout(s: &Score) -> Vec<(String, bool, Clef, usize, usize)> {
        s.parts.iter().map(|p| (p.name.clone(), p.joined, p.clef, p.clef_changes.len(), p.spanners.len())).collect()
    }

    #[test]
    fn instrument_edits() {
        let mut s = piece();
        assert_eq!(s.instruments(), vec![0..1, 1..3]);
        assert_eq!((s.instrument_staves(2), s.midi_channels()), (1..3, vec![0, 1, 1]));
        s.update_part(2, PartUpdate { name: Some("Clave".into()), program: Some(6), volume: Some(40), muted: Some(true), clef: Some(Clef::Alto), ..Default::default() }).unwrap();
        for p in &s.parts[1..] {
            assert_eq!((p.name.as_str(), p.program, p.volume, p.muted), ("Clave", 6, 40, true));
        }
        assert_eq!((s.parts[1].clef, s.parts[2].clef, s.parts[0].name.as_str()), (Clef::Treble, Clef::Alto, "Flauta"));
        assert!(s.update_part(1, PartUpdate { tuning: Some(Some(crate::tab::GUITAR.to_vec())), ..Default::default() }).is_err());

        s.set_joined(2, false).unwrap();
        assert_eq!((s.instruments(), s.midi_channels()), (vec![0..1, 1..2, 2..3], vec![0, 1, 2]));
        s.set_joined(1, true).unwrap(); // the piano joins the flute and takes its name and sound
        assert_eq!((s.instruments(), s.parts[1].program), (vec![0..2, 2..3], 73));
        assert!(s.set_joined(0, true).is_err());
        s.add_part("Batería", Clef::Treble, 0, true);
        assert!(s.set_joined(3, true).is_err());

        let mut s = piece();
        s.remove_part(2).unwrap(); // the whole piano goes
        assert_eq!(s.parts.len(), 1);
        assert!(s.remove_part(0).is_err());
        let mut s = piece();
        assert!(s.remove_part(0).is_ok());
        assert!(s.remove_part(1).is_err(), "the only instrument left");
    }

    #[test]
    fn the_new_score_is_a_grand_staff() {
        let s = Score::new_piano("x", TimeSig { num: 3, den: 4 }, 2, 4);
        assert_eq!((s.instruments(), s.midi_channels()), (vec![0..2], vec![0, 0]));
        assert_eq!((s.parts[0].clef, s.parts[1].clef), (Clef::Treble, Clef::Bass));
        assert!(s.parts.iter().all(|p| p.name == "Piano" && p.measures.len() == 4));
    }

    #[test]
    fn nova_files_old_and_new() {
        let s = piece();
        assert_eq!(Score::from_nova(&serde_json::to_string(&s).unwrap()).unwrap(), s);
        let mut old = piece();
        old.parts[2].joined = false;
        old.parts[2].name = "Piano (2)".into();
        let json = serde_json::to_string(&old).unwrap();
        assert!(!json.contains("joined"));
        assert_eq!(layout(&Score::from_nova(&json).unwrap()), layout(&s));
        let mut other = piece();
        other.parts[2].joined = false;
        other.parts[2].name = "Violonchelo".into();
        assert_eq!(Score::from_nova(&serde_json::to_string(&other).unwrap()).unwrap().instruments().len(), 3);
    }

    #[test]
    fn round_trips() {
        let s = piece();
        let xml = export_musicxml(&s);
        assert_eq!((xml.matches("<part id=").count(), xml.matches("<staves>2</staves>").count()), (2, 1), "{xml}");
        let mscz = export_mscz(&s, "x").unwrap();
        let mscx = crate::mscx_write::export_mscx(&s);
        assert_eq!((mscx.matches("<Part>").count(), mscx.matches("<bracket type=\"1\" span=\"2\"").count()), (2, 1));
        for (name, back) in [("musicxml", import_musicxml(&xml).unwrap().score), ("mscz", import_mscz(&mscz).unwrap().score)] {
            assert_eq!(layout(&back), layout(&s), "{name}");
            let key = |s: &Score| sounds(s).iter().map(|x| (x.part, x.start, x.ticks, x.midi, x.velocity)).collect::<Vec<_>>();
            assert_eq!(key(&back), key(&s), "{name}");
            assert_eq!(back.parts[1].measures[0].voice_count(), 2, "{name}");
        }
        let back = import_midi(&export_midi(&s)).unwrap().score;
        assert_eq!(back.instruments(), vec![0..1, 1..3], "{:?}", layout(&back));
    }

    #[test]
    fn appending_keeps_the_staves_together() {
        let mut a = Score::new("a", TimeSig { num: 4, den: 4 }, 0, 1);
        let b = piece();
        a.append(&b);
        assert_eq!(a.instruments(), vec![0..1, 1..3]);
        let empty = Measure::empty(1920);
        assert_eq!(a.parts[2].measures[0], empty);
    }

    #[test]
    fn an_instrument_change_lasts_until_the_next_one() {
        let mut s = Score::new_piano("t", TimeSig { num: 4, den: 4 }, 0, 8);
        let bb = Transpose { diatonic: -1, chromatic: -2 };
        let to = |name: &str, program, transpose| Some(InstrumentChange { measure: 0, name: name.into(), program, transpose });
        s.set_instrument_change(0, 2, to("Clarinete", 71, Some(bb))).unwrap();
        s.set_instrument_change(0, 5, to("Órgano", 19, None)).unwrap();
        for p in &s.parts {
            assert_eq!([p.program_at(1), p.program_at(2), p.program_at(4), p.program_at(7)], [0, 71, 71, 19]);
            assert_eq!([p.transpose_at(1), p.transpose_at(3), p.transpose_at(6)], [None, Some(bb), None]);
        }
        assert!(s.set_instrument_change(0, 0, to("x", 1, None)).is_err());
        assert!(s.set_instrument_change(0, 8, to("x", 1, None)).is_err());
        assert!(s.set_instrument_change(0, 3, None).is_err());
        // the changes move with their measures
        s.insert_measures(1, 2).unwrap();
        assert_eq!(s.parts[0].instrument_changes.iter().map(|c| c.measure).collect::<Vec<_>>(), [4, 7]);
        s.delete_measures(3, 5).unwrap();
        assert_eq!(s.parts[0].instrument_changes.iter().map(|c| c.measure).collect::<Vec<_>>(), [3, 4]);
        s.set_instrument_change(0, 3, None).unwrap();
        s.set_instrument_change(1, 4, None).unwrap();
        assert!(s.parts.iter().all(|p| p.instrument_changes.is_empty()));
    }

    #[test]
    fn notes_move_between_the_staves_of_their_instrument_and_survive_both_formats() {
        use crate::{selection::EventRef, Content, Event, Pitch};
        let mut s = Score::new_piano("t", TimeSig { num: 4, den: 4 }, 0, 3);
        let note = |start, octave| Event::new(start, 480, Content::note(vec![Pitch { step: 0, alter: 0, octave }], false));
        s.parts[0].measures[0].events = (0..4).map(|k| note(k * 480, 4)).collect();
        // a whole measure of the lower staff goes up
        s.parts[1].measures[1].events = (0..4).map(|k| note(k * 480, 4)).collect();
        let at = |part, measure, start| EventRef { part, voice: 0, measure, start };
        assert!(s.move_to_staff(&[at(0, 0, 0)], true).is_err(), "there is no staff above");
        s.move_to_staff(&[at(0, 0, 960), at(0, 0, 1440)], false).unwrap();
        s.move_to_staff(&(0..4).map(|k| at(1, 1, k * 480)).collect::<Vec<_>>(), true).unwrap();
        let crosses = |s: &Score| s.parts.iter().map(|p| p.measures.iter().flat_map(|m| m.events.iter().filter(|e| !matches!(e.content, Content::Rest)).map(|e| e.cross)).collect::<Vec<_>>()).collect::<Vec<_>>();
        assert_eq!(crosses(&s), vec![vec![0, 0, 1, 1], vec![-1, -1, -1, -1]]);
        let xml = crate::io::export_musicxml(&s);
        let mscz = crate::mscx_write::export_mscz(&s, "t").unwrap();
        for r in [crate::io::import_musicxml(&xml).unwrap(), crate::mscx::import_mscz(&mscz).unwrap()] {
            assert_eq!(crosses(&r.score), crosses(&s));
        }
        // a deleted note leaves a plain rest
        let mut d = s.clone();
        d.delete_event(0, 0, 0, 960).unwrap();
        assert!(d.parts[0].measures[0].events.iter().all(|e| !matches!(e.content, Content::Rest) || e.cross == 0));
        // moving back, and losing the staff to move to
        s.move_to_staff(&[at(0, 0, 960)], true).unwrap();
        assert_eq!(crosses(&s)[0], [0, 0, 0, 1]);
        s.set_joined(1, false).unwrap();
        assert!(crosses(&s).iter().flatten().all(|&c| c == 0));
    }
}
