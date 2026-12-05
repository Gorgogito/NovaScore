//! Tempo along the piece: `Score::tempo` is the initial one and `Score::tempo_changes` the later ones.
//! Values are quarter notes per minute.
use crate::{EditError, Score};
use serde::{Deserialize, Serialize};

pub const MIN_TEMPO: u32 = 20;
pub const MAX_TEMPO: u32 = 300;

/// The tempo from `tick` of measure `measure` (0-based) until the next change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TempoChange {
    pub measure: usize,
    pub tick: u32,
    pub bpm: u32,
    /// It sounds but no mark is printed.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
}

impl Score {
    /// Tempo in force at a position of the score.
    pub fn tempo_at(&self, measure: usize, tick: u32) -> u32 {
        self.tempo_changes.iter().rev().find(|c| (c.measure, c.tick) <= (measure, tick)).map_or(self.tempo, |c| c.bpm)
    }

    /// Set the tempo from a position until the next change; the start of the piece sets the initial one. Setting the
    /// tempo already in force there removes the change.
    pub fn set_tempo_at(&mut self, measure: usize, tick: u32, bpm: u32) -> Result<(), EditError> {
        if measure >= self.parts.iter().map(|p| p.measures.len()).max().unwrap_or(0) || tick >= self.measure_len(measure) {
            return Err(EditError::OutOfRange);
        }
        let bpm = bpm.clamp(MIN_TEMPO, MAX_TEMPO);
        if (measure, tick) == (0, 0) {
            self.tempo = bpm;
            return Ok(());
        }
        self.tempo_changes.retain(|c| (c.measure, c.tick) != (measure, tick));
        if bpm != self.tempo_at(measure, tick) {
            self.tempo_changes.push(TempoChange { measure, tick, bpm, hidden: false });
            self.tempo_changes.sort_by_key(|c| (c.measure, c.tick));
        }
        Ok(())
    }

    /// Remove the change at a position (the initial tempo cannot be removed).
    pub fn remove_tempo(&mut self, measure: usize, tick: u32) -> Result<(), EditError> {
        let n = self.tempo_changes.len();
        self.tempo_changes.retain(|c| (c.measure, c.tick) != (measure, tick));
        if self.tempo_changes.len() == n {
            Err(EditError::OutOfRange)
        } else {
            Ok(())
        }
    }

    /// Tempo that sounds at a position: the marks plus the "rit." and "accel." since the last one.
    pub fn sounding_tempo_at(&self, measure: usize, tick: u32) -> f64 {
        let last = self.tempo_changes.iter().rev().find(|c| (c.measure, c.tick) <= (measure, tick));
        let since = last.map_or((0, 0), |c| (c.measure, c.tick));
        let mut bpm = last.map_or(self.tempo, |c| c.bpm) as f64;
        let abs = |m: usize, t: u32| (0..m).map(|i| self.measure_len(i)).sum::<u32>() + t;
        // the same line written on several parts counts once
        let mut spans: Vec<((usize, u32), (usize, u32), f64)> = self
            .parts
            .iter()
            .flat_map(|p| &p.spanners)
            .filter_map(|s| s.kind.tempo_factor().map(|f| ((s.start.measure, s.start.tick), (s.end.measure, s.end.tick), f)))
            .filter(|&(from, _, _)| from >= since && from <= (measure, tick))
            .collect();
        spans.sort_by_key(|s| (s.0, s.1));
        spans.dedup_by_key(|s| s.0);
        for (from, to, factor) in spans {
            let (a, b) = (abs(from.0, from.1), abs(to.0, to.1));
            let done = (abs(measure, tick).saturating_sub(a) as f64 / b.saturating_sub(a).max(1) as f64).min(1.0);
            bpm *= 1.0 + (factor - 1.0) * done;
        }
        bpm.clamp(MIN_TEMPO as f64 / 2.0, MAX_TEMPO as f64 * 1.5)
    }

