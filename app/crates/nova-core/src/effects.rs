//! Arpeggios, tremolos and glissandos.

use serde::{Deserialize, Serialize};

use crate::selection::EventRef;
use crate::{valid_duration, Content, EditError, Event, Score};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Arpeggio {
    Normal,
    Up,
    Down,
}

impl Arpeggio {
    /// MuseScore's `<subtype>`.
    pub fn mscx(self) -> u8 {
        match self {
            Arpeggio::Normal => 0,
            Arpeggio::Up => 1,
            Arpeggio::Down => 2,
        }
    }

    pub fn from_mscx(n: &str) -> Option<Arpeggio> {
        match n {
            "0" => Some(Arpeggio::Normal),
            "1" => Some(Arpeggio::Up),
            "2" => Some(Arpeggio::Down),
            _ => None,
        }
    }

    pub fn xml(self) -> &'static str {
        match self {
            Arpeggio::Normal => "<arpeggiate/>",
            Arpeggio::Up => "<arpeggiate direction=\"up\"/>",
            Arpeggio::Down => "<arpeggiate direction=\"down\"/>",
        }
    }
}

/// Number of strokes: 1 is eighths, 2 sixteenths, 3 thirty-seconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tremolo {
    /// The note itself is repeated.
    Single(u8),
    /// It alternates with the next note. Each of the two is written with twice its length.
    Pair(u8),
}

impl Tremolo {
    /// Length of each repeated note, in ticks.
    pub fn unit(strokes: u8) -> u32 {
        480 >> strokes.clamp(1, 3)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Gliss {
    Straight,
    Wavy,
}

/// Strokes of the two-note tremolo `a` and `b` form, if they still can: two plain notes of the same value, the first
/// marked, whose written (doubled) value exists.
pub fn pair(a: &Event, b: &Event) -> Option<u8> {
    let note = |e: &Event| matches!(e.content, Content::Note { .. }) && e.tuplet.is_none();
    match a.tremolo {
        Some(Tremolo::Pair(n)) if note(a) && note(b) && a.ticks == b.ticks && b.start == a.start + a.ticks && valid_duration(2 * a.ticks) => Some(n),
        _ => None,
    }
}

/// One of the signs, as the interface names them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    Arpeggio(Arpeggio),
    Tremolo(Tremolo),
    Gliss(Gliss),
}

impl Effect {
    pub fn from_name(name: &str) -> Option<Effect> {
        Some(match name {
            "arpeggio" => Effect::Arpeggio(Arpeggio::Normal),
            "arpeggioup" => Effect::Arpeggio(Arpeggio::Up),
            "arpeggiodown" => Effect::Arpeggio(Arpeggio::Down),
            "tremolo1" => Effect::Tremolo(Tremolo::Single(1)),
            "tremolo2" => Effect::Tremolo(Tremolo::Single(2)),
            "tremolo3" => Effect::Tremolo(Tremolo::Single(3)),
            "pair1" => Effect::Tremolo(Tremolo::Pair(1)),
            "pair2" => Effect::Tremolo(Tremolo::Pair(2)),
            "pair3" => Effect::Tremolo(Tremolo::Pair(3)),
            "gliss" => Effect::Gliss(Gliss::Straight),
            "glisswavy" => Effect::Gliss(Gliss::Wavy),
            _ => return None,
        })
    }
}

impl Score {
    /// Put the sign on the referenced notes that can carry it, or remove it when all of them have it. True when added.
    /// A two-note tremolo goes on the first one only, which must be followed by a note of its value.
    pub fn toggle_effect(&mut self, refs: &[EventRef], effect: Effect) -> Result<bool, EditError> {
        let pitches = |s: &Score, r: EventRef| match s.event(r).map(|e| &e.content) {
            Some(Content::Note { pitches, .. }) => pitches.len(),
            _ => 0,
        };
        let targets: Vec<EventRef> = match effect {
            Effect::Arpeggio(_) => refs.iter().copied().filter(|&r| pitches(self, r) > 1).collect(),
            Effect::Tremolo(Tremolo::Single(_)) | Effect::Gliss(_) => refs.iter().copied().filter(|&r| pitches(self, r) > 0).collect(),
            Effect::Tremolo(Tremolo::Pair(n)) => refs
                .first()
                .copied()
                .filter(|&r| {
                    let next = self.event(r).map(|e| EventRef { start: r.start + e.ticks, ..r });
                    match (self.event(r), next.and_then(|x| self.event(x))) {
                        (Some(a), Some(b)) => pair(&Event { tremolo: Some(Tremolo::Pair(n)), ..a.clone() }, b).is_some(),
                        _ => false,
                    }
                })
                .into_iter()
                .collect(),
        };
        if targets.is_empty() {
            return Err(EditError::OutOfRange);
        }
        let has = |e: &Event| match effect {
            Effect::Arpeggio(a) => e.arpeggio == Some(a),
            Effect::Tremolo(t) => e.tremolo == Some(t),
            Effect::Gliss(g) => e.gliss == Some(g),
        };
        let all = targets.iter().all(|&r| self.event(r).is_some_and(has));
        for r in targets {
            let e = self.event_mut(r).ok_or(EditError::OutOfRange)?;
            match effect {
                Effect::Arpeggio(a) => {
                    e.arpeggio = (!all).then_some(a);
                    e.extras.retain(|x| !x.xml.starts_with("<Arpeggio"));
                }
                Effect::Tremolo(t) => {
                    e.tremolo = (!all).then_some(t);
                    e.extras.retain(|x| !x.xml.starts_with("<Tremolo"));
                    let ticks = e.ticks;
                    if let Tremolo::Pair(_) = t {
                        // the second note belongs to the first now, and so does neither of a pair before it
                        if let Some(second) = self.event_mut(EventRef { start: r.start + ticks, ..r }) {
                            second.tremolo = None;
                        }
                        let events = self.voice_events_mut(r.part, r.voice, r.measure)?;
                        for before in events.iter_mut().filter(|b| b.start + b.ticks == r.start && matches!(b.tremolo, Some(Tremolo::Pair(_)))) {
                            before.tremolo = None;
                        }
                    }
                }
                Effect::Gliss(g) => e.gliss = (!all).then_some(g),
            }
        }
        Ok(!all)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Pitch, TimeSig, PPQ};

