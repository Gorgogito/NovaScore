//! Measures with a length of their own (pick-up and irregular bars) and special barlines.
//! Both are score-wide and sparse: only the measures that differ from the usual are listed.
use crate::{fill_rests, split_standard, Content, EditError, Event, Score, SpPos, TimeSig, MIN_TICKS, PPQ};
use serde::{Deserialize, Serialize};

/// Longest measure that can be set: sixteen quarter notes.
pub const MAX_MEASURE_TICKS: u32 = PPQ * 16;

/// Measure `measure` (0-based) lasts `ticks` instead of what its time signature says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MeasureLength {
    pub measure: usize,
    pub ticks: u32,
}

/// Barline at the end of a measure, other than the single one. Repeat signs take precedence over it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Barline {
    Double,
    Final,
    Dashed,
    Dotted,
}

impl Barline {
    /// `<bar-style>` of MusicXML.
    pub fn xml_style(self) -> &'static str {
        match self {
            Barline::Double => "light-light",
            Barline::Final => "light-heavy",
            Barline::Dashed => "dashed",
            Barline::Dotted => "dotted",
        }
    }
    pub fn from_xml_style(s: &str) -> Option<Barline> {
        [Barline::Double, Barline::Final, Barline::Dashed, Barline::Dotted].into_iter().find(|b| b.xml_style() == s)
    }
    /// `<BarLine><subtype>` of MuseScore.
    pub fn mscx_subtype(self) -> &'static str {
        match self {
            Barline::Double => "double",
            Barline::Final => "end",
            Barline::Dashed => "dashed",
            Barline::Dotted => "dotted",
        }
    }
    pub fn from_mscx_subtype(s: &str) -> Option<Barline> {
        [Barline::Double, Barline::Final, Barline::Dashed, Barline::Dotted].into_iter().find(|b| b.mscx_subtype() == s)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BarlineMark {
    pub measure: usize,
    pub kind: Barline,
}

impl Score {
    /// True when measure 0 is a pick-up bar: shorter than its time signature. It does not count in the numbering.
    pub fn has_pickup(&self) -> bool {
        self.measure_len(0) < self.time.measure_ticks()
    }

    /// Time signature that describes the real length of measure `m` (the nominal one unless the measure is irregular).
    pub fn actual_time_at(&self, m: usize) -> TimeSig {
        let t = self.time_at(m);
        let len = self.measure_len(m);
        if len == t.measure_ticks() {
            return t;
        }
        let whole = PPQ * 4;
        let den = [t.den, 4, 8, 16, 32, 64].into_iter().find(|&d| d > 0 && (len * d) % whole == 0).unwrap_or(64);
        TimeSig { num: len * den / whole, den }
    }

    pub fn barline_at(&self, m: usize) -> Option<Barline> {
        self.barlines.iter().find(|b| b.measure == m).map(|b| b.kind)
    }

    /// Set (or with `None` remove) the special barline at the end of measure `m`.
    pub fn set_barline(&mut self, m: usize, kind: Option<Barline>) -> Result<(), EditError> {
        if m >= self.measure_count() {
            return Err(EditError::OutOfRange);
        }
        self.barlines.retain(|b| b.measure != m);
        if let Some(kind) = kind {
            self.barlines.push(BarlineMark { measure: m, kind });
            self.barlines.sort_by_key(|b| b.measure);
        }
        Ok(())
    }

    /// Repeat signs, markers and jumps are of the whole score, but some files write them on one staff only: give
    /// every part the union of them.
    pub(crate) fn unify_repeats(&mut self) {
        for m in 0..self.measure_count() {
            let (mut start, mut end, mut markers, mut jump) = (false, 0, Vec::new(), None);
            for me in self.parts.iter().filter_map(|p| p.measures.get(m)) {
                start |= me.start_repeat;
                end = end.max(me.end_repeat);
                markers.extend(me.markers.iter().copied().filter(|k| !markers.contains(k)).collect::<Vec<_>>());
                jump = jump.or(me.jump);
            }
            for me in self.parts.iter_mut().filter_map(|p| p.measures.get_mut(m)) {
                (me.start_repeat, me.end_repeat, me.markers, me.jump) = (start, end, markers.clone(), jump);
            }
        }
    }

    fn measure_count(&self) -> usize {
        self.parts.iter().map(|p| p.measures.len()).max().unwrap_or(0)
    }

    /// Give measure `m` its own length, or with `None` (or the nominal length) the one of its time signature.
    /// What fits stays; notes past the new end are shortened or removed and gaps are filled with rests.
    pub fn set_measure_len(&mut self, m: usize, ticks: Option<u32>) -> Result<(), EditError> {
        if m >= self.measure_count() {
            return Err(EditError::OutOfRange);
        }
        let nominal = self.time_at(m).measure_ticks();
        let len = ticks.unwrap_or(nominal);
        if len < MIN_TICKS || len % MIN_TICKS != 0 || len > MAX_MEASURE_TICKS.max(nominal) {
            return Err(EditError::BadDuration);
        }
        let old = self.measure_len(m);
        self.measure_lengths.retain(|c| c.measure != m);
        if len != nominal {
            self.measure_lengths.push(MeasureLength { measure: m, ticks: len });
            self.measure_lengths.sort_by_key(|c| c.measure);
        }
        if len == old {
            return Ok(());
        }
        for p in &mut self.parts {
            if let Some(me) = p.measures.get_mut(m) {
                me.events = resize_voice(&me.events, len);
                for v in me.voices.iter_mut().filter(|v| !v.is_empty()) {
                    *v = resize_voice(v, len);
                }
            }
            // anchors inside the measure cannot point past its new end
            for sp in &mut p.spanners {
                if sp.start.measure == m && sp.start.tick >= len {
                    sp.start = SpPos { measure: m + 1, tick: 0 };
                }
                if sp.end.measure == m {
                    sp.end.tick = sp.end.tick.min(len);
                }
            }
            p.spanners.retain(|sp| sp.start <= sp.end);
            for me in &mut p.measures {
                for e in me.events.iter_mut().chain(me.voices.iter_mut().flatten()) {
                    for end in e.lyrics.iter_mut().filter_map(|l| l.extend_to.as_mut()) {
                        if end.measure == m {
                            end.tick = end.tick.min(len);
                        }
                    }
                }
            }
        }
        self.chords.retain(|c| c.measure != m || c.tick < len);
        self.diagrams.retain(|d| d.measure != m || d.tick < len);
        self.trim_tempo_changes();
        self.trim_clef_changes();
        Ok(())
    }
}

/// A voice of a measure whose length becomes `len`.
fn resize_voice(events: &[Event], len: u32) -> Vec<Event> {
    let plain_rest = |e: &Event| e.content == Content::Rest && e.tuplet.is_none() && e.extras.is_empty() && e.dynamic.is_none() && e.text.is_none() && e.fermata.is_none() && e.breath.is_none() && e.system_text.is_none() && e.expression.is_none();
    let mut kept: Vec<Event> = Vec::new();
    for e in events {
        if let Some(group) = e.tuplet {
            // a tuplet group that no longer fits goes away whole
            let end = events.iter().filter(|o| o.tuplet == Some(group)).map(|o| o.start + o.ticks).max().unwrap_or(0);
            if end <= len {
                kept.push(e.clone());
            }
            continue;
        }
        if e.start >= len {
            continue;
        }
        let mut e = e.clone();
        if e.start + e.ticks > len {
            let Some(&fits) = split_standard(len - e.start).first() else { continue };
            e.ticks = fits;
            if let Content::Note { tie, .. } = &mut e.content {
                *tie = false;
            }
        }
        kept.push(e);
    }
    // the trailing silence is written again with the largest values
    while kept.last().map_or(false, plain_rest) {
        kept.pop();
    }
    fill_rests(kept, len)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io::{export_midi, export_musicxml, import_musicxml, sounds};
    use crate::mscx::import_mscz;
    use crate::mscx_write::export_mscz;
    use crate::{Pitch, Spanner, SpannerKind};

    fn c4() -> Vec<Pitch> {
        vec![Pitch { step: 0, alter: 0, octave: 4 }]
    }

    /// 4/4 with a quarter-note pick-up, a double barline after measure 1 and a 5/8 bar.
    fn piece() -> Score {
        let mut s = Score::new("Anacrusa", TimeSig { num: 4, den: 4 }, 0, 4);
        s.set_measure_len(0, Some(PPQ)).unwrap();
        s.set_measure_len(2, Some(PPQ * 5 / 2)).unwrap();
        s.put_note(0, 0, 0, 0, PPQ, c4()).unwrap();
        s.put_note(0, 0, 1, 0, PPQ * 4, c4()).unwrap();
        s.put_note(0, 0, 2, PPQ * 2, PPQ / 2, c4()).unwrap();
        s.put_note(0, 0, 3, 0, PPQ, c4()).unwrap();
        s.set_barline(1, Some(Barline::Double)).unwrap();
        s.set_barline(2, Some(Barline::Dashed)).unwrap();
        s
    }

    fn filled(s: &Score) {
        for p in &s.parts {
            for (i, m) in p.measures.iter().enumerate() {
                assert_eq!(m.events.iter().map(|e| e.ticks).sum::<u32>(), s.measure_len(i), "compás {i}");
            }
        }
    }

    fn same_layout(a: &Score, b: &Score) {
        assert_eq!(a.measure_lengths, b.measure_lengths);
        assert_eq!(a.barlines, b.barlines);
        let key = |s: &Score| sounds(s).iter().map(|x| (x.start, x.ticks, x.midi)).collect::<Vec<_>>();
        assert_eq!(key(a), key(b));
        filled(b);
    }

    #[test]
    fn lengths_move_every_later_time() {
        let s = piece();
        assert_eq!((0..4).map(|m| s.measure_len(m)).collect::<Vec<_>>(), vec![480, 1920, 1200, 1920]);
        assert_eq!(s.measure_starts(4), vec![0, 480, 2400, 3600]);
        assert_eq!(s.locate(3600), (3, 0));
        assert!(s.has_pickup());
        assert_eq!(s.actual_time_at(2), TimeSig { num: 5, den: 8 });
        assert_eq!(sounds(&s).last().unwrap().start, 3600);
        filled(&s);
    }

    #[test]
    fn shortening_keeps_what_fits() {
        let mut s = Score::new("x", TimeSig { num: 4, den: 4 }, 0, 2);
        s.put_note(0, 0, 0, 0, PPQ, c4()).unwrap();
        s.put_note(0, 0, 0, PPQ, PPQ * 2, c4()).unwrap();
        s.toggle_spanner(0, Spanner { kind: SpannerKind::Slur, voice: 0, start: SpPos { measure: 0, tick: 0 }, end: SpPos { measure: 0, tick: PPQ }, endings: 0, adjust: Default::default(), part_adjust: Default::default() }).unwrap();
        s.set_measure_len(0, Some(PPQ * 2)).unwrap();
        let e = &s.parts[0].measures[0].events;
        assert_eq!(e.iter().map(|e| (e.start, e.ticks, e.content != Content::Rest)).collect::<Vec<_>>(), vec![(0, 480, true), (480, 480, true)]);
        // back to the time signature: the room added is silence and the entry goes away
        s.set_measure_len(0, None).unwrap();
        assert!(s.measure_lengths.is_empty());
        filled(&s);
        assert!(s.set_measure_len(0, Some(7)).is_err() && s.set_measure_len(9, None).is_err());
    }

    #[test]
    fn time_changes_respect_irregular_measures() {
        let mut s = piece();
        s.set_time_at(0, TimeSig { num: 3, den: 4 });
        assert_eq!((s.measure_len(0), s.measure_len(1), s.measure_len(2)), (480, 1440, 1200));
        // the pick-up keeps its note
        assert!(s.parts[0].measures[0].events[0].content != Content::Rest);
        filled(&s);
        s.set_time_at(2, TimeSig { num: 5, den: 8 });
        assert_eq!(s.measure_lengths, vec![MeasureLength { measure: 0, ticks: 480 }]);
    }

    #[test]
    fn nova_files_old_and_new() {
        let s = piece();
        let back: Score = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back, s);
        let plain = serde_json::to_string(&Score::new("x", TimeSig { num: 4, den: 4 }, 0, 2)).unwrap();
        assert!(!plain.contains("measure_lengths") && !plain.contains("barlines"));
        serde_json::from_str::<Score>(&plain).unwrap();
    }

    #[test]
    fn musicxml_round_trip() {
        let s = piece();
        let xml = export_musicxml(&s);
        assert!(xml.contains("<measure number=\"0\" implicit=\"yes\">") && xml.contains("light-light"), "{xml}");
        same_layout(&s, &import_musicxml(&xml).unwrap().score);
    }

    #[test]
    fn repeat_signs_belong_to_every_part() {
        use crate::{Clef, Jump, Marker};
        let mut s = Score::new("r", TimeSig { num: 4, den: 4 }, 0, 3);
        s.add_part("Bajo", Clef::Bass, 0, false);
        s.toggle_repeat(0, true).unwrap();
        s.toggle_repeat(1, false).unwrap();
        s.toggle_marker(1, Marker::Fine).unwrap();
        s.set_jump(2, Some(Jump::DcAlFine)).unwrap();
        let signs = |s: &Score| s.parts.iter().map(|p| p.measures.iter().map(|m| (m.start_repeat, m.end_repeat, m.markers.clone(), m.jump)).collect::<Vec<_>>()).collect::<Vec<_>>();
        // an instrument added later reads the same signs
        s.add_part("Otro", Clef::Treble, 0, false);
        assert!(signs(&s).windows(2).all(|w| w[0] == w[1]), "{:?}", signs(&s));

        // MuseScore saves them on the first staff only
        let mut first_only = s.clone();
        for p in first_only.parts.iter_mut().skip(1) {
            p.measures.iter_mut().for_each(|m| (m.start_repeat, m.end_repeat, m.markers, m.jump) = (false, 0, Vec::new(), None));
        }
        for (name, back) in [
            ("mscz", import_mscz(&export_mscz(&first_only, "r").unwrap()).unwrap().score),
            ("musicxml", import_musicxml(&export_musicxml(&first_only)).unwrap().score),
        ] {
            assert_eq!(signs(&back), signs(&s), "{name}");
        }
        // toggling a sign that only one part has removes it everywhere instead of swapping it
        first_only.toggle_repeat(0, true).unwrap();
        first_only.toggle_marker(1, Marker::Fine).unwrap();
        assert!(first_only.parts.iter().all(|p| !p.measures[0].start_repeat && p.measures[1].markers.is_empty()));
    }

    #[test]
    fn short_measures_without_a_mark() {
        // as MuseScore writes them: only its files are trusted, elsewhere an unmarked short bar is padded
        let xml = export_musicxml(&piece()).replace("<measure number=\"2\" implicit=\"yes\">", "<measure number=\"2\">");
        assert!(!import_musicxml(&xml).unwrap().score.measure_lengths.iter().any(|c| c.measure == 2));
        let xml = xml.replace("<part-list>", "<identification><encoding><software>MuseScore Studio 4</software></encoding></identification><part-list>");
        assert_eq!(import_musicxml(&xml).unwrap().score.measure_lengths, piece().measure_lengths);
    }

    #[test]
    fn musescore_round_trip() {
        let s = piece();
        let bytes = export_mscz(&s, "x").unwrap();
        same_layout(&s, &import_mscz(&bytes).unwrap().score);
    }

    #[test]
    fn midi_announces_the_real_length() {
        let midi = export_midi(&piece());
        let sigs: Vec<(u8, u8)> = midi.windows(5).filter(|w| w[..3] == [0xff, 0x58, 0x04]).map(|w| (w[3], 1 << w[4])).collect();
        assert_eq!(sigs, vec![(1, 4), (4, 4), (5, 8), (4, 4)]);
    }
}
