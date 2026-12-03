//! Clefs along the piece: `Part::clef` is the initial one and `Part::clef_changes` the later ones. A clef only changes
//! where the notes are drawn: their pitches are always the real ones.
use crate::{Clef, EditError, Part, Score};
use serde::{Deserialize, Serialize};

/// The clef of a part from `tick` of measure `measure` (0-based) until the next change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClefChange {
    pub measure: usize,
    pub tick: u32,
    pub clef: Clef,
}

impl Clef {
    /// `<sign>` and `<line>` of MusicXML.
    pub fn xml(self) -> (&'static str, u8) {
        match self {
            Clef::Treble => ("G", 2),
            Clef::Bass => ("F", 4),
            Clef::Alto => ("C", 3),
            Clef::Tenor => ("C", 4),
        }
    }

    /// Clefs on other lines are shown with the closest one supported (the pitches do not change).
    pub fn from_xml(sign: &str, line: Option<i64>) -> Clef {
        match (sign, line) {
            ("F", _) => Clef::Bass,
            ("C", None | Some(3)) => Clef::Alto,
            ("C", Some(4)) => Clef::Tenor,
            _ => Clef::Treble,
        }
    }

    /// Clef type of MuseScore (`G`, `F`, `C3`, `C4`, with octave suffixes).
    pub fn mscx(self) -> &'static str {
        match self {
            Clef::Treble => "G",
            Clef::Bass => "F",
            Clef::Alto => "C3",
            Clef::Tenor => "C4",
        }
    }

    pub fn from_mscx(s: &str) -> Clef {
        let s = s.trim();
        if s.starts_with('F') {
            Clef::Bass
        } else if s.starts_with("C3") {
            Clef::Alto
        } else if s.starts_with("C4") {
            Clef::Tenor
        } else {
            Clef::Treble
        }
    }
}

impl Part {
    /// Clef in force at a position.
    pub fn clef_at(&self, measure: usize, tick: u32) -> Clef {
        self.clef_changes.iter().rev().find(|c| (c.measure, c.tick) <= (measure, tick)).map_or(self.clef, |c| c.clef)
    }
}

impl Score {
    /// Set the clef of a part from a position until the next change; the start of the piece sets the initial one.
    /// Setting the clef already in force there removes the change.
    pub fn set_clef_at(&mut self, part: usize, measure: usize, tick: u32, clef: Clef) -> Result<(), EditError> {
        let len = self.measure_len(measure);
        let p = self.parts.get_mut(part).ok_or(EditError::OutOfRange)?;
        if measure >= p.measures.len() || tick >= len || p.percussion {
            return Err(EditError::OutOfRange);
        }
        p.clef_changes.retain(|c| (c.measure, c.tick) != (measure, tick));
        if (measure, tick) == (0, 0) {
            p.clef = clef;
        } else if clef != p.clef_at(measure, tick) {
            p.clef_changes.push(ClefChange { measure, tick, clef });
            p.clef_changes.sort_by_key(|c| (c.measure, c.tick));
        }
        Ok(())
    }

    /// Remove the clef change at a position (the initial clef cannot be removed).
    pub fn remove_clef(&mut self, part: usize, measure: usize, tick: u32) -> Result<(), EditError> {
        let list = &mut self.parts.get_mut(part).ok_or(EditError::OutOfRange)?.clef_changes;
        let n = list.len();
        list.retain(|c| (c.measure, c.tick) != (measure, tick));
        if list.len() == n {
            Err(EditError::OutOfRange)
        } else {
            Ok(())
        }
    }

    /// Drop the changes that no longer fall inside their measure.
    pub(crate) fn trim_clef_changes(&mut self) {
        let lens: Vec<u32> = (0..self.parts.iter().map(|p| p.measures.len()).max().unwrap_or(0)).map(|m| self.measure_len(m)).collect();
        for p in &mut self.parts {
            p.clef_changes.retain(|c| lens.get(c.measure).map_or(false, |&l| c.tick < l));
        }
    }