    /// Tempo along the playing time (repeats unfolded): `(tick, bpm)` wherever it changes, the first at tick 0.
    /// A repeated passage is played again with the tempo written on it.
    pub fn tempo_map(&self) -> Vec<(u32, u32)> {
        let mut map: Vec<(u32, u32)> = Vec::new();
        let mut pos = 0;
        let gradual: Vec<&crate::Spanner> = self.parts.iter().flat_map(|p| &p.spanners).filter(|s| s.kind.tempo_factor().is_some()).collect();
        for m in self.playback_order() {
            let mut push = |tick: u32, bpm: u32| {
                if map.last().map_or(true, |&(_, b)| b != bpm) {
                    map.push((tick, bpm));
                }
            };
            // fermatas slow everything down while they last, whichever part carries them
            let holds: Vec<(u32, u32, f64)> = self
                .parts
                .iter()
                .filter_map(|p| p.measures.get(m))
                .flat_map(|me| me.events.iter().chain(me.voices.iter().flatten()))
                .filter_map(|e| e.fermata.map(|f| (e.start, e.start + e.ticks, f.stretch())))
                .collect();
            let len = self.measure_len(m);
            let mut ticks: Vec<u32> = std::iter::once(0)
                .chain(self.tempo_changes.iter().filter(|c| c.measure == m).map(|c| c.tick))
                .chain(holds.iter().flat_map(|&(from, to, _)| [from, to]))
                // a gradual change is followed in eighth-note steps
                .chain(gradual.iter().filter(|s| s.start.measure <= m && m <= s.end.measure).flat_map(|s| {
                    let from = if s.start.measure == m { s.start.tick } else { 0 };
                    let to = if s.end.measure == m { s.end.tick } else { len };
                    (from..to).step_by(240).chain([to])
                }))
                .filter(|&t| t < len)
                .collect();
            ticks.sort_unstable();
            ticks.dedup();
            for t in ticks {
                let stretch = holds.iter().filter(|h| h.0 <= t && t < h.1).map(|h| h.2).fold(1.0, f64::max);
                let bpm = if gradual.is_empty() { self.tempo_at(m, t) as f64 } else { self.sounding_tempo_at(m, t) };
                push(pos + t, ((bpm / stretch).round() as u32).max(1));
            }
            pos += self.measure_len(m);
        }
        if map.is_empty() {
            map.push((0, self.tempo));
        }
        map
    }

    /// Drop the changes that no longer fall inside their measure.
    pub(crate) fn trim_tempo_changes(&mut self) {
        let mut changes = std::mem::take(&mut self.tempo_changes);
        changes.retain(|c| c.tick < self.measure_len(c.measure));
        self.tempo_changes = changes;
    }

