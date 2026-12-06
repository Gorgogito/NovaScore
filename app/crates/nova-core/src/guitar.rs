//! Fretted instruments: tuning and capo.
//!
//! The capo follows MuseScore: what is written (notes and fret numbers) is what the hand does, as if the capo were the
//! nut, and everything sounds `capo` semitones higher. Only `io::sounds` adds it.

use serde::{Deserialize, Serialize};

use crate::selection::EventRef;
use crate::tab::{self, Fret, MAX_FRET};
use crate::{Content, EditError, Event, ExtraPlace, Pitch, Score, Tech, MAX_VOICES};

/// Highest fret a capo is put on.
pub const MAX_CAPO: u8 = 12;

/// How the string moves during a bend (`Tech::Bend` says how far).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BendShape {
    /// Push up and stay.
    #[default]
    Bend,
    /// Push up and come back.
    Release,
    /// Pushed before the string is struck.
    PreBend,
    /// Pushed before it is struck and then let go.
    PreBendRelease,
}

impl BendShape {
    /// The curve as MuseScore draws and plays it: `(time, share)`, time out of 60 and share of the full bend.
    pub fn curve(self) -> &'static [(u32, u32)] {
        match self {
            BendShape::Bend => &[(0, 0), (15, 1), (60, 1)],
            BendShape::Release => &[(0, 0), (10, 1), (20, 1), (30, 0), (60, 0)],
            BendShape::PreBend => &[(0, 1), (60, 1)],
            BendShape::PreBendRelease => &[(0, 1), (15, 1), (30, 0), (60, 0)],
        }
    }
}

/// What the guitarist does to the notes of an event besides `Event::tech`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct GuitarFx {
    #[serde(default, skip_serializing_if = "is_plain")]
    pub bend: BendShape,
    #[serde(default, skip_serializing_if = "is_off")]
    pub vibrato: bool,
    #[serde(default, skip_serializing_if = "is_off")]
    pub palm_mute: bool,
    #[serde(default, skip_serializing_if = "is_off")]
    pub let_ring: bool,
    /// Struck with the string stopped: a click without pitch.
    #[serde(default, skip_serializing_if = "is_off")]
    pub dead: bool,
    /// Natural harmonic. The note is the one that sounds.
    #[serde(default, skip_serializing_if = "is_off")]
    pub harmonic: bool,
}

fn is_plain(s: &BendShape) -> bool {
    *s == BendShape::Bend
}

fn is_off(b: &bool) -> bool {
    !*b
}

impl GuitarFx {
    pub fn is_default(&self) -> bool {
        *self == GuitarFx::default()
    }
}

/// The fret written for a natural harmonic that sounds as the fretted note of `fret`: the node the finger touches.
pub fn harmonic_node(fret: u8) -> u8 {
    match fret {
        19 => 7,
        24 => 5,
        f => f,
    }
}

/// A change of the pitch wheel of a channel during playback.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BendEvent {
    pub part: usize,
    pub channel: u8,
    /// Playing time in ticks.
    pub at: u32,
    /// Hundredths of a semitone above the note.
    pub cents: i32,
}

/// Semitones the pitch wheel reaches either way on the channels that bend.
pub const BEND_RANGE: i32 = 12;

/// The 14-bit pitch wheel value for `cents`, with a range of `BEND_RANGE` semitones.
pub fn wheel(cents: i32) -> u16 {
    (8192 + cents * 8192 / (BEND_RANGE * 100)).clamp(0, 16383) as u16
}

const VIBRATO_PERIOD: u32 = 160;
const VIBRATO_CENTS: i32 = 40;
const CURVE_STEP: u32 = 20;