    /// Give a part the clefs read from a file, by position: a clef at the end of a measure starts the next one, the
    /// one at the very start is the initial clef and the ones that change nothing are left out.
    pub(crate) fn set_clef_marks(&mut self, part: usize, marks: impl IntoIterator<Item = ((usize, u32), Clef)>) {
        let measures = self.parts[part].measures.len();
        let mut sorted: Vec<((usize, u32), Clef)> = marks
            .into_iter()
            .map(|((m, t), c)| (if m < measures && t >= self.measure_len(m) { (m + 1, 0) } else { (m, t) }, c))
            .collect();
        // a stable sort: of two clefs at one position the later one in the file wins
        sorted.sort_by_key(|m| m.0);
        let p = &mut self.parts[part];
        p.clef_changes.clear();
        for ((measure, tick), clef) in sorted {
            if measure >= measures {
                continue;
            }
            p.clef_changes.retain(|c| (c.measure, c.tick) != (measure, tick));
            if (measure, tick) == (0, 0) {
                p.clef = clef;
            } else if clef != p.clef_at(measure, tick) {
                p.clef_changes.push(ClefChange { measure, tick, clef });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io::{export_musicxml, import_musicxml, sounds};
    use crate::mscx::import_mscz;
    use crate::mscx_write::export_mscz;
    use crate::{Pitch, TimeSig, PPQ};

    /// An alto viola that goes to treble in the middle of measure 1, tenor at measure 2 and back to alto at 3; the
    /// second part changes at the start of measure 2.
    fn piece() -> Score {
        let mut s = Score::new("Claves", TimeSig { num: 4, den: 4 }, 0, 4);
        s.add_part("Violonchelo", Clef::Bass, 42, false);
        for part in 0..2 {
            for m in 0..4 {
                for b in 0..4 {
                    s.put_note(part, 0, m, b * PPQ, PPQ, vec![Pitch { step: (b % 7) as u8, alter: 0, octave: 4 - part as i8 }]).unwrap();
                }
            }
        }
        s.set_clef_at(0, 0, 0, Clef::Alto).unwrap();
        s.set_clef_at(0, 1, PPQ * 2, Clef::Treble).unwrap();
        s.set_clef_at(0, 2, 0, Clef::Tenor).unwrap();
        s.set_clef_at(0, 3, 0, Clef::Alto).unwrap();
        s.set_clef_at(1, 2, 0, Clef::Tenor).unwrap();
        s
    }

    fn clefs(s: &Score) -> Vec<(Clef, Vec<ClefChange>)> {
        s.parts.iter().map(|p| (p.clef, p.clef_changes.clone())).collect()
    }

    #[test]
    fn clef_in_force_and_editing() {
        let mut s = piece();
        let p = &s.parts[0];
        assert_eq!([(0, 0), (1, 959), (1, 960), (2, 0), (3, 0)].map(|(m, t)| p.clef_at(m, t)), [Clef::Alto, Clef::Alto, Clef::Treble, Clef::Tenor, Clef::Alto]);
        // the clefs never change what sounds
        let mut plain = piece();
        plain.parts.iter_mut().for_each(|p| p.clef_changes.clear());
        assert_eq!(sounds(&s), sounds(&plain));
        s.set_clef_at(0, 2, 0, Clef::Treble).unwrap(); // already in force: the change goes away
        assert_eq!(s.parts[0].clef_changes.len(), 2);
        s.remove_clef(0, 3, 0).unwrap();
        assert!(s.remove_clef(0, 3, 0).is_err() && s.set_clef_at(0, 9, 0, Clef::Bass).is_err() && s.set_clef_at(0, 1, 1920, Clef::Bass).is_err());
        let mut s = piece();
        s.set_measure_len(1, Some(PPQ)).unwrap();
        assert!(s.parts[0].clef_changes.iter().all(|c| c.measure != 1));
        let drum = s.add_part("Batería", Clef::Treble, 0, true);
        assert!(s.set_clef_at(drum, 1, 0, Clef::Bass).is_err());
    }

    #[test]
    fn appending_keeps_the_clefs() {
        let mut a = Score::new("a", TimeSig { num: 4, den: 4 }, 0, 2);
        let mut b = Score::new("b", TimeSig { num: 4, den: 4 }, 0, 2);
        b.set_clef_at(0, 0, 0, Clef::Bass).unwrap();
        b.set_clef_at(0, 1, 0, Clef::Alto).unwrap();
        a.append(&b);
        assert_eq!(clefs(&a), vec![(Clef::Treble, vec![ClefChange { measure: 2, tick: 0, clef: Clef::Bass }, ClefChange { measure: 3, tick: 0, clef: Clef::Alto }])]);
    }

    #[test]
    fn nova_files_old_and_new() {
        let s = piece();
        assert_eq!(serde_json::from_str::<Score>(&serde_json::to_string(&s).unwrap()).unwrap(), s);
        let plain = serde_json::to_string(&Score::new("x", TimeSig { num: 4, den: 4 }, 0, 2)).unwrap();
        assert!(!plain.contains("clef_changes"));
        serde_json::from_str::<Score>(&plain).unwrap();
    }

    #[test]
    fn round_trips() {
        let s = piece();
        let xml = export_musicxml(&s);
        let mscz = export_mscz(&s, "x").unwrap();
        for (name, back) in [("musicxml", import_musicxml(&xml).unwrap().score), ("mscz", import_mscz(&mscz).unwrap().score)] {
            assert_eq!(clefs(&back), clefs(&s), "{name}");
            assert_eq!(sounds(&back).len(), sounds(&s).len(), "{name}");
        }
    }
}
