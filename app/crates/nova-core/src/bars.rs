//! Inserting and deleting measures. Everything anchored to a measure number moves with its music, and the measures
//! that stay keep the time signature, key, tempo and clef they had.
use crate::{Barline, BarlineMark, ClefChange, Content, EditError, KeyChange, Measure, Score, SpPos, SpannerKind, TempoChange, TimeChange};

/// Most measures one insertion adds.
const MAX_INSERT: usize = 999;

/// The sparse form of a value given measure by measure: the first one and the points where it changes.
fn changes_of<T: Copy + PartialEq>(values: &[T]) -> (T, Vec<(usize, T)>) {
    (values[0], (1..values.len()).filter(|&m| values[m] != values[m - 1]).map(|m| (m, values[m])).collect())
}

impl Score {
    pub(crate) fn total_measures(&self) -> usize {
        self.parts.iter().map(|p| p.measures.len()).max().unwrap_or(0)
    }

    /// Give every part the same number of measures.
    fn pad_parts(&mut self, count: usize) {
        let lens: Vec<u32> = (0..count).map(|m| self.measure_len(m)).collect();
        for p in &mut self.parts {
            while p.measures.len() < count {
                p.measures.push(Measure::empty(lens[p.measures.len()]));
            }
        }
    }

    /// Insert `count` empty measures before measure `at` (`at` = number of measures: at the end). They take the time
    /// signature, key, tempo and clefs in force just before them.
    pub fn insert_measures(&mut self, at: usize, count: usize) -> Result<(), EditError> {
        let n = self.total_measures();
        if at > n || count == 0 || count > MAX_INSERT {
            return Err(EditError::OutOfRange);
        }
        self.pad_parts(n);
        // the final barline stays at the end of the piece
        let moves_final = at == n && n > 0 && self.barline_at(n - 1) == Some(Barline::Final);
        let shift = |m: &mut usize| {
            if *m >= at {
                *m += count;
            }
        };
        // the exclusive end of a line that stops at the barline before the new measures stays there
        let shift_pos = |p: &mut SpPos, exclusive_end: bool| {
            if p.measure > at || (p.measure == at && !(exclusive_end && p.tick == 0)) {
                p.measure += count;
            }
        };
        self.time_changes.iter_mut().for_each(|c| shift(&mut c.measure));
        self.key_changes.iter_mut().for_each(|c| shift(&mut c.measure));
        self.measure_lengths.iter_mut().for_each(|c| shift(&mut c.measure));
        self.tempo_changes.iter_mut().for_each(|c| shift(&mut c.measure));
        // the swing of the whole piece stays at the start
        self.swing.iter_mut().filter(|c| (c.measure, c.tick) != (0, 0)).for_each(|c| shift(&mut c.measure));
        self.barlines.iter_mut().for_each(|c| shift(&mut c.measure));
        self.chords.iter_mut().for_each(|c| shift(&mut c.measure));
        self.diagrams.iter_mut().for_each(|d| shift(&mut d.measure));
        for p in &mut self.parts {
            p.clef_changes.iter_mut().for_each(|c| shift(&mut c.measure));
            p.instrument_changes.iter_mut().for_each(|c| shift(&mut c.measure));
            if let Some(k) = &mut p.key {
                k.changes.iter_mut().for_each(|c| shift(&mut c.measure));
            }
            for sp in &mut p.spanners {
                shift_pos(&mut sp.start, false);
                shift_pos(&mut sp.end, sp.kind != SpannerKind::Slur);
            }
            for me in &mut p.measures {
                for e in me.events.iter_mut().chain(me.voices.iter_mut().flatten()) {
                    for end in e.lyrics.iter_mut().filter_map(|l| l.extend_to.as_mut()) {
                        shift_pos(end, true);
                    }
                }
            }
        }
        let lens: Vec<u32> = (at..at + count).map(|m| self.measure_len(m)).collect();
        for p in &mut self.parts {
            p.measures.splice(at..at, lens.iter().map(|&l| Measure::empty(l)));
        }
        if moves_final {
            self.barlines.retain(|b| b.measure != n - 1);
            self.barlines.push(BarlineMark { measure: n + count - 1, kind: Barline::Final });
        }
        if at > 0 {
            self.drop_broken_ties(at - 1);
        }
        Ok(())
    }