    fn p(step: u8, octave: i8) -> Pitch {
        Pitch { step, alter: 0, octave }
    }

    /// C-E-G chord, C5, then two quarters E5 and G5; second bar: half C4 and quarter C5.
    fn score() -> Score {
        let mut s = Score::new("t", TimeSig { num: 4, den: 4 }, 0, 3);
        s.tempo = 120;
        s.put_note(0, 0, 0, 0, PPQ, vec![p(0, 4), p(2, 4), p(4, 4)]).unwrap();
        for (i, q) in [p(0, 5), p(2, 5), p(4, 5)].into_iter().enumerate() {
            s.put_note(0, 0, 0, (i as u32 + 1) * PPQ, PPQ, vec![q]).unwrap();
        }
        s.put_note(0, 0, 1, 0, 2 * PPQ, vec![p(0, 4)]).unwrap();
        s.put_note(0, 0, 1, 2 * PPQ, PPQ, vec![p(0, 5)]).unwrap();
        s
    }

    fn at(measure: usize, start: u32) -> EventRef {
        EventRef { part: 0, voice: 0, measure, start }
    }

    fn marks(s: &Score) -> Vec<(Option<Arpeggio>, Option<Tremolo>, Option<Gliss>)> {
        s.parts[0].measures.iter().flat_map(|m| m.events.iter().map(|e| (e.arpeggio, e.tremolo, e.gliss))).collect()
    }

    fn marked() -> Score {
        let mut s = score();
        s.toggle_effect(&[at(0, 0)], Effect::Arpeggio(Arpeggio::Down)).unwrap();
        s.toggle_effect(&[at(0, PPQ)], Effect::Tremolo(Tremolo::Single(2))).unwrap();
        s.toggle_effect(&[at(0, 2 * PPQ)], Effect::Tremolo(Tremolo::Pair(3))).unwrap();
        s.toggle_effect(&[at(1, 0)], Effect::Gliss(Gliss::Wavy)).unwrap();
        s
    }

    fn heard(s: &Score, from: u32, to: u32) -> Vec<(u32, u32, i32)> {
        let mut v: Vec<_> = crate::io::sounds(s).iter().filter(|x| x.start >= from && x.start < to).map(|x| (x.start, x.ticks, x.midi)).collect();
        v.sort();
        v
    }