/// Cents above the written note `t` ticks into an event of `len` ticks that is bent and/or shaken.
fn cents_at(e: &Event, t: u32, len: u32) -> i32 {
    let mut cents = 0;
    // from when the vibrato starts: once the bend has arrived
    let mut steady = 0;
    if let Some(Tech::Bend(n)) = e.tech {
        let curve = e.guitar.bend.curve();
        let full = n as i64 * 100;
        let at = |p: (u32, u32)| ((p.0 as u64 * len as u64 / 60) as i64, p.1 as i64 * full);
        let mut value = at(curve[curve.len() - 1]).1;
        for w in curve.windows(2) {
            let (a, b) = (at(w[0]), at(w[1]));
            if (t as i64) < b.0 {
                value = a.1 + (b.1 - a.1) * (t as i64 - a.0) / (b.0 - a.0).max(1);
                break;
            }
        }
        cents = value as i32;
        steady = len / 4;
    }
    if e.guitar.vibrato && t >= steady {
        // a triangle that only goes up, as a finger shaking a string does
        let phase = (t - steady) % VIBRATO_PERIOD;
        let half = VIBRATO_PERIOD / 2;
        cents += VIBRATO_CENTS * (if phase < half { phase } else { VIBRATO_PERIOD - phase }) as i32 / half as i32;
    }
    cents
}

/// Pitch wheel changes of every bend and vibrato, in playing order. A bent note keeps its pitch while it dies away:
/// the wheel returns when the channel strikes its next note.
pub fn pitch_bends(score: &Score) -> Vec<BendEvent> {
    let order = score.playback_order();
    let chans = score.midi_channels();
    let sounds = crate::io::sounds(score);
    let mut out = Vec::new();
    for (pi, part) in score.parts.iter().enumerate() {
        if part.percussion {
            continue;
        }
        let mut offset = 0;
        // (start of the bent stretch, its end)
        let mut stretches: Vec<(u32, u32, Vec<(u32, i32)>)> = Vec::new();
        for &mi in &order {
            for voice in 0..MAX_VOICES {
                let Some(events) = part.measures.get(mi).and_then(|m| m.voice(voice)) else { continue };
                for e in events {
                    let bent = matches!(e.tech, Some(Tech::Bend(_))) || e.guitar.vibrato;
                    if !bent || !matches!(e.content, Content::Note { .. }) {
                        continue;
                    }
                    let start = offset + e.start;
                    let mut points: Vec<(u32, i32)> = Vec::new();
                    let mut t = 0;
                    while t < e.ticks {
                        points.push((start + t, cents_at(e, t, e.ticks)));
                        t += CURVE_STEP;
                    }
                    points.dedup_by_key(|p| p.1);
                    stretches.push((start, start + e.ticks, points));
                }
            }
            offset += score.measure_len(mi);
        }
        stretches.sort_by_key(|s| s.0);
        for (i, (_, end, points)) in stretches.iter().enumerate() {
            out.extend(points.iter().map(|&(at, cents)| BendEvent { part: pi, channel: chans[pi], at, cents }));
            let again = sounds.iter().filter(|s| s.part == pi && s.start >= *end).map(|s| s.start).min().unwrap_or(end + crate::PPQ * 2);
            // another bend that starts before that sets the wheel itself
            if stretches.get(i + 1).is_none_or(|next| next.0 > again) {
                out.push(BendEvent { part: pi, channel: chans[pi], at: again, cents: 0 });
            }
        }
    }
    out.sort_by_key(|e| e.at);
    out
}

/// Pitch wheel changes that should be heard: honours mute and solo like `io::audible_sounds`.
pub fn audible_bends(score: &Score) -> Vec<BendEvent> {
    let any_solo = score.parts.iter().any(|p| p.solo);
    pitch_bends(score).into_iter().filter(|e| if any_solo { score.parts[e.part].solo } else { !score.parts[e.part].muted }).collect()
}