    /// Delete measures `from..=to` of every part. One measure always stays.
    pub fn delete_measures(&mut self, from: usize, to: usize) -> Result<(), EditError> {
        let n = self.total_measures();
        if from > to || to >= n || to - from + 1 >= n {
            return Err(EditError::OutOfRange);
        }
        self.pad_parts(n);
        let k = to - from + 1;
        let new_n = n - k;
        let kept: Vec<usize> = (0..n).filter(|&m| m < from || m > to).collect();
        let after = to + 1;
        let had_final = self.barline_at(n - 1) == Some(Barline::Final);

        // what is in force on the measures that stay, read before anything moves
        let times: Vec<_> = kept.iter().map(|&m| self.time_at(m)).collect();
        let keys: Vec<i8> = kept.iter().map(|&m| self.key_at(m)).collect();
        let part_keys: Vec<Option<Vec<i8>>> = (0..self.parts.len()).map(|p| self.parts[p].key.as_ref().map(|_| kept.iter().map(|&m| self.part_key_at(p, m)).collect())).collect();
        let tempo_after = (after < n).then(|| {
            let hidden = self.tempo_changes.iter().rev().find(|c| (c.measure, c.tick) <= (after, 0)).is_some_and(|c| c.hidden);
            (self.tempo_at(after, 0), hidden)
        });
        let swing_after = (after < n).then(|| self.swing_at(after, 0));
        let clefs_after: Vec<_> = self.parts.iter().map(|p| (after < n).then(|| p.clef_at(after, 0))).collect();

        // sparse lists: drop what is inside the range, move up what comes later
        let gone = |m: usize| m >= from && m <= to;
        let up = |m: &mut usize| {
            if *m > to {
                *m -= k;
            }
        };
        self.measure_lengths.retain(|c| !gone(c.measure));
        self.measure_lengths.iter_mut().for_each(|c| up(&mut c.measure));
        self.barlines.retain(|c| !gone(c.measure));
        self.barlines.iter_mut().for_each(|c| up(&mut c.measure));
        self.chords.retain(|c| !gone(c.measure));
        self.chords.iter_mut().for_each(|c| up(&mut c.measure));
        self.diagrams.retain(|d| !gone(d.measure));
        self.diagrams.iter_mut().for_each(|d| up(&mut d.measure));
        self.tempo_changes.retain(|c| !gone(c.measure));
        self.tempo_changes.iter_mut().for_each(|c| up(&mut c.measure));
        for p in &mut self.parts {
            p.clef_changes.retain(|c| !gone(c.measure));
            p.clef_changes.iter_mut().for_each(|c| up(&mut c.measure));
            // the instrument in force after the deleted measures is still the one they changed to
            let after = p.instrument_changes.iter().any(|c| c.measure == to + 1);
            let last = p.instrument_changes.iter().rev().find(|c| gone(c.measure)).cloned().filter(|_| !after && to + 1 < p.measures.len());
            p.instrument_changes.retain(|c| !gone(c.measure));
            p.instrument_changes.iter_mut().for_each(|c| up(&mut c.measure));
            if let Some(mut c) = last {
                if from == 0 {
                    (p.program, p.transpose) = (c.program, c.transpose);
                } else {
                    c.measure = from;
                    p.instrument_changes.push(c);
                    p.instrument_changes.sort_by_key(|c| c.measure);
                }
            }
            p.measures.drain(from..=to);
        }

        // signatures: rebuilt from the values of the measures that stay
        let (first, list) = changes_of(&times);
        self.time = first;
        self.time_changes = list.into_iter().map(|(measure, time)| TimeChange { measure, time }).collect();
        let (first, list) = changes_of(&keys);
        self.fifths = first;
        self.key_changes = list.into_iter().map(|(measure, fifths)| KeyChange { measure, fifths }).collect();
        for (p, values) in self.parts.iter_mut().zip(part_keys) {
            let (Some(key), Some(values)) = (&mut p.key, values) else { continue };
            let (first, list) = changes_of(&values);
            key.fifths = first;
            key.changes = list.into_iter().map(|(measure, fifths)| KeyChange { measure, fifths }).collect();
        }

        // tempo and clefs: the measure after the range sounds and reads as before
        if let Some((bpm, hidden)) = tempo_after {
            if from == 0 {
                self.tempo = bpm;
                self.tempo_changes.retain(|c| (c.measure, c.tick) != (0, 0));
            } else if !self.tempo_changes.iter().any(|c| (c.measure, c.tick) == (from, 0)) && self.tempo_at(from, 0) != bpm {
                self.tempo_changes.push(TempoChange { measure: from, tick: 0, bpm, hidden });
                self.tempo_changes.sort_by_key(|c| (c.measure, c.tick));
            }
        }
        self.swing.retain(|c| !gone(c.measure) || (c.measure, c.tick) == (0, 0));
        self.swing.iter_mut().for_each(|c| up(&mut c.measure));
        if let Some((unit, ratio)) = swing_after {
            if from == 0 {
                self.swing.retain(|c| (c.measure, c.tick) != (0, 0));
            }
            let now = self.swing_at(from, 0);
            if now.0 != unit || (unit > 0 && now.1 != ratio) {
                self.swing.retain(|c| (c.measure, c.tick) != (from, 0));
                self.swing.push(crate::swing::Swing { measure: from, tick: 0, unit, ratio });
                self.swing.sort_by_key(|c| (c.measure, c.tick));
            }
        }
        for (p, clef) in self.parts.iter_mut().zip(clefs_after) {
            let Some(clef) = clef else { continue };
            p.clef_changes.retain(|c| (c.measure, c.tick) != (from, 0));
            if from == 0 {
                p.clef = clef;
            } else if p.clef_at(from, 0) != clef {
                p.clef_changes.push(ClefChange { measure: from, tick: 0, clef });
                p.clef_changes.sort_by_key(|c| (c.measure, c.tick));
            }
        }

        // lines and melismas
        let last_end = SpPos { measure: new_n - 1, tick: self.measure_len(new_n - 1) };
        // where the exclusive end of a line goes
        let line_end = |e: SpPos| {
            let moved = if e < (SpPos { measure: from, tick: 0 }) {
                e
            } else if e.measure > to {
                SpPos { measure: e.measure - k, tick: e.tick }
            } else {
                SpPos { measure: from, tick: 0 }
            };
            if moved.measure >= new_n {
                last_end
            } else {
                moved
            }
        };
        for p in &mut self.parts {
            p.spanners.retain_mut(|sp| {
                if sp.kind == SpannerKind::Slur {
                    // a slur joins two notes: without one of them it goes away
                    if gone(sp.start.measure) || gone(sp.end.measure) {
                        return false;
                    }
                    up(&mut sp.start.measure);
                    up(&mut sp.end.measure);
                    return true;
                }
                if gone(sp.start.measure) {
                    // what is left of it starts where the deleted measures were
                    sp.start = SpPos { measure: from, tick: 0 };
                } else {
                    up(&mut sp.start.measure);
                }
                sp.end = line_end(sp.end);
                sp.start < sp.end
            });
            for (mi, me) in p.measures.iter_mut().enumerate() {
                for e in me.events.iter_mut().chain(me.voices.iter_mut().flatten()) {
                    let at = SpPos { measure: mi, tick: e.start };
                    for l in &mut e.lyrics {
                        l.extend_to = l.extend_to.map(line_end).filter(|&end| end > at);
                    }
                }
            }
        }
        if to == n - 1 && had_final {
            self.set_barline(new_n - 1, Some(Barline::Final))?;
        }
        if from > 0 {
            self.drop_broken_ties(from - 1);
        }
        Ok(())
    }