    #[test]
    fn they_go_only_where_they_make_sense() {
        let mut s = score();
        assert!(s.toggle_effect(&[at(0, PPQ)], Effect::Arpeggio(Arpeggio::Normal)).is_err(), "a single note");
        assert!(s.toggle_effect(&[at(0, 3 * PPQ)], Effect::Tremolo(Tremolo::Pair(1))).is_err(), "nothing after it in the measure");
        assert!(s.toggle_effect(&[at(1, 0)], Effect::Tremolo(Tremolo::Pair(1))).is_err(), "different values");
        assert!(s.toggle_effect(&[at(0, 0), at(0, PPQ)], Effect::Arpeggio(Arpeggio::Up)).unwrap());
        assert_eq!(marks(&s)[1].0, None);
        assert!(!s.toggle_effect(&[at(0, 0)], Effect::Arpeggio(Arpeggio::Up)).unwrap());
        // a pair that starts on the second note of another takes it apart
        s.toggle_effect(&[at(0, PPQ)], Effect::Tremolo(Tremolo::Pair(1))).unwrap();
        s.toggle_effect(&[at(0, 2 * PPQ)], Effect::Tremolo(Tremolo::Pair(2))).unwrap();
        assert_eq!((marks(&s)[1].1, marks(&s)[2].1), (None, Some(Tremolo::Pair(2))));
    }

    #[test]
    fn deleting_the_note_removes_them() {
        let mut s = marked();
        s.delete_event(0, 0, 0, 0).unwrap();
        s.delete_event(0, 0, 0, PPQ).unwrap();
        s.delete_event(0, 0, 1, 0).unwrap();
        assert!(marks(&s).iter().all(|m| m.0.is_none() && m.2.is_none() && !matches!(m.1, Some(Tremolo::Single(_)))));
    }

    #[test]
    fn how_they_sound() {
        let s = marked();
        // arpeggio downwards: G first, then E, then C
        assert_eq!(heard(&s, 0, PPQ), vec![(0, PPQ, 67), (30, PPQ - 30, 64), (60, PPQ - 60, 60)]);
        // two strokes: sixteenths
        assert_eq!(heard(&s, PPQ, 2 * PPQ), (0..4).map(|i| (PPQ + i * 120, 120, 72)).collect::<Vec<_>>());
        // three strokes between two notes: thirty-seconds, alternating over both
        let pair = heard(&s, 2 * PPQ, 4 * PPQ);
        assert_eq!(pair.len(), 16);
        assert_eq!(pair[..3], [(960, 60, 76), (1020, 60, 79), (1080, 60, 76)]);
        // glissando from C4 to C5: the note holds half its time, then runs up
        let g = heard(&s, 4 * PPQ, 6 * PPQ);
        assert_eq!((g[0], g.len(), g[1].2, g[11].2), ((4 * PPQ, PPQ + 7, 60), 12, 61, 71));
    }

    #[test]
    fn they_survive_musicxml_and_mscz() {
        let s = marked();
        let xml = crate::io::export_musicxml(&s);
        let from_xml = crate::io::import_musicxml(&xml).unwrap().score;
        assert_eq!(marks(&from_xml), marks(&s), "{xml}");
        let mscz = crate::mscx_write::export_mscz(&s, "t").unwrap();
        let from_mscz = crate::mscx::import_mscz(&mscz).unwrap();
        assert_eq!(marks(&from_mscz.score), marks(&s));
        let lengths = |s: &Score| s.parts[0].measures.iter().map(|m| m.events.iter().map(|e| e.ticks).collect::<Vec<_>>()).collect::<Vec<_>>();
        assert_eq!(lengths(&from_mscz.score), lengths(&s));
        assert_eq!(lengths(&from_xml), lengths(&s));
        assert!(!from_mscz.warnings.iter().any(|w| w.contains("arpegios")), "{:?}", from_mscz.warnings);
        // again, without piling up copies
        let again = crate::mscx_write::export_mscx(&from_mscz.score);
        assert_eq!((again.matches("<Arpeggio>").count(), again.matches("<TremoloSingleChord>").count(), again.matches("<TremoloTwoChord>").count()), (1, 1, 1));
    }

    #[test]
    fn the_sample_file_is_read() {
        let r = crate::io::import_musicxml(include_str!("../../../../samples/arpegios.musicxml")).unwrap();
        let m: Vec<_> = marks(&r.score).into_iter().filter(|m| m.0.is_some() || m.1.is_some() || m.2.is_some()).collect();
        assert_eq!(m.len(), 8, "{m:?}");
        assert_eq!(m[6].1, Some(Tremolo::Pair(3)));
        assert_eq!(m[7].2, Some(Gliss::Wavy));
    }

    #[test]
    fn an_old_file_without_the_fields_opens() {
        let text = serde_json::to_string(&score()).unwrap();
        assert!(!text.contains("arpeggio") && !text.contains("tremolo") && !text.contains("gliss") && Score::from_nova(&text).is_ok());
    }
}