impl Score {
    /// Put a guitar technique on the referenced notes of fretted instruments, or take it away when all of them have
    /// it. `name` is a mark ("vibrato", "palmmute", "letring", "dead", "harmonic") or the shape of a bend ("release",
    /// "prebend", "prerelease"; a note without a bend gets a full one). True when added.
    pub fn toggle_guitar(&mut self, refs: &[EventRef], name: &str) -> Result<bool, EditError> {
        let shape = match name {
            "release" => Some(BendShape::Release),
            "prebend" => Some(BendShape::PreBend),
            "prerelease" => Some(BendShape::PreBendRelease),
            "vibrato" | "palmmute" | "letring" | "dead" | "harmonic" => None,
            _ => return Err(EditError::OutOfRange),
        };
        let targets: Vec<EventRef> = refs
            .iter()
            .copied()
            .filter(|&r| self.parts.get(r.part).is_some_and(|p| p.tuning.is_some() && !p.percussion) && matches!(self.event(r).map(|e| &e.content), Some(Content::Note { .. })))
            .collect();
        if targets.is_empty() {
            return Err(EditError::OutOfRange);
        }
        let has = |e: &Event| match shape {
            Some(s) => matches!(e.tech, Some(Tech::Bend(_))) && e.guitar.bend == s,
            None => match name {
                "vibrato" => e.guitar.vibrato,
                "palmmute" => e.guitar.palm_mute,
                "letring" => e.guitar.let_ring,
                "dead" => e.guitar.dead,
                _ => e.guitar.harmonic,
            },
        };
        let on = !targets.iter().all(|&r| self.event(r).is_some_and(has));
        // a natural harmonic is only found over a few frets, and some move the note to the one that sounds
        let mut moves = Vec::new();
        if name == "harmonic" && on {
            for &r in &targets {
                if self.event(r).is_some_and(|e| e.guitar.harmonic) {
                    continue;
                }
                let frets = self.tab_positions(r.part, r.voice).remove(&(r.measure, r.start)).unwrap_or_default();
                let by: Option<Vec<(i32, u8)>> = frets
                    .iter()
                    .map(|f| {
                        let f = (*f)?;
                        // fret 7 sounds as fret 19, fret 5 as fret 24
                        let up = match f.fret {
                            7 => 12,
                            5 => 19,
                            12 | 19 | 24 => 0,
                            _ => return None,
                        };
                        Some((up, f.string))
                    })
                    .collect();
                moves.push((r, by.ok_or(EditError::NoHarmonic)?));
            }
        }
        for (r, by) in moves {
            let flats = self.part_key_at(r.part, r.measure) < 0;
            let e = self.event_mut(r).ok_or(EditError::OutOfRange)?;
            let Content::Note { pitches, .. } = &mut e.content else { continue };
            if by.iter().all(|m| m.0 == 0) {
                continue;
            }
            let mut notes: Vec<(Pitch, u8)> = pitches.iter().zip(&by).map(|(p, &(up, s))| (if up == 0 { *p } else { Pitch::from_midi((p.midi() + up).min(127), !flats) }, s)).collect();
            notes.sort_by_key(|(p, _)| (p.midi(), p.step));
            *pitches = notes.iter().map(|x| x.0).collect();
            e.strings = notes.iter().map(|x| x.1).collect();
        }
        for r in targets {
            let e = self.event_mut(r).ok_or(EditError::OutOfRange)?;
            match shape {
                Some(s) => {
                    if on && !matches!(e.tech, Some(Tech::Bend(_))) {
                        e.tech = Some(Tech::Bend(2));
                    }
                    e.guitar.bend = if on { s } else { BendShape::Bend };
                }
                None => match name {
                    "vibrato" => e.guitar.vibrato = on,
                    "palmmute" => e.guitar.palm_mute = on,
                    "letring" => e.guitar.let_ring = on,
                    "dead" => e.guitar.dead = on,
                    _ => e.guitar.harmonic = on,
                },
            }
        }
        Ok(on)
    }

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
    fn the_tablature_is_linked_to_its_staff() {
        let mut s = with_capo(false);
        s.put(0, 0, 0, PPQ, PPQ, Content::Note { pitches: vec![Pitch::from_midi(55, true), Pitch::from_midi(59, true)], tie: false }).unwrap();
        s.add_grace(0, 0, 0, PPQ, "acciaccatura").unwrap();
        s.set_text(0, 0, 0, PPQ, "dolce").unwrap();
        s.set_tech(0, 0, 0, PPQ, Some(crate::Tech::Bend(4))).unwrap();
        let text = crate::mscx_write::export_mscx(&s);
        let doc = roxmltree::Document::parse(&text).unwrap();
        let child = |n: roxmltree::Node, tag: &str| n.children().find(|c| c.has_tag_name(tag)).and_then(|c| c.text()).map(str::to_string);
        let score = doc.root_element().children().find(|c| c.has_tag_name("Score")).unwrap();
        let listed: Vec<_> = score.children().find(|c| c.has_tag_name("Part")).unwrap().children().filter(|c| c.has_tag_name("Staff")).collect();
        assert_eq!(child(listed[1], "linkedTo"), child(listed[0], "eid"));
        assert!(child(listed[0], "eid").is_some() && child(listed[0], "linkedTo").is_none());
        // every chord and note of the tablature is one of the staff above, grace notes included
        let staves: Vec<_> = score.children().filter(|c| c.has_tag_name("Staff")).collect();
        for tag in ["Chord", "Note"] {
            let above: Vec<_> = staves[0].descendants().filter(|n| n.has_tag_name(tag)).filter_map(|n| child(n, "eid")).collect();
            let linked: Vec<_> = staves[1].descendants().filter(|n| n.has_tag_name(tag)).map(|n| child(n, "linkedTo")).collect();
            assert_eq!(linked, above.into_iter().map(Some).collect::<Vec<_>>(), "{tag}");
        }
        // the bend belongs to the note on both
        assert!(staves.iter().all(|s| s.descendants().any(|n| n.has_tag_name("Bend"))));
        let back = crate::mscx::import_mscx(&text).unwrap().score;
        let e = back.event(crate::selection::EventRef { part: 0, voice: 0, measure: 0, start: PPQ }).unwrap();
        assert_eq!((back.parts.len(), e.tech, e.text.as_deref(), e.grace.len()), (1, Some(crate::Tech::Bend(4)), Some("dolce"), 1));
        // with parts of their own, the copy of the guitar links to the score
        s.add_part("Oboe", crate::Clef::Treble, 68, false);
        s.set_part_layout(0, crate::page::PartLayout { kept: true, ..Default::default() }).unwrap();
        let bytes = crate::mscx_write::export_mscz(&s, "t").unwrap();
        let mut z = zip::ZipArchive::new(std::io::Cursor::new(&bytes)).unwrap();
        let files: Vec<String> = (0..z.len())
            .map(|i| {
                let mut t = String::new();
                std::io::Read::read_to_string(&mut z.by_index(i).unwrap(), &mut t).unwrap_or_default();
                t
            })
            .filter(|t| t.contains("<Score>"))
            .collect();
        assert_eq!(files.len(), 2);
        let tags = |t: &str, open: &str| t.split(open).skip(1).map(|x| x.split('<').next().unwrap_or("").to_string()).collect::<Vec<_>>();
        let ids: Vec<String> = files.iter().flat_map(|t| tags(t, "<eid>")).collect();
        let unique: std::collections::HashSet<&String> = ids.iter().collect();
        assert_eq!(unique.len(), ids.len(), "no identity twice");
        assert!(files.iter().flat_map(|t| tags(t, "<linkedTo>")).all(|l| unique.contains(&l)));
        assert!(files.iter().all(|t| t.contains("<linkedTo>")));
        assert_eq!(crate::mscx::import_mscz(&bytes).unwrap().score.parts.len(), 2);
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

#[cfg(test)]
mod technique_tests {
    use super::*;
    use crate::{TimeSig, PPQ};

    /// Two measures of quarters on one guitar: B3, E3 (fret 2 of the D string), A3, E4 | E4 half, rest.
    fn riff() -> Score {
        let mut s = Score::new_piano("g", TimeSig { num: 4, den: 4 }, 0, 2);
        s.parts.truncate(1);
        s.parts[0].joined = false;
        s.parts[0].tuning = Some(tab::GUITAR.to_vec());
        for (k, midi) in [59, 52, 57, 64].into_iter().enumerate() {
            s.put(0, 0, 0, k as u32 * PPQ, PPQ, Content::Note { pitches: vec![Pitch::from_midi(midi, true)], tie: false }).unwrap();
        }
        s.put(0, 0, 1, 0, 2 * PPQ, Content::Note { pitches: vec![Pitch::from_midi(64, true)], tie: false }).unwrap();
        s
    }

    fn at(m: usize, start: u32) -> EventRef {
        EventRef { part: 0, voice: 0, measure: m, start }
    }

    fn all(s: &Score) -> Vec<(Option<Tech>, GuitarFx)> {
        s.parts[0].measures.iter().flat_map(|m| m.events.iter().filter(|e| matches!(e.content, Content::Note { .. })).map(|e| (e.tech, e.guitar))).collect()
    }

    /// Every technique somewhere, with a let ring that crosses the barline.
    fn marked() -> Score {
        let mut s = riff();
        s.set_tech(0, 0, 0, 0, Some(Tech::Bend(2))).unwrap();
        s.toggle_guitar(&[at(0, 0)], "release").unwrap();
        s.toggle_guitar(&[at(0, 480), at(0, 960)], "palmmute").unwrap();
        s.toggle_guitar(&[at(0, 960)], "dead").unwrap();
        s.toggle_guitar(&[at(0, 1440), at(1, 0)], "letring").unwrap();
        s.toggle_guitar(&[at(1, 0)], "vibrato").unwrap();
        s.toggle_guitar(&[at(1, 0)], "prebend").unwrap();
        s.toggle_guitar(&[at(0, 1440)], "harmonic").unwrap_err();
        s
    }

    #[test]
    fn marks_go_on_and_off_and_a_harmonic_moves_to_what_sounds() {
        let mut s = riff();
        assert!(s.toggle_guitar(&[at(0, 0), at(0, 480)], "palmmute").unwrap());
        assert!(!s.toggle_guitar(&[at(0, 0)], "palmmute").unwrap());
        assert!(!s.parts[0].measures[0].events[0].guitar.palm_mute && s.parts[0].measures[0].events[1].guitar.palm_mute);
        // a bend shape brings a bend with it; taking the bend away takes the shape
        assert!(s.toggle_guitar(&[at(0, 0)], "prebend").unwrap());
        assert_eq!((s.parts[0].measures[0].events[0].tech, s.parts[0].measures[0].events[0].guitar.bend), (Some(Tech::Bend(2)), BendShape::PreBend));
        s.set_tech(0, 0, 0, 0, Some(Tech::Bend(2))).unwrap();
        assert!(s.parts[0].measures[0].events[0].guitar.is_default());
        // B3 pinned to fret 7 of the first-position E string: the harmonic there sounds an octave above the open string's octave
        s.set_string(0, 0, 0, 0, 59, 5).unwrap();
        assert_eq!(s.tab_positions(0, 0)[&(0, 0)][0].unwrap().fret, 14);
        assert_eq!(s.toggle_guitar(&[at(0, 0)], "harmonic"), Err(EditError::NoHarmonic));
        s.parts[0].measures[0].events[0].strings = vec![6];
        assert_eq!(s.tab_positions(0, 0)[&(0, 0)][0].unwrap().fret, 19);
        s.parts[0].measures[0].events[0].content = Content::Note { pitches: vec![Pitch::from_midi(47, true)], tie: false };
        assert!(s.toggle_guitar(&[at(0, 0)], "harmonic").unwrap());
        let e = &s.parts[0].measures[0].events[0];
        assert!(matches!(&e.content, Content::Note { pitches, .. } if pitches[0].midi() == 59), "fret 7 sounds as fret 19");
        assert_eq!(s.tab_positions(0, 0)[&(0, 0)][0].map(|f| (f.fret, harmonic_node(f.fret))), Some((19, 7)));
        // without a tablature there is nothing to mark
        s.parts[0].tuning = None;
        assert!(s.toggle_guitar(&[at(0, 0)], "vibrato").is_err());
    }

    #[test]
    fn bends_and_vibrato_move_the_wheel() {
        let mut s = riff();
        s.set_tech(0, 0, 0, 0, Some(Tech::Bend(2))).unwrap();
        let b = pitch_bends(&s);
        assert_eq!((b[0].at, b[0].cents), (0, 0));
        assert!(b.iter().any(|e| e.at == 120 && e.cents == 200), "up by a quarter of the note: {b:?}");
        // back to rest when the next note is struck, not before
        assert_eq!(b.last().map(|e| (e.at, e.cents)), Some((480, 0)));
        s.toggle_guitar(&[at(0, 0)], "release").unwrap();
        let b = pitch_bends(&s);
        assert!(b.iter().any(|e| e.cents == 200) && b.iter().any(|e| e.at >= 240 && e.at < 480 && e.cents == 0));
        s.toggle_guitar(&[at(0, 0)], "prebend").unwrap();
        assert_eq!(pitch_bends(&s)[0].cents, 200, "already bent when struck");
        let mut s = riff();
        s.toggle_guitar(&[at(1, 0)], "vibrato").unwrap();
        let b = pitch_bends(&s);
        assert!(b.iter().map(|e| e.cents).max() == Some(VIBRATO_CENTS) && b.iter().all(|e| e.cents >= 0));
        assert!(pitch_bends(&riff()).is_empty());
        assert_eq!((wheel(0), wheel(BEND_RANGE * 100)), (8192, 16383));
        // the MIDI file says how far the wheel reaches and moves it
        let midi = crate::io::export_midi(&s);
        assert!(midi.windows(3).any(|w| w[0] == 0xb0 && w[1] == 6 && w[2] == BEND_RANGE as u8) && midi.windows(1).any(|w| w[0] == 0xe0));
    }

    #[test]
    fn muted_dead_and_ringing_notes_last_what_they_should() {
        let lengths = |s: &Score| crate::io::sounds(s).iter().map(|x| x.ticks).collect::<Vec<_>>();
        let plain = lengths(&riff());
        let mut s = riff();
        s.toggle_guitar(&[at(0, 0)], "palmmute").unwrap();
        s.toggle_guitar(&[at(0, 480)], "dead").unwrap();
        s.toggle_guitar(&[at(0, 960), at(0, 1440)], "letring").unwrap();
        let now = lengths(&s);
        assert_eq!((now[0], now[1]), (plain[0] / 2, 60));
        assert_eq!(now[2], 960, "the A rings through the next note");
        assert_eq!(now[3], plain[3]);
    }

    #[test]
    fn techniques_go_to_musescore_and_back() {
        for tab_only in [false, true] {
            let mut s = marked();
            s.parts[0].tab_only = tab_only;
            let text = crate::mscx_write::export_mscx(&s);
            let staves = if tab_only { 1 } else { 2 };
            for (tag, n) in [("<Bend>", 2), ("<PalmMute/>", 1), ("<LetRing/>", 1), ("guitarVibrato", 1), ("<dead>1</dead>", 1)] {
                assert_eq!(text.matches(tag).count(), n * staves, "{tag} {tab_only}");
            }
            let back = crate::mscx::import_mscx(&text).unwrap().score;
            assert_eq!(all(&back), all(&s), "{tab_only}");
            let again = crate::mscx_write::export_mscx(&back);
            for tag in ["<Bend>", "type=\"PalmMute\"", "type=\"LetRing\"", "type=\"Vibrato\"", "<head>", "<dead>"] {
                assert_eq!(again.matches(tag).count(), text.matches(tag).count(), "written once: {tag}");
            }
        }
        let mut s = riff();
        s.set_string(0, 0, 0, 0, 59, 2).unwrap();
        s.parts[0].measures[0].events[0].guitar.harmonic = true;
        let back = crate::mscx::import_mscx(&crate::mscx_write::export_mscx(&s)).unwrap().score;
        assert!(back.parts[0].measures[0].events[0].guitar.harmonic);
    }

    #[test]
    fn techniques_go_to_musicxml_and_back() {
        let mut s = marked();
        s.parts[0].measures[0].events[3].guitar.harmonic = true;
        let back = crate::io::import_musicxml(&crate::io::export_musicxml(&s)).unwrap().score;
        assert_eq!(all(&back), all(&s));
        // the cross of a hi-hat is a notehead, not a stopped string
        let drums = r#"<score-partwise><part-list><score-part id="P1"><part-name>Bat</part-name></score-part></part-list><part id="P1"><measure number="1"><attributes><divisions>1</divisions><clef><sign>percussion</sign></clef></attributes><note><pitch><step>F</step><alter>1</alter><octave>2</octave></pitch><duration>1</duration><voice>1</voice><type>quarter</type><notehead>x</notehead></note></measure></part></score-partwise>"#;
        let kit = crate::io::import_musicxml(drums).unwrap().score;
        assert!(kit.parts[0].measures[0].events.iter().all(|e| e.guitar.is_default()));
        assert_eq!(crate::io::sounds(&kit)[0].ticks, PPQ);
    }
}
