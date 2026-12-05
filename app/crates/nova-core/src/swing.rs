//! Swing, as MuseScore plays it: in each pair of eighths (or sixteenths) the second one starts later. The score keeps
//! written positions; only what sounds moves. A beat with anything shorter or with a tuplet in it stays straight.
use crate::engraving::TextKind;
use crate::page::{set_style_values, style_value};
use crate::{EditError, Score, PPQ};
use serde::{Deserialize, Serialize};

/// From `tick` of measure `measure` (0-based) until the next change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Swing {
    pub measure: usize,
    #[serde(default)]
    pub tick: u32,
    /// Written length of the notes that swing: 240 (eighths), 120 (sixteenths) or 0 (straight again).
    pub unit: u32,
    /// Percentage of the pair that the first note takes: 50 is straight, 67 is close to a triplet.
    pub ratio: u8,
}

pub const RATIO: std::ops::RangeInclusive<u8> = 50..=75;

/// The words of the mark printed where the swing changes after the start.
fn mark(unit: u32) -> &'static str {
    if unit == 0 {
        "Straight"
    } else {
        "Swing"
    }
}

/// MuseScore's name for a swing unit.
pub(crate) fn unit_name(unit: u32) -> &'static str {
    match unit {
        240 => "eighth",
        120 => "16th",
        _ => "",
    }
}

pub(crate) fn unit_of(name: &str) -> u32 {
    match name {
        "eighth" => 240,
        "16th" => 120,
        _ => 0,
    }
}

/// The swing of the whole piece that a style file asks for.
pub(crate) fn from_style(style: &str) -> Option<Swing> {
    let unit = unit_of(style_value(style, "swingUnit")?);
    let ratio = style_value(style, "swingRatio").and_then(|v| v.parse::<u8>().ok()).unwrap_or(60);
    (unit > 0).then(|| Swing { measure: 0, tick: 0, unit, ratio: ratio.clamp(*RATIO.start(), *RATIO.end()) })
}

impl Score {
    /// The swing in force at a position: `(unit, ratio)`, `(0, _)` when straight.
    pub fn swing_at(&self, measure: usize, tick: u32) -> (u32, u8) {
        self.swing.iter().rev().find(|c| (c.measure, c.tick) <= (measure, tick)).map_or((0, 60), |c| (c.unit, c.ratio))
    }

    /// The swing of the whole piece (the one a style file holds).
    pub(crate) fn global_swing(&self) -> Option<Swing> {
        self.swing.iter().find(|c| (c.measure, c.tick) == (0, 0) && c.unit > 0).copied()
    }

    /// Style text saying the swing of the whole piece, when `style` does not already say the same.
    pub(crate) fn apply_swing_to_style(&self, style: Option<String>) -> Option<String> {
        let wanted = self.global_swing();
        let held = style.as_deref().and_then(from_style);
        if wanted.map(|s| (s.unit, s.ratio)) == held.map(|s| (s.unit, s.ratio)) {
            return style;
        }
        let ratio = wanted.map_or(60, |s| s.ratio).to_string();
        Some(set_style_values(style.as_deref(), &[("swingRatio", ratio), ("swingUnit", unit_name(wanted.map_or(0, |s| s.unit)).to_string())]))
    }

    /// Swing (`unit` 240 or 120) or straight (0) from the start of a measure until the next change. A change that
    /// says what was already in force takes the one written there away. Changes after the start print a mark.
    pub fn set_swing(&mut self, measure: usize, unit: u32, ratio: u8) -> Result<(), EditError> {
        if measure >= self.total_measures() || ![0, 120, 240].contains(&unit) {
            return Err(EditError::OutOfRange);
        }
        let ratio = if unit == 0 { 60 } else { ratio.clamp(*RATIO.start(), *RATIO.end()) };
        let old = self.swing.iter().find(|c| (c.measure, c.tick) == (measure, 0)).copied();
        self.swing.retain(|c| (c.measure, c.tick) != (measure, 0));
        let before = self.swing_at(measure, 0);
        let needed = if unit == 0 { before.0 != 0 } else { before != (unit, ratio) };
        if needed {
            self.swing.push(Swing { measure, tick: 0, unit, ratio });
            self.swing.sort_by_key(|c| (c.measure, c.tick));
        }
        if measure == 0 {
            return Ok(());
        }
        // the mark printed for the old change follows it, unless the user wrote another text there
        let text = self.parts[0].measures.get(measure).and_then(|m| m.events.first()).and_then(|e| e.system_text.clone());
        let ours = old.is_some_and(|o| text.as_deref() == Some(mark(o.unit)));
        if ours || (needed && text.is_none()) {
            self.set_text_of(0, 0, measure, 0, TextKind::System, if needed { mark(unit) } else { "" })?;
        }
        Ok(())
    }