    /// Replace the tempos with the marks read from a file, given by position. The one at the very start is the initial
    /// tempo; a silent mark that changes nothing is left out.
    pub(crate) fn set_tempo_marks(&mut self, marks: impl IntoIterator<Item = ((usize, u32), (u32, bool))>, measures: usize) {
        self.tempo_changes.clear();
        let mut sorted: Vec<((usize, u32), (u32, bool))> = marks.into_iter().collect();
        sorted.sort_by_key(|m| m.0);
        for ((mut measure, mut tick), (bpm, hidden)) in sorted {
            if measure < measures && tick >= self.measure_len(measure) {
                (measure, tick) = (measure + 1, 0);
            }
            if measure >= measures {
                continue;
            }
            let bpm = bpm.clamp(MIN_TEMPO, MAX_TEMPO);
            if (measure, tick) == (0, 0) {
                self.tempo = bpm;
            } else if !hidden || bpm != self.tempo_at(measure, tick) {
                self.tempo_changes.retain(|c| (c.measure, c.tick) != (measure, tick));
                self.tempo_changes.push(TempoChange { measure, tick, bpm, hidden });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io::{export_midi, export_musicxml, import_midi, import_musicxml};
    use crate::mscx::import_mscz;
    use crate::mscx_write::export_mscz;
    use crate::{Pitch, TimeSig, PPQ};

    #[test]
    fn ritardando_slows_down_until_the_next_mark() {
        use crate::{SpPos, Spanner, SpannerKind};
        let mut s = piece();
        s.tempo_changes.clear();
        s.tempo = 120;
        let at = |measure, tick| SpPos { measure, tick };
        s.add_spanner(0, Spanner { kind: SpannerKind::Ritardando, voice: 0, start: at(1, 0), end: at(1, 1920), endings: 0, adjust: Default::default(), part_adjust: Default::default() }).unwrap();
        s.set_tempo_at(3, 0, 100).unwrap();
        let bpm = |m, t| s.sounding_tempo_at(m, t).round() as u32;
        assert_eq!([bpm(0, 0), bpm(1, 0), bpm(1, 960), bpm(2, 0), bpm(3, 0)], [120, 120, 105, 90, 100]);
        let map = s.tempo_map();
        assert_eq!(map.first(), Some(&(0, 120)));
        assert_eq!(map.last(), Some(&(3 * 1920, 100)));
        assert!(map.windows(2).take(8).all(|w| w[1].1 < w[0].1), "{map:?}");
        // and they travel in both formats
        let xml = import_musicxml(&export_musicxml(&s)).unwrap().score;
        assert_eq!(xml.parts[0].spanners, s.parts[0].spanners);
        let mscz = import_mscz(&export_mscz(&s, "t").unwrap()).unwrap().score;
        assert_eq!(mscz.parts[0].spanners, s.parts[0].spanners);
    }

    /// 4 measures of quarters: 100, 60 from measure 1, 144 from the third beat of measure 2, silent 90 in measure 3.
    fn piece() -> Score {
        let mut s = Score::new("Tempo", TimeSig { num: 4, den: 4 }, 0, 4);
        for m in 0..4 {
            for b in 0..4 {
                s.put_note(0, 0, m, b * PPQ, PPQ, vec![Pitch { step: (b % 7) as u8, alter: 0, octave: 4 }]).unwrap();
            }
        }
        s.set_tempo_at(1, 0, 60).unwrap();
        s.set_tempo_at(2, PPQ * 2, 144).unwrap();
        s.set_tempo_at(3, 0, 90).unwrap();
        s.tempo_changes[2].hidden = true;
        s
    }

    fn metas(midi: &[u8]) -> Vec<u32> {
        midi.windows(6).filter(|w| w[..3] == [0xff, 0x51, 0x03]).map(|w| (60_000_000.0 / u32::from_be_bytes([0, w[3], w[4], w[5]]) as f64).round() as u32).collect()
    }

    #[test]
    fn tempo_in_force_and_editing() {
        let mut s = piece();
        assert_eq!((s.tempo_at(0, 0), s.tempo_at(1, 960), s.tempo_at(2, 959), s.tempo_at(2, 960), s.tempo_at(3, 0)), (100, 60, 60, 144, 90));
        // the tempo already in force removes the change
        s.set_tempo_at(1, 0, 100).unwrap();
        assert_eq!(s.tempo_changes.len(), 2);
        s.set_tempo_at(0, 0, 80).unwrap();
        assert_eq!((s.tempo, s.tempo_changes.len()), (80, 2));
        s.remove_tempo(2, 960).unwrap();
        assert!(s.remove_tempo(2, 960).is_err() && s.remove_tempo(0, 0).is_err() && s.set_tempo_at(9, 0, 90).is_err());
        // a change past the new end of its measure goes away
        let mut s = piece();
        s.set_measure_len(2, Some(PPQ)).unwrap();
        assert_eq!(s.tempo_changes.iter().map(|c| c.measure).collect::<Vec<_>>(), vec![1, 3]);
        s.set_time_at(0, TimeSig { num: 2, den: 4 });
        assert!(s.tempo_changes.iter().all(|c| c.tick < s.measure_len(c.measure)));
    }

    #[test]
    fn map_follows_the_playing_order() {
        let mut s = piece();
        assert_eq!(s.tempo_map(), vec![(0, 100), (1920, 60), (4800, 144), (5760, 90)]);
        // measures 0-1 repeated: the repetition goes back to the first tempo
        s.parts[0].measures[0].start_repeat = true;
        s.parts[0].measures[1].end_repeat = 2;
        assert_eq!(s.tempo_map()[..4], [(0, 100), (1920, 60), (3840, 100), (5760, 60)]);
        assert_eq!(metas(&export_midi(&s))[..4], [100, 60, 100, 60]);
    }

    #[test]
    fn nova_files_old_and_new() {
        let s = piece();
        assert_eq!(serde_json::from_str::<Score>(&serde_json::to_string(&s).unwrap()).unwrap(), s);
        let plain = serde_json::to_string(&Score::new("x", TimeSig { num: 4, den: 4 }, 0, 2)).unwrap();
        assert!(!plain.contains("tempo_changes"));
        serde_json::from_str::<Score>(&plain).unwrap();
    }

    #[test]
    fn round_trips() {
        let s = piece();
        for (name, back) in [
            ("musicxml", import_musicxml(&export_musicxml(&s)).unwrap().score),
            ("mscz", import_mscz(&export_mscz(&s, "x").unwrap()).unwrap().score),
        ] {
            assert_eq!((back.tempo, &back.tempo_changes), (s.tempo, &s.tempo_changes), "{name}");
        }
        // MIDI keeps when and how fast, not whether a mark is printed
        let midi = import_midi(&export_midi(&s)).unwrap().score;
        let plain = |s: &Score| s.tempo_changes.iter().map(|c| (c.measure, c.tick, c.bpm)).collect::<Vec<_>>();
        assert_eq!((midi.tempo, plain(&midi)), (100, plain(&s)));
    }
}