    /// Remove the ties at the end of measure `m` that no longer lead to the same pitch.
    pub(crate) fn drop_broken_ties(&mut self, m: usize) {
        for p in &mut self.parts {
            if m >= p.measures.len() {
                continue;
            }
            for v in 0..crate::MAX_VOICES {
                let next: Vec<i32> = match p.measures.get(m + 1).and_then(|me| me.voice(v)).and_then(|es| es.first()).map(|e| &e.content) {
                    Some(Content::Note { pitches, .. }) => pitches.iter().map(|q| q.midi()).collect(),
                    _ => Vec::new(),
                };
                let Some(last) = p.measures[m].voice_mut(v).and_then(|es| es.last_mut()) else { continue };
                if let Content::Note { pitches, tie } = &mut last.content {
                    *tie = *tie && pitches.iter().any(|q| next.contains(&q.midi()));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Clef, Jump, Pitch, Spanner, Syllabic, TimeSig, PPQ};

    fn pitch(step: u8) -> Vec<Pitch> {
        vec![Pitch { step, alter: 0, octave: 4 }]
    }

    /// Six measures of 4/4, each with a whole note of its own pitch (C D E F G A).
    fn score() -> Score {
        let mut s = Score::new("t", TimeSig { num: 4, den: 4 }, 0, 6);
        for m in 0..6 {
            s.put_note(0, 0, m, 0, PPQ * 4, pitch(m as u8)).unwrap();
        }
        // a note that fills the last measure adds another one after it
        s.parts[0].measures.truncate(6);
        s
    }

    fn steps(s: &Score) -> Vec<Option<u8>> {
        s.parts[0].measures.iter().map(|m| match &m.events[0].content {
            Content::Note { pitches, .. } => Some(pitches[0].step),
            Content::Rest => None,
        }).collect()
    }

    fn filled(s: &Score) {
        for p in &s.parts {
            assert_eq!(p.measures.len(), s.total_measures());
            for (i, m) in p.measures.iter().enumerate() {
                assert_eq!(m.events.iter().map(|e| e.ticks).sum::<u32>(), s.measure_len(i), "compás {i}");
            }
        }
    }

    fn pos(measure: usize, tick: u32) -> SpPos {
        SpPos { measure, tick }
    }

    fn line(s: &mut Score, kind: SpannerKind, start: SpPos, end: SpPos) {
        s.add_spanner(0, Spanner { kind, voice: 0, start, end, endings: 0, adjust: Default::default(), part_adjust: Default::default() }).unwrap();
    }

    fn spans(s: &Score) -> Vec<(SpannerKind, SpPos, SpPos)> {
        s.parts[0].spanners.iter().map(|x| (x.kind, x.start, x.end)).collect()
    }

    #[test]
    fn inserting_moves_the_music_and_what_is_anchored_to_it() {
        let mut s = score();
        s.add_part("Bajo", Clef::Bass, 32, false);
        s.set_time_at(4, TimeSig { num: 3, den: 4 });
        s.set_key_at(2, 2);
        s.set_tempo_at(3, 0, 60).unwrap();
        s.set_clef_at(1, 2, 0, Clef::Tenor).unwrap();
        s.set_barline(1, Some(Barline::Double)).unwrap();
        line(&mut s, SpannerKind::Slur, pos(1, 0), pos(2, 0));
        line(&mut s, SpannerKind::Pedal, pos(0, 0), pos(2, 0)); // stops at the barline where the measures go in
        let before = steps(&s);
        s.insert_measures(2, 2).unwrap();
        assert_eq!(steps(&s), [&before[..2], &[None, None], &before[2..]].concat());
        assert_eq!(s.time_changes, vec![TimeChange { measure: 6, time: TimeSig { num: 3, den: 4 } }]);
        assert_eq!((s.key_at(3), s.key_at(4)), (0, 2));
        assert_eq!((s.tempo_at(4, 0), s.tempo_at(5, 0)), (100, 60));
        assert_eq!((s.parts[1].clef_at(3, 0), s.parts[1].clef_at(4, 0)), (Clef::Bass, Clef::Tenor));
        assert_eq!(s.barline_at(1), Some(Barline::Double));
        // the slur follows its second note; the pedal does not stretch over the new measures
        assert_eq!(spans(&s), vec![(SpannerKind::Slur, pos(1, 0), pos(4, 0)), (SpannerKind::Pedal, pos(0, 0), pos(2, 0))]);
        filled(&s);
        assert!(s.insert_measures(99, 1).is_err() && s.insert_measures(0, 0).is_err());
    }

    #[test]
    fn appending_keeps_the_final_barline_at_the_end() {
        let mut s = score();
        s.set_barline(5, Some(Barline::Final)).unwrap();
        s.insert_measures(6, 2).unwrap();
        assert_eq!((s.barline_at(5), s.barline_at(7)), (None, Some(Barline::Final)));
        // and deleting the last measures brings it back to the new end
        s.delete_measures(6, 7).unwrap();
        assert_eq!(s.barlines.len(), 1);
        assert_eq!(s.barline_at(5), Some(Barline::Final));
        filled(&s);
    }

    #[test]
    fn deleting_keeps_signatures_of_what_stays() {
        let mut s = score();
        s.set_time_at(1, TimeSig { num: 3, den: 4 });
        s.set_key_at(2, -3);
        s.set_tempo_at(2, 0, 72).unwrap();
        s.set_clef_at(0, 2, 0, Clef::Bass).unwrap();
        s.set_jump(5, Some(Jump::Dc)).unwrap();
        // the measures holding every change go away: what follows must read and sound the same
        s.delete_measures(1, 2).unwrap();
        assert_eq!(s.parts[0].measures.len(), 4);
        assert_eq!((s.time_at(0), s.time_at(1)), (TimeSig { num: 4, den: 4 }, TimeSig { num: 3, den: 4 }));
        assert_eq!((s.key_at(0), s.key_at(1)), (0, -3));
        assert_eq!((s.tempo_at(0, 0), s.tempo_at(1, 0)), (100, 72));
        assert_eq!((s.parts[0].clef_at(0, 0), s.parts[0].clef_at(1, 0)), (Clef::Treble, Clef::Bass));
        assert_eq!(s.parts[0].measures[3].jump, Some(Jump::Dc));
        filled(&s);
        // from the very start: they become the initial ones
        s.delete_measures(0, 0).unwrap();
        assert_eq!((s.time, s.fifths, s.tempo, s.parts[0].clef), (TimeSig { num: 3, den: 4 }, -3, 72, Clef::Bass));
        assert!(s.time_changes.is_empty() && s.key_changes.is_empty() && s.tempo_changes.is_empty() && s.parts[0].clef_changes.is_empty());
        filled(&s);
    }

    #[test]
    fn deleting_trims_lines_and_drops_slurs_without_a_note() {
        let mut s = score();
        line(&mut s, SpannerKind::Slur, pos(0, 0), pos(2, 0));
        line(&mut s, SpannerKind::Slur, pos(4, 0), pos(5, 0));
        line(&mut s, SpannerKind::Crescendo, pos(0, 0), pos(3, 960)); // over the range
        line(&mut s, SpannerKind::Pedal, pos(2, 0), pos(5, 0)); // starts inside
        line(&mut s, SpannerKind::Trill, pos(1, 0), pos(2, 960)); // all inside
        line(&mut s, SpannerKind::Volta, pos(0, 0), pos(1, 0)); // ends before
        s.delete_measures(1, 2).unwrap();
        assert_eq!(
            spans(&s),
            vec![
                (SpannerKind::Slur, pos(2, 0), pos(3, 0)),
                (SpannerKind::Crescendo, pos(0, 0), pos(1, 960)),
                (SpannerKind::Pedal, pos(1, 0), pos(3, 0)),
                (SpannerKind::Volta, pos(0, 0), pos(1, 0)),
            ]
        );
        // deleting the end of the piece: a line cannot point past the last barline
        s.delete_measures(1, 3).unwrap();
        assert_eq!(spans(&s), vec![(SpannerKind::Crescendo, pos(0, 0), pos(0, PPQ * 4)), (SpannerKind::Volta, pos(0, 0), pos(0, PPQ * 4))]);
    }

    #[test]
    fn ties_and_melismas_follow() {
        let mut s = score();
        s.put_note(0, 0, 1, 0, PPQ * 4, pitch(0)).unwrap();
        s.toggle_tie(0, 0, 0, 0).unwrap();
        s.set_lyric(0, 0, 0, 0, 0, "la", Syllabic::Single).unwrap();
        s.set_lyric_extend(0, 0, 0, 0, 0, Some(pos(2, PPQ * 4))).unwrap();
        let mut inserted = s.clone();
        inserted.insert_measures(1, 1).unwrap();
        assert!(matches!(inserted.parts[0].measures[0].events[0].content, Content::Note { tie: false, .. }), "un silencio no continúa la nota");
        assert_eq!(inserted.parts[0].measures[0].events[0].lyrics[0].extend_to, Some(pos(3, PPQ * 4)));
        s.delete_measures(2, 3).unwrap();
        assert!(matches!(s.parts[0].measures[0].events[0].content, Content::Note { tie: true, .. }), "la ligadura sigue válida");
        assert_eq!(s.parts[0].measures[0].events[0].lyrics[0].extend_to, Some(pos(2, 0)));
        s.delete_measures(1, 1).unwrap();
        assert!(matches!(s.parts[0].measures[0].events[0].content, Content::Note { tie: false, .. }));
    }

    #[test]
    fn one_measure_always_stays() {
        let mut s = score();
        assert!(s.delete_measures(0, 5).is_err() && s.delete_measures(3, 2).is_err() && s.delete_measures(0, 6).is_err());
        s.delete_measures(1, 5).unwrap();
        assert_eq!(steps(&s), vec![Some(0)]);
    }
}