    /// For every measure (of part `part`), the starts of its events within the measure, in all voices.
    fn onsets(&self, part: usize, measure: usize) -> Vec<u32> {
        let Some(m) = self.parts[part].measures.get(measure) else { return Vec::new() };
        m.events.iter().chain(m.voices.iter().flatten()).map(|e| e.start).collect()
    }

    /// How many ticks later than written a position of part `part` sounds.
    pub(crate) fn swing_shift(&self, part: usize, measure: usize, tick: u32) -> u32 {
        // the beats of a pick-up bar are the last ones of a full measure
        let time = self.time_at(measure);
        let full = time.num as u32 * PPQ * 4 / time.den as u32;
        let lead = if measure == 0 { full.saturating_sub(self.measure_len(0)) } else { 0 };
        let pos = tick + lead;
        // the unit in force where the pair starts
        let (unit, ratio) = self.swing_at(measure, tick);
        if unit == 0 || pos % (2 * unit) != unit {
            return 0;
        }
        let pair = pos - unit;
        let divided = self.onsets(part, measure).iter().map(|&t| t + lead).any(|t| t > pair && t < pair + 2 * unit && t != pair + unit);
        if divided {
            0
        } else {
            2 * unit * (ratio.max(50) as u32 - 50) / 100
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io::{export_musicxml, import_musicxml, sounds};
    use crate::mscx::{import_mscx, import_mscz};
    use crate::mscx_write::{export_mscx, export_mscz};
    use crate::{Pitch, TimeSig};

    /// Two measures of eighths.
    fn eighths() -> Score {
        let mut s = Score::new("t", TimeSig { num: 4, den: 4 }, 0, 3);
        for m in 0..3 {
            for k in 0..8 {
                s.put_note(0, 0, m, k * 240, 240, vec![Pitch { step: (k % 7) as u8, alter: 0, octave: 4 }]).unwrap();
            }
        }
        s
    }

    fn timing(s: &Score, from: u32, to: u32) -> Vec<(u32, u32)> {
        sounds(s).iter().filter(|x| x.start >= from && x.start < to).map(|x| (x.start - from, x.ticks)).collect()
    }

    #[test]
    fn the_second_eighth_of_each_pair_comes_late() {
        let mut s = eighths();
        s.set_swing(0, 240, 66).unwrap();
        // as MuseScore: 316 for the first of the pair, 164 for the second
        assert_eq!(timing(&s, 0, 960), [(0, 316), (316, 164), (480, 316), (796, 164)]);
        s.set_swing(1, 0, 0).unwrap();
        assert_eq!(timing(&s, 1920, 2400), [(0, 240), (240, 240)]);
        assert_eq!(s.parts[0].measures[1].events[0].system_text.as_deref(), Some("Straight"));
        // saying again what is in force takes the change and its mark away
        s.set_swing(1, 240, 66).unwrap();
        assert_eq!(s.swing.len(), 1);
        assert_eq!(s.parts[0].measures[1].events[0].system_text, None);
        s.set_swing(0, 0, 0).unwrap();
        assert!(s.swing.is_empty());
        assert_eq!(timing(&s, 0, 480), [(0, 240), (240, 240)]);
    }

    #[test]
    fn a_divided_beat_stays_straight() {
        let mut s = eighths();
        s.set_swing(0, 240, 66).unwrap();
        s.put_note(0, 0, 0, 240, 120, vec![Pitch { step: 0, alter: 0, octave: 5 }]).unwrap();
        s.put_note(0, 0, 0, 360, 120, vec![Pitch { step: 1, alter: 0, octave: 5 }]).unwrap();
        assert_eq!(timing(&s, 0, 960), [(0, 240), (240, 120), (360, 120), (480, 316), (796, 164)]);
    }

    #[test]
    fn swing_survives_the_file_formats() {
        let mut s = eighths();
        s.set_swing(0, 240, 66).unwrap();
        s.set_swing(2, 120, 55).unwrap();
        let mscx = export_mscx(&s);
        let mscz = export_mscz(&s, "t").unwrap();
        for back in [import_mscx(&mscx).unwrap().score, import_mscz(&mscz).unwrap().score, import_musicxml(&export_musicxml(&s)).unwrap().score] {
            assert_eq!(back.swing, s.swing);
            assert_eq!(back.parts[0].measures[2].events[0].system_text.as_deref(), Some("Swing"));
            assert_eq!(sounds(&back), sounds(&s));
        }
        // a .nova without swing says nothing about it
        assert!(!serde_json::to_string(&eighths()).unwrap().contains("swing"));
    }

    #[test]
    fn inserting_and_deleting_measures_moves_the_changes() {
        let mut s = eighths();
        s.set_swing(1, 240, 66).unwrap();
        s.insert_measures(0, 2).unwrap();
        assert_eq!(s.swing[0].measure, 3);
        s.delete_measures(0, 0).unwrap();
        assert_eq!(s.swing[0].measure, 2);
        // deleting the measure of the change keeps what the following ones sounded like
        s.delete_measures(2, 2).unwrap();
        assert_eq!(s.swing_at(2, 0), (240, 66));
    }
}
