//! Playback flattening, MIDI export and MusicXML import/export.

use crate::page::{LayoutBreak, PageSetup};
use crate::engraving::{beam_span, joins, BeamMode, Numbering, StemDir};
use crate::holds::{Breath, Fermata};
use crate::grace::{Grace, MAX_GRACES};
use crate::effects::{Arpeggio, Gliss, Tremolo};
use crate::chords::{ChordMark, Quality};
use crate::adjust::{Adjusted, Target};
use crate::*;
use serde::Serialize;
use std::fmt::Write as _;

/// A sounding note with ties already merged. Ticks are absolute from the start of the score.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Sound {
    pub part: usize,
    /// MIDI channel (0-15) of the part.
    pub channel: u8,
    pub start: u32,
    pub ticks: u32,
    pub midi: i32,
    /// MIDI velocity: dynamics set it, hairpins ramp it and accents raise it.
    pub velocity: u8,
}

/// Velocity of a part over time: the last dynamic marking holds until the next one, and a
/// crescendo / decrescendo ramps towards the next marking (or 25 steps away without one).
struct Velocity {
    points: Vec<(u32, i32)>,
    ramps: Vec<(u32, u32, bool)>, // start, end, crescendo
}

impl Velocity {
    const DEFAULT: i32 = 80;

    fn new(part: &Part, starts: &[u32]) -> Velocity {
        let mut points: Vec<(u32, i32)> = Vec::new();
        for (mi, m) in part.measures.iter().enumerate() {
            for v in 0..MAX_VOICES {
                for e in m.voice(v).into_iter().flatten() {
                    if let Some(d) = e.dynamic {
                        points.push((starts[mi] + e.start, d.velocity() as i32));
                    }
                }
            }
        }
        points.sort_by_key(|p| p.0);
        let at = |p: SpPos| starts.get(p.measure).copied().unwrap_or(0) + p.tick;
        let ramps = part.spanners.iter().filter(|s| matches!(s.kind, SpannerKind::Crescendo | SpannerKind::Decrescendo)).map(|s| (at(s.start), at(s.end), s.kind == SpannerKind::Crescendo)).collect();
        Velocity { points, ramps }
    }

    fn held(&self, abs: u32) -> i32 {
        self.points.iter().rev().find(|p| p.0 <= abs).map_or(Self::DEFAULT, |p| p.1)
    }

    fn at(&self, abs: u32) -> i32 {
        let base = self.held(abs);
        for &(a, b, cresc) in &self.ramps {
            if abs >= a && abs < b {
                let from = self.held(a);
                let target = match self.points.iter().find(|p| p.0 >= b) {
                    Some(p) if (p.1 > from) == cresc && p.1 != from => p.1,
                    _ => from + if cresc { 25 } else { -25 },
                };
                let t = (abs - a) as f64 / (b - a) as f64;
                return (from as f64 + (target - from) as f64 * t).round() as i32;
            }
        }
        base
    }
}

/// Start tick (in playing time) of every measure of the unfolded playback order.
fn play_offsets(score: &Score, order: &[usize]) -> Vec<u32> {
    let mut off = Vec::with_capacity(order.len());
    let mut pos = 0;
    for &mi in order {
        off.push(pos);
        pos += score.measure_len(mi);
    }
    off
}

/// How long a dead note is heard.
const DEAD_TICKS: u32 = 60;

/// Stretches of playing time, `(start, end)`, where the notes of a part are left to ring: events marked so, one after
/// another in a voice.
fn let_ring_spans(score: &Score, part: &Part, order: &[usize], offsets: &[u32]) -> Vec<(u32, u32)> {
    let mut out = Vec::new();
    for voice in 0..MAX_VOICES {
        let mut open: Option<(u32, u32)> = None;
        for (k, &mi) in order.iter().enumerate() {
            let events = part.measures.get(mi).and_then(|m| m.voice(voice)).map_or(&[][..], |v| &v[..]);
            for e in events {
                if e.guitar.let_ring {
                    let end = offsets[k] + e.start + e.ticks;
                    open = Some((open.map_or(offsets[k] + e.start, |o| o.0), end));
                } else {
                    out.extend(open.take());
                }
            }
            // a measure without the voice ends the passage
            if events.is_empty() && open.is_some_and(|o| o.1 < offsets[k] + score.measure_len(mi)) {
                out.extend(open.take());
            }
        }
        out.extend(open);
    }
    out
}

/// Pitch a trill alternates with: the next note of the major scale of the key above `midi`.
fn trill_upper(midi: i32, fifths: i8) -> i32 {
    let tonic = (fifths as i32 * 7).rem_euclid(12);
    let in_scale = |m: i32| [0, 2, 4, 5, 7, 9, 11].contains(&(m - tonic).rem_euclid(12));
    (1..=2).map(|d| midi + d).find(|&m| in_scale(m)).unwrap_or(midi + 2)
}

/// Pitch a step below `midi` in the major scale of the key.
fn scale_lower(midi: i32, fifths: i8) -> i32 {
    let tonic = (fifths as i32 * 7).rem_euclid(12);
    let in_scale = |m: i32| [0, 2, 4, 5, 7, 9, 11].contains(&(m - tonic).rem_euclid(12));
    (1..=2).map(|d| midi - d).find(|&m| in_scale(m)).unwrap_or(midi - 2)
}

/// An ornament written out as the notes it plays inside the note's length: (pitch, ticks) pairs.
/// `None` when the note is too short to hold it.
fn ornament_notes(a: Artic, s: &Sound, fifths: i8) -> Option<Vec<(i32, u32)>> {
    let (up, down) = (trill_upper(s.midi, fifths), scale_lower(s.midi, fifths));
    let t = s.ticks;
    match a {
        Artic::Mordent | Artic::ShortTrill => {
            let len = 60;
            (t >= 3 * len).then(|| vec![(s.midi, len), (if a == Artic::Mordent { down } else { up }, len), (s.midi, t - 2 * len)])
        }
        Artic::Turn | Artic::InvertedTurn => {
            let len = (t / 4).min(90);
            (len >= 40).then(|| {
                let (first, third) = if a == Artic::Turn { (up, down) } else { (down, up) };
                vec![(first, len), (s.midi, len), (third, len), (s.midi, t - 3 * len)]
            })
        }
        _ => None,
    }
}

/// The notes of the score as they play: repeats and voltas are unfolded, tied notes are merged,
/// dynamics, articulations and trills shape velocity and length. `start` is playing time.
pub fn sounds(score: &Score) -> Vec<Sound> {
    let starts = score.measure_starts(score.parts.iter().map(|p| p.measures.len()).max().unwrap_or(0));
    let order = score.playback_order();
    let offsets = play_offsets(score, &order);
    let mut out: Vec<Sound> = Vec::new();
    // per sound: position in the written score (for trills) and the voice
    let mut written_at: Vec<(u32, usize)> = Vec::new();
    let chans = score.midi_channels();
    let mut gates: Vec<(usize, u32, f64)> = Vec::new(); // sound index, written ticks, gate
    let mut ornaments: std::collections::HashMap<usize, Artic> = Default::default(); // sound index -> ornament
    for (pi, part) in score.parts.iter().enumerate() {
      let velocity = Velocity::new(part, &starts);
      for voice in 0..MAX_VOICES {
        let mut open: Vec<(i32, usize)> = Vec::new();
        let mut prev_mi: Option<usize> = None;
        for (k, &mi) in order.iter().enumerate() {
            // a tie only continues into the measure that follows it in the score
            if prev_mi.map_or(true, |p| p + 1 != mi) {
                open.clear();
            }
            prev_mi = Some(mi);
            let Some(evs) = part.measures.get(mi).and_then(|m| m.voice(voice)) else {
                open.clear();
                continue;
            };
            for (ei, e) in evs.iter().enumerate() {
                let abs = starts[mi] + e.start;
                let play = offsets[k] + e.start;
                // the second note of a two-note tremolo was played with the first
                if ei > 0 && crate::effects::pair(&evs[ei - 1], e).is_some() {
                    open.clear();
                    continue;
                }
                // tremolos are written out as the notes they play
                if let (Content::Note { pitches, .. }, Some(tremolo)) = (&e.content, e.tremolo) {
                    let other = evs.get(ei + 1).filter(|n| crate::effects::pair(e, n).is_some());
                    let (strokes, total) = match (tremolo, other) {
                        (Tremolo::Single(n), _) => (Some(n), e.ticks),
                        (Tremolo::Pair(n), Some(o)) => (Some(n), e.ticks + o.ticks),
                        (Tremolo::Pair(_), None) => (None, 0),
                    };
                    if let Some(strokes) = strokes {
                        let unit = Tremolo::unit(strokes);
                        let vel = (velocity.at(abs) as i32 + e.articulations.iter().map(|a| a.velocity_boost()).max().unwrap_or(0) as i32).clamp(1, 127) as u8;
                        for step in 0..(total / unit).max(1) {
                            let chord = match other.map(|o| &o.content) {
                                Some(Content::Note { pitches: second, .. }) if step % 2 == 1 => second,
                                _ => pitches,
                            };
                            for p in chord {
                                out.push(Sound { part: pi, channel: chans[pi], start: play + step * unit, ticks: unit.min(total - step * unit), midi: p.midi(), velocity: vel });
                                written_at.push((abs, usize::MAX));
                            }
                        }
                        open.clear();
                        continue;
                    }
                }
                match &e.content {
                    Content::Rest => open.clear(),
                    Content::Note { pitches, tie } => {
                        // grace notes take their time from the start of the note, unless it only continues a tie
                        let tied_in = pitches.iter().any(|p| open.iter().any(|(x, _)| *x == p.midi()));
                        let (each, lead) = if tied_in { (0, 0) } else { crate::grace::timing(&e.grace, e.ticks) };
                        if lead > 0 {
                            for (i, g) in e.grace.iter().enumerate() {
                                for p in &g.pitches {
                                    out.push(Sound { part: pi, channel: chans[pi], start: play + i as u32 * each, ticks: each, midi: p.midi(), velocity: velocity.at(abs).clamp(1, 127) as u8 });
                                    // no voice: trills do not touch them
                                    written_at.push((abs, usize::MAX));
                                }
                            }
                        }
                        let mut next = Vec::new();
                        for p in pitches {
                            let midi = p.midi();
                            let idx = match open.iter().find(|(x, _)| *x == midi) {
                                Some(&(_, idx)) => {
                                    out[idx].ticks += e.ticks;
                                    idx
                                }
                                None => {
                                    let boost = e.articulations.iter().map(|a| a.velocity_boost()).max().unwrap_or(0);
                                    let vel = (velocity.at(abs) + boost).clamp(1, 127) as u8;
                                    out.push(Sound { part: pi, channel: chans[pi], start: play + lead, ticks: e.ticks - lead, midi, velocity: vel });
                                    written_at.push((abs, voice));
                                    let mut gate = e.articulations.iter().map(|a| a.gate()).fold(1.0, f64::min);
                                    // a stopped string is a click; a muted one dies early
                                    if e.guitar.dead {
                                        gate = gate.min(DEAD_TICKS as f64 / (e.ticks - lead).max(1) as f64);
                                    } else if e.guitar.palm_mute {
                                        gate = gate.min(0.5);
                                    }
                                    if e.guitar.dead || e.guitar.palm_mute {
                                        if let Some(sound) = out.last_mut() {
                                            sound.velocity = ((sound.velocity as u32 * 4 / 5) as u8).max(1);
                                        }
                                    }
                                    if gate < 1.0 {
                                        gates.push((out.len() - 1, e.ticks - lead, gate));
                                    }
                                    if let Some(o) = e.articulations.iter().find(|a| a.is_ornament()) {
                                        ornaments.insert(out.len() - 1, *o);
                                    }
                                    out.len() - 1
                                }
                            };
                            if *tie {
                                next.push((midi, idx));
                            }
                        }
                        // a rolled chord: each note a little after the one before it
                        if let (Some(a), true) = (e.arpeggio, pitches.len() > 1 && !tied_in) {
                            let mut rolled: Vec<i32> = pitches.iter().map(|p| p.midi()).collect();
                            rolled.sort_unstable();
                            if a == Arpeggio::Down {
                                rolled.reverse();
                            }
                            let step = (e.ticks / (2 * rolled.len() as u32)).min(30);
                            for (i, midi) in rolled.into_iter().enumerate() {
                                if let Some(sound) = out.iter_mut().rev().find(|s| s.part == pi && s.midi == midi) {
                                    let late = (i as u32 * step).min(sound.ticks.saturating_sub(1));
                                    sound.start += late;
                                    sound.ticks -= late;
                                }
                            }
                        }
                        // a glissando: the second half of the note runs by semitones towards the next one
                        if e.gliss.is_some() {
                            let next = evs.get(ei + 1).or_else(|| order.get(k + 1).filter(|&&n| n == mi + 1).and_then(|&n| part.measures.get(n)?.voice(voice)?.first()));
                            let top = |x: &Event| match &x.content {
                                Content::Note { pitches, .. } => pitches.iter().map(|p| p.midi()).max(),
                                Content::Rest => None,
                            };
                            if let (Some(from), Some(to)) = (top(e), next.and_then(top)) {
                                let steps = (to - from).unsigned_abs().saturating_sub(1);
                                let run = e.ticks / 2;
                                if steps > 0 && run >= steps {
                                    let each = run / steps;
                                    if let Some(sound) = out.iter_mut().rev().find(|s| s.part == pi && s.midi == from) {
                                        sound.ticks = sound.ticks.saturating_sub(each * steps).max(1);
                                        let vel = sound.velocity;
                                        for i in 0..steps {
                                            let midi = from + (to - from).signum() * (i as i32 + 1);
                                            out.push(Sound { part: pi, channel: chans[pi], start: play + e.ticks - each * (steps - i), ticks: each, midi, velocity: vel });
                                            written_at.push((abs, usize::MAX));
                                        }
                                    }
                                }
                            }
                        }
                        // a breath mark releases early what ends on this note
                        if let Some(b) = e.breath {
                            for p in pitches {
                                let midi = p.midi();
                                if let Some(sound) = out.iter_mut().rev().find(|s| s.part == pi && s.midi == midi) {
                                    sound.ticks = sound.ticks - (e.ticks - b.shorten(e.ticks));
                                }
                            }
                        }
                        open = next;
                    }
                }
            }
        }
      }
    }
    // Let ring: the string keeps sounding until the passage marked so ends, or it is struck again.
    for (pi, part) in score.parts.iter().enumerate() {
        for (from, to) in let_ring_spans(score, part, &order, &offsets) {
            let struck: Vec<(i32, u32)> = out.iter().filter(|s| s.part == pi).map(|s| (s.midi, s.start)).collect();
            for s in out.iter_mut().filter(|s| s.part == pi && s.start >= from && s.start < to) {
                let again = struck.iter().filter(|&&(m, at)| m == s.midi && at > s.start).map(|&(_, at)| at).min().unwrap_or(to);
                let until = to.min(again).min(s.start + PPQ * 16);
                s.ticks = s.ticks.max(until - s.start);
            }
        }
    }
    // Staccato and friends shorten notes, except those joined by a tie.
    let mut gate_of: std::collections::HashMap<(usize, u32, i32), u32> = Default::default();
    for (i, written, gate) in gates {
        gate_of.insert((out[i].part, written_at[i].0, out[i].midi), written);
        if out[i].ticks == written {
            out[i].ticks = ((written as f64 * gate).round() as u32).max(MIN_TICKS / 2);
        }
    }
    // Swing: written positions stay; a note that starts or ends on a swung off-beat moves with it.
    if !score.swing.is_empty() {
        for (s, &(abs, voice)) in out.iter_mut().zip(&written_at) {
            // tremolo strokes and grace notes are not written positions
            if voice == usize::MAX {
                continue;
            }
            let shift = |at: u32| {
                let (m, t) = score.locate(at);
                score.swing_shift(s.part, m, t)
            };
            let (from, written) = (shift(abs), s.ticks.max(1));
            // a shortened note keeps its share of the swung length
            let length = gate_of.get(&(s.part, abs, s.midi)).copied().unwrap_or(written).max(1);
            let to = shift(abs + length);
            s.start += from;
            s.ticks = ((written as i64 * (length as i64 + to as i64 - from as i64)) / length as i64).max(1) as u32;
        }
    }
    // Trills: the note alternates with its upper neighbour in 32nd notes.
    let any_trill = score.parts.iter().any(|p| p.spanners.iter().any(|s| s.kind == SpannerKind::Trill));
    if !any_trill && ornaments.is_empty() {
        return under_capo(score, out);
    }
    let mut result = Vec::with_capacity(out.len());
    for (i, (s, (abs, voice))) in out.into_iter().zip(written_at).enumerate() {
        let part = &score.parts[s.part];
        // Mordents and turns are written out as the notes they play.
        if let (Some(&o), false) = (ornaments.get(&i), part.percussion) {
            if let Some(notes) = ornament_notes(o, &s, score.key_at(score.locate(abs).0)) {
                let mut t = 0;
                for (midi, len) in notes {
                    result.push(Sound { start: s.start + t, ticks: len, midi, ..s.clone() });
                    t += len;
                }
                continue;
            }
        }
        let trilled = !part.percussion
            && part.spanners.iter().any(|sp| {
                let at = |p: SpPos| starts.get(p.measure).copied().unwrap_or(0) + p.tick;
                sp.kind == SpannerKind::Trill && sp.voice as usize == voice && abs >= at(sp.start) && abs < at(sp.end)
            });
        if !trilled || s.ticks < 2 * 60 {
            result.push(s);
            continue;
        }
        let upper = trill_upper(s.midi, score.key_at(score.locate(abs).0));
        let (mut t, mut up) = (0u32, false);
        while t < s.ticks {
            let len = 60.min(s.ticks - t);
            result.push(Sound { start: s.start + t, ticks: len, midi: if up { upper } else { s.midi }, ..s.clone() });
            t += len;
            up = !up;
        }
    }
    under_capo(score, result)
}

/// What is written under a capo sounds higher; swing and ornaments work with the written notes.
fn under_capo(score: &Score, mut sounds: Vec<Sound>) -> Vec<Sound> {
    for s in &mut sounds {
        s.midi = (s.midi + score.parts[s.part].capo as i32).min(127);
    }
    sounds
}

/// Sustain pedal change (MIDI controller 64).
/// The sound a channel takes at a moment of the playback.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProgramEvent {
    pub part: usize,
    pub channel: u8,
    pub at: u32,
    pub program: u8,
}

/// The changes of sound of the parts that change instrument, as they are played (repeats unfolded).
pub fn programs(score: &Score) -> Vec<ProgramEvent> {
    let order = score.playback_order();
    let offsets = play_offsets(score, &order);
    let chans = score.midi_channels();
    let mut out = Vec::new();
    for (pi, part) in score.parts.iter().enumerate() {
        if part.joined || part.percussion || part.instrument_changes.is_empty() {
            continue;
        }
        let mut now = None;
        for (k, &mi) in order.iter().enumerate() {
            let program = part.program_at(mi);
            if now != Some(program) {
                out.push(ProgramEvent { part: pi, channel: chans[pi], at: offsets[k], program });
                now = Some(program);
            }
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PedalEvent {
    pub part: usize,
    pub channel: u8,
    pub at: u32,
    pub down: bool,
}

/// Mark what was written for the `k`-th staff (0-based) of an instrument: `<staff>` in its notes and directions,
/// voice numbers of its own (4 per staff) and the staff number of its clef changes.
fn xml_on_staff(body: &str, k: usize) -> String {
    let staff = format!("<staff>{}</staff>", k + 1);
    let mut s = body.replace("<clef>", &format!("<clef number=\"{}\">", k + 1));
    for v in 1..=MAX_VOICES {
        s = s.replace(&format!("<voice>{v}</voice>"), &format!("<voice>{}</voice>", k * MAX_VOICES + v));
    }
    // insert the staff in every element that starts with `open`, before the first of `before` it holds
    let insert = |s: &str, open: [&str; 2], close: &str, before: &[&str]| {
        let mut out = String::new();
        let mut rest = s;
        while let Some(a) = open.iter().filter_map(|o| rest.find(o)).min() {
            let Some(b) = rest[a..].find(close).map(|b| a + b) else { break };
            let at = before.iter().filter_map(|t| rest[a..b].find(t)).min().map_or(b, |i| a + i);
            out.push_str(&rest[..at]);
            out.push_str(&staff);
            out.push_str(&rest[at..b + close.len()]);
            rest = &rest[b + close.len()..];
        }
        out.push_str(rest);
        out
    };
    let s = insert(&s, ["<note>", "<note "], "</note>", &["<notations", "<lyric"]);
    let mut s = insert(&s, ["<direction>", "<direction "], "</direction>", &["<sound"]);
    for c in [-3i32, -2, -1, 1, 2, 3] {
        let mark = format!("<!--cross{c}-->");
        while let Some(at) = s.find(&mark) {
            s.replace_range(at..at + mark.len(), "");
            // the staff of this note comes after its mark
            if let Some(from) = s[at..].find(&staff).map(|i| at + i) {
                s.replace_range(from..from + staff.len(), &format!("<staff>{}</staff>", k as i32 + 1 + c));
            }
        }
    }
    s
}

/// The staff each voice of a part belongs to, for the voices that also have notes on another staff (cross-staff
/// notation). A voice number that sounds on two staves at once is two voices, as some programs number them.
fn voice_homes(part: roxmltree::Node, by_numbers: bool) -> std::collections::HashMap<String, u32> {
    // (measure, from, to, staff) of the notes of every voice
    let mut notes: std::collections::HashMap<String, Vec<(usize, i64, i64, u32)>> = Default::default();
    for (mi, measure) in part.children().filter(|n| n.has_tag_name("measure")).enumerate() {
        let mut pos = 0i64;
        for el in measure.children().filter(|n| n.is_element()) {
            let dur = num_of(el, "duration").unwrap_or(0) as i64;
            match el.tag_name().name() {
                "note" if !el.children().any(|c| c.has_tag_name("chord") || c.has_tag_name("grace")) => {
                    let staff = num_of(el, "staff").unwrap_or(1).max(1) as u32;
                    notes.entry(text_of(el, "voice").unwrap_or_else(|| "1".into())).or_default().push((mi, pos, pos + dur, staff));
                    pos += dur;
                }
                "forward" => pos += dur,
                "backup" => pos -= dur,
                _ => {}
            }
        }
    }
    notes
        .into_iter()
        .filter_map(|(voice, list)| {
            let twice = list.iter().any(|a| list.iter().any(|b| a.0 == b.0 && a.3 != b.3 && a.1 < b.2 && b.1 < a.2));
            if twice {
                return None;
            }
            // MuseScore and NovaScore number four voices per staff; for others, where most of the voice is
            let home = match voice.parse::<u32>() {
                Ok(v) if by_numbers && v > 0 => (v - 1) / 4 + 1,
                _ => {
                    let mut count: std::collections::BTreeMap<u32, usize> = Default::default();
                    list.iter().for_each(|n| *count.entry(n.3).or_default() += 1);
                    count.into_iter().max_by_key(|&(staff, n)| (n, std::cmp::Reverse(staff)))?.0
                }
            };
            list.iter().any(|n| n.3 != home).then_some((voice, home))
        })
        .collect()
}

/// `<direction>` of a segno, coda, "To Coda" or fine marker.
fn xml_nav_marker(mk: Marker) -> String {
    let (kind, sound) = match mk {
        Marker::Segno => ("<segno/>", "segno=\"segno\""),
        Marker::Coda => ("<coda/>", "coda=\"coda\""),
        Marker::ToCoda => ("<words>To Coda</words>", "tocoda=\"coda\""),
        Marker::Fine => ("<words>Fine</words>", "fine=\"yes\""),
    };
    format!("      <direction placement=\"above\"><direction-type>{kind}</direction-type><sound {sound}/></direction>
")
}

/// Pedal presses and releases, in time order.
pub fn pedals(score: &Score) -> Vec<PedalEvent> {
    let starts = score.measure_starts(score.parts.iter().map(|p| p.measures.len()).max().unwrap_or(0));
    let order = score.playback_order();
    let offsets = play_offsets(score, &order);
    let chans = score.midi_channels();
    let mut out = Vec::new();
    for (pi, part) in score.parts.iter().enumerate() {
        let at = |p: SpPos| starts.get(p.measure).copied().unwrap_or(0) + p.tick;
        let marks: Vec<(u32, bool)> = part.spanners.iter().filter(|s| s.kind == SpannerKind::Pedal).flat_map(|sp| [(at(sp.start), true), (at(sp.end), false)]).collect();
        // every time a measure is played, the presses and releases that fall in it are heard
        for (k, &mi) in order.iter().enumerate() {
            let (ms, me) = (starts[mi], starts[mi] + score.measure_len(mi));
            for &(abs, down) in &marks {
                let inside = if down { abs >= ms && abs < me } else { abs > ms && abs <= me };
                if inside {
                    out.push(PedalEvent { part: pi, channel: chans[pi], at: offsets[k] + (abs - ms), down });
                }
            }
        }
    }
    // a release at the same tick as a press goes first
    out.sort_by_key(|e| (e.at, e.down));
    out
}

/// Pedal events that should be heard: honours mute and solo like `audible_sounds`.
pub fn audible_pedals(score: &Score) -> Vec<PedalEvent> {
    let any_solo = score.parts.iter().any(|p| p.solo);
    pedals(score).into_iter().filter(|e| {
        let p = &score.parts[e.part];
        if any_solo { p.solo } else { !p.muted }
    }).collect()
}

/// Sounds that should be heard: honours mute and solo.
pub fn audible_sounds(score: &Score) -> Vec<Sound> {
    let any_solo = score.parts.iter().any(|p| p.solo);
    sounds(score)
        .into_iter()
        .filter(|s| {
            let p = &score.parts[s.part];
            if any_solo { p.solo } else { !p.muted }
        })
        .collect()
}

// ---------------------------------------------------------------- MIDI

fn vlq(out: &mut Vec<u8>, mut v: u32) {
    let mut buf = [0u8; 5];
    let mut n = 0;
    buf[n] = (v & 0x7f) as u8;
    v >>= 7;
    while v > 0 {
        n += 1;
        buf[n] = ((v & 0x7f) as u8) | 0x80;
        v >>= 7;
    }
    for i in (0..=n).rev() {
        out.push(buf[i]);
    }
}

fn track(data: Vec<u8>) -> Vec<u8> {
    let mut out = b"MTrk".to_vec();
    out.extend((data.len() as u32).to_be_bytes());
    out.extend(data);
    out
}

/// Standard MIDI File, format 1: a conductor track plus one track per part.
pub fn export_midi(score: &Score) -> Vec<u8> {
    let mut out = b"MThd".to_vec();
    out.extend(6u32.to_be_bytes());
    out.extend(1u16.to_be_bytes());
    out.extend(((score.parts.len() + 1) as u16).to_be_bytes());
    out.extend((PPQ as u16).to_be_bytes());

    let mut t0 = Vec::new();
    vlq(&mut t0, 0);
    t0.extend([0xff, 0x03, score.title.len().min(127) as u8]);
    t0.extend(&score.title.as_bytes()[..score.title.len().min(127)]);
    // The conductor track follows the playing order, as the notes do (repeats unfolded).
    let order = score.playback_order();
    let offsets = play_offsets(score, &order);
    // one signature where the real length of the measures changes (pick-up and irregular bars get their own)
    let (mut sigs, mut keys): (Vec<(u32, TimeSig)>, Vec<(u32, i8)>) = (Vec::new(), Vec::new());
    for (&m, &start) in order.iter().zip(&offsets) {
        let (ts, key) = (score.actual_time_at(m), score.key_at(m));
        if sigs.last().map_or(true, |s| s.1 != ts) {
            sigs.push((start, ts));
        }
        if keys.last().map_or(true, |k| k.1 != key) {
            keys.push((start, key));
        }
    }
    // tempo, time and key signatures share the track, in tick order (in that order when they start together)
    let mut metas: Vec<(u32, Vec<u8>)> = score
        .tempo_map()
        .into_iter()
        .map(|(tick, bpm)| {
            let us = 60_000_000 / bpm.max(1);
            (tick, vec![0xff, 0x51, 0x03, (us >> 16) as u8, (us >> 8) as u8, us as u8])
        })
        .collect();
    metas.extend(sigs.into_iter().map(|(tick, ts)| (tick, vec![0xff, 0x58, 0x04, ts.num as u8, ts.den.max(1).ilog2() as u8, 24, 8])));
    metas.extend(keys.into_iter().map(|(tick, f)| (tick, vec![0xff, 0x59, 0x02, f as u8, 0])));
    metas.sort_by_key(|m| m.0);
    let mut last_tick = 0u32;
    for (tick, bytes) in metas {
        vlq(&mut t0, tick - last_tick);
        last_tick = tick;
        t0.extend(bytes);
    }
    vlq(&mut t0, 0);
    t0.extend([0xff, 0x2f, 0x00]);
    out.extend(track(t0));

    let all = sounds(score);
    let bends = crate::guitar::pitch_bends(score);
    let chans = score.midi_channels();
    for (pi, part) in score.parts.iter().enumerate() {
        let ch = chans[pi];
        let mut evs: Vec<(u32, u8, i32)> = Vec::new(); // (tick, order 0=off 1=on, midi)
        for pe in pedals(score).iter().filter(|e| e.part == pi) {
            evs.push((pe.at, 2, if pe.down { 127 } else { 0 }));
        }
        for pe in programs(score).iter().filter(|e| e.part == pi && e.at > 0) {
            evs.push((pe.at, 3, pe.program as i32));
        }
        let wheel: Vec<_> = bends.iter().filter(|e| e.part == pi).collect();
        for e in &wheel {
            // after the notes that end here and before the ones that start
            evs.push((e.at, 0, 1000 + crate::guitar::wheel(e.cents) as i32));
        }
        let mut vels: std::collections::HashMap<(u32, i32), u8> = Default::default();
        for s in all.iter().filter(|s| s.part == pi) {
            evs.push((s.start, 1, s.midi));
            evs.push((s.start + s.ticks, 0, s.midi));
            vels.insert((s.start, s.midi), s.velocity);
        }
        evs.sort();
        let mut d = Vec::new();
        vlq(&mut d, 0);
        let name = part.name.as_bytes();
        d.extend([0xff, 0x03, name.len().min(127) as u8]);
        d.extend(&name[..name.len().min(127)]);
        vlq(&mut d, 0);
        if !part.percussion {
            d.extend([0xc0 | ch, part.program & 0x7f]);
        } else {
            d.extend([0xff, 0x01, 0x00]); // keep the delta-time slot valid
        }
        vlq(&mut d, 0);
        d.extend([0xb0 | ch, 7, part.volume & 0x7f]);
        // pan and effects, only where they are not the usual ones
        for (controller, value, usual) in [(10, part.pan, crate::PAN_CENTRE), (91, part.reverb, 0), (93, part.chorus, 0)] {
            if value != usual {
                vlq(&mut d, 0);
                d.extend([0xb0 | ch, controller, value & 0x7f]);
            }
        }
        if !wheel.is_empty() {
            // how far the wheel reaches (registered parameter 0)
            for (controller, value) in [(101, 0), (100, 0), (6, crate::guitar::BEND_RANGE as u8), (38, 0)] {
                vlq(&mut d, 0);
                d.extend([0xb0 | ch, controller, value]);
            }
        }
        let mut last = 0;
        for (t, on, midi) in evs {
            let vel = vels.get(&(t, midi)).copied().unwrap_or(80) & 0x7f;
            vlq(&mut d, t - last);
            last = t;
            if on == 0 && midi >= 1000 {
                let value = (midi - 1000) as u16;
                d.extend([0xe0 | ch, (value & 0x7f) as u8, (value >> 7) as u8]);
                continue;
            }
            if on == 2 {
                d.extend([0xb0 | ch, 64, midi as u8]); // sustain pedal; `midi` carries the value
                continue;
            }
            if on == 3 {
                d.extend([0xc0 | ch, midi as u8 & 0x7f]); // another instrument
                continue;
            }
            d.extend([if on == 1 { 0x90 } else { 0x80 } | ch, midi.clamp(0, 127) as u8, if on == 1 { vel } else { 0 }]);
        }
        vlq(&mut d, 0);
        d.extend([0xff, 0x2f, 0x00]);
        out.extend(track(d));
    }
    out
}

// ------------------------------------------------------------ MusicXML

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn xml_arpeggio(el: &roxmltree::Node) -> Option<Arpeggio> {
    let a = el.descendants().find(|c| c.has_tag_name("arpeggiate"))?;
    Some(match a.attribute("direction") {
        Some("up") => Arpeggio::Up,
        Some("down") => Arpeggio::Down,
        _ => Arpeggio::Normal,
    })
}

/// Ticks of a MusicXML note type name.
fn xml_type_ticks(name: &str) -> Option<u32> {
    Some(match name {
        "quarter" => 480,
        "eighth" => 240,
        "16th" => 120,
        "32nd" => 60,
        "64th" => 30,
        _ => return None,
    })
}

/// Notations of a fermata and of the breath mark after a note.
fn xml_holds(e: &Event) -> String {
    let fermata = e.fermata.map_or(String::new(), |f| format!("<fermata>{}</fermata>", f.xml_name()));
    let breath = match e.breath {
        Some(Breath::Comma) => "<articulations><breath-mark>comma</breath-mark></articulations>",
        Some(Breath::Caesura) => "<articulations><caesura/></articulations>",
        None => "",
    };
    format!("{fermata}{breath}")
}

fn type_name(base: u32) -> &'static str {
    match base {
        3840 => "breve",
        1920 => "whole",
        960 => "half",
        480 => "quarter",
        240 => "eighth",
        120 => "16th",
        60 => "32nd",
        _ => "64th",
    }
}

fn base_and_dots(ticks: u32) -> (u32, usize) {
    let mut v = PPQ * 8;
    while v >= MIN_TICKS {
        if ticks == v {
            return (v, 0);
        }
        if ticks == v + v / 2 {
            return (v, 1);
        }
        if ticks == v + v / 2 + v / 4 {
            return (v, 2);
        }
        v /= 2;
    }
    (ticks, 0)
}

const STEPS: [&str; 7] = ["C", "D", "E", "F", "G", "A", "B"];

/// Position and colour attributes of a manual adjustment (MusicXML tenths, `relative-y` upwards).
fn xml_adjust(a: Adjust) -> String {
    let mut s = String::new();
    if a.x != 0 {
        let _ = write!(s, " relative-x=\"{}\"", a.x);
    }
    if a.y != 0 {
        let _ = write!(s, " relative-y=\"{}\"", -a.y);
    }
    if let Some(c) = a.hex_color() {
        let _ = write!(s, " color=\"{c}\"");
    }
    if a.size != 0 {
        let _ = write!(s, " font-size=\"{}\"", a.size);
    }
    let word = |on: bool, yes: &'static str| if on { yes } else { "normal" };
    if let Some(b) = a.bold {
        let _ = write!(s, " font-weight=\"{}\"", word(b, "bold"));
    }
    if let Some(i) = a.italic {
        let _ = write!(s, " font-style=\"{}\"", word(i, "italic"));
    }
    s
}

/// The same for one end of a line or slur; the stop carries where the right end went.
fn xml_adjust_end(a: Adjust, start: bool) -> String {
    let mut at = a;
    if !start {
        (at.x, at.y) = (a.x + a.x2, a.y + a.y2);
    }
    xml_adjust(at)
}

/// A hidden or coloured note or rest: marks every `<note>` written for it, from `from` on.
fn xml_note_adjust(x: &mut String, from: usize, a: Adjust) {
    let mut attrs = String::new();
    if a.hidden {
        attrs.push_str(" print-object=\"no\"");
    }
    if let Some(c) = a.hex_color() {
        let _ = write!(attrs, " color=\"{c}\"");
    }
    if attrs.is_empty() {
        return;
    }
    let body = x.split_off(from);
    let mut parts = body.split("<note>");
    x.push_str(parts.next().unwrap_or_default());
    for part in parts {
        // grace notes keep their own looks
        x.push_str("<note");
        if !part.starts_with("<grace") {
            x.push_str(&attrs);
        }
        x.push('>');
        x.push_str(part);
    }
}

/// The position and colour written on an element.
fn adjust_from(el: &roxmltree::Node) -> Adjust {
    let tenths = |name: &str| el.attribute(name).and_then(|v| v.parse::<f64>().ok()).map_or(0, |v| v.round().clamp(-1000.0, 1000.0) as i32);
    Adjust { x: tenths("relative-x"), y: -tenths("relative-y"), color: el.attribute("color").and_then(Adjust::parse_color), ..Adjust::default() }
}

/// The same with the look of a text; what is usual for that kind of text (points, bold, italic) is not a change.
fn text_adjust_from(el: &roxmltree::Node, size: u16, bold: bool, italic: bool) -> Adjust {
    let flag = |name: &str, yes: &str, usual: bool| el.attribute(name).map(|v| v == yes).filter(|&v| v != usual);
    let points = el.attribute("font-size").and_then(|v| v.parse::<f64>().ok()).map_or(0, |v| v.round().clamp(4.0, 96.0) as u16);
    Adjust { size: if points == size { 0 } else { points }, bold: flag("font-weight", "bold", bold), italic: flag("font-style", "italic", italic), ..adjust_from(el) }
}

/// Where each end of a line was moved to, keyed by its staff, kind and start.
type LineAdjusts = std::collections::HashMap<(u32, SpannerKind, usize, u32), Adjust>;

fn line_adjust(map: &mut LineAdjusts, el: &roxmltree::Node, staff: u32, kind: SpannerKind, from: (usize, i64), start: bool) {
    let key = (staff, kind, from.0, from.1.max(0) as u32);
    let mut at = adjust_from(el);
    (at.size, at.bold, at.italic) = (0, None, None);
    if start {
        let bulge = el.attribute("bezier-y").and_then(|v| v.parse::<f64>().ok()).map_or(0, |v| v.round().clamp(-1000.0, 1000.0) as i32);
        let at = Adjust { bulge, ..at };
        if !at.is_default() {
            map.insert(key, at);
        }
    } else if el.attribute("relative-x").is_some() || el.attribute("relative-y").is_some() {
        let a = map.entry(key).or_default();
        (a.x2, a.y2) = (at.x - a.x, at.y - a.y);
    }
}

/// MusicXML direction that starts or stops a hairpin, octave line or pedal.
fn line_direction(kind: SpannerKind, start: bool, n: usize, adjust: Adjust) -> String {
    let at = xml_adjust_end(adjust, start);
    let (placement, inner) = match kind {
        SpannerKind::Crescendo => ("below", format!("<wedge type=\"{}\" number=\"{n}\"{at}/>", if start { "crescendo" } else { "stop" })),
        SpannerKind::Decrescendo => ("below", format!("<wedge type=\"{}\" number=\"{n}\"{at}/>", if start { "diminuendo" } else { "stop" })),
        SpannerKind::Pedal => ("below", format!("<pedal type=\"{}\" line=\"yes\"{at}/>", if start { "start" } else { "stop" })),
        SpannerKind::Ritardando | SpannerKind::Accelerando => {
            let word = if kind == SpannerKind::Ritardando { "rit." } else { "accel." };
            let words = if start { format!("<words font-style=\"italic\">{word}</words></direction-type><direction-type>") } else { String::new() };
            ("above", format!("{words}<dashes type=\"{}\" number=\"{n}\"{at}/>", if start { "start" } else { "stop" }))
        }
        k => {
            let size = if k.octaves().abs() == 2 { 15 } else { 8 };
            // "down": written lower than it sounds (8va); "up": written higher (8vb)
            let dir = if !start { "stop" } else if k.octaves() > 0 { "down" } else { "up" };
            ("above", format!("<octave-shift type=\"{dir}\" size=\"{size}\" number=\"{n}\"{at}/>"))
        }
    };
    format!("      <direction placement=\"{placement}\"><direction-type>{inner}</direction-type></direction>\n")
}

/// MusicXML slur notations and hairpin directions attached to one event.
#[derive(Default, Clone)]
struct XmlMarks {
    slur: String,
    dir: String,
    /// <ornaments> content (trill mark and wavy line)
    orn: String,
}

/// Slurs and hairpins of one voice in one measure as MusicXML snippets, plus the hairpin
/// stops that fall on the closing barline.
fn xml_marks(score: &Score, part: &Part, voice: usize, mi: usize, evs: &[Event]) -> (Vec<XmlMarks>, String) {
    let mut marks = vec![XmlMarks::default(); evs.len()];
    let mut tail = String::new();
    let mlen = score.measure_len(mi);
    for (idx, sp) in part.spanners.iter().enumerate().filter(|(_, s)| s.voice as usize == voice) {
        let Some((a, b)) = crate::mscx_write::snap_spanner(score, part, sp) else { continue };
        let n = idx % 6 + 1;
        if a.measure == mi {
            if let Some(i) = evs.iter().position(|e| e.start == a.tick) {
                match sp.kind {
                    SpannerKind::Slur => {
                        let bulge = if sp.adjust.bulge != 0 { format!(" bezier-y=\"{}\"", sp.adjust.bulge) } else { String::new() };
                        marks[i].slur.push_str(&format!("<slur type=\"start\" number=\"{n}\"{}{bulge}/>", xml_adjust_end(sp.adjust, true)));
                    }
                    SpannerKind::Volta => {} // written as barline endings
                    SpannerKind::Trill => {
                        let single = a.measure == b.measure && evs[i].start + evs[i].ticks == b.tick;
                        marks[i].orn.push_str(&if single { "<trill-mark/>".to_string() } else { format!("<trill-mark/><wavy-line type=\"start\" number=\"{n}\"/>") });
                    }
                    k => marks[i].dir.push_str(&line_direction(k, true, n, sp.adjust)),
                }
            }
        }
        if b.measure == mi {
            match sp.kind {
                SpannerKind::Slur => {
                    if let Some(i) = evs.iter().position(|e| e.start == b.tick) {
                        marks[i].slur.push_str(&format!("<slur type=\"stop\" number=\"{n}\"{}/>", xml_adjust_end(sp.adjust, false)));
                    }
                }
                SpannerKind::Volta => {}
                SpannerKind::Trill => {
                    if let Some(i) = evs.iter().position(|e| e.start + e.ticks == b.tick) {
                        let same = a.measure == mi && evs.iter().position(|e| e.start == a.tick) == Some(i);
                        if !same {
                            marks[i].orn.push_str(&format!("<wavy-line type=\"stop\" number=\"{n}\"/>"));
                        }
                    }
                }
                k if b.tick >= mlen => tail.push_str(&line_direction(k, false, n, sp.adjust)),
                k => {
                    if let Some(i) = evs.iter().position(|e| e.start == b.tick) {
                        marks[i].dir.push_str(&line_direction(k, false, n, sp.adjust));
                    }
                }
            }
        }
    }
    (marks, tail)
}

/// Nombre MusicXML (paso, alteración) de una clase de altura, con sostenidos o bemoles según la tonalidad.
fn xml_step(pc: u8, fifths: i8) -> (&'static str, i8) {
    const SHARP: [(&str, i8); 12] = [("C", 0), ("C", 1), ("D", 0), ("D", 1), ("E", 0), ("F", 0), ("F", 1), ("G", 0), ("G", 1), ("A", 0), ("A", 1), ("B", 0)];
    const FLAT: [(&str, i8); 12] = [("C", 0), ("D", -1), ("D", 0), ("E", -1), ("E", 0), ("F", 0), ("G", -1), ("G", 0), ("A", -1), ("A", 0), ("B", -1), ("B", 0)];
    if fifths >= 0 { SHARP[pc as usize % 12] } else { FLAT[pc as usize % 12] }
}

fn xml_kind(q: Quality) -> &'static str {
    match q {
        Quality::Major => "major",
        Quality::Minor => "minor",
        Quality::Dominant7 => "dominant",
        Quality::Major7 => "major-seventh",
        Quality::Minor7 => "minor-seventh",
        Quality::Dim => "diminished",
        Quality::Dim7 => "diminished-seventh",
    }
}

/// Calidad NovaScore de un `<kind>` de MusicXML (las extensiones —novenas, sextas— se reducen a la base).
fn quality_from_kind(k: &str) -> Option<Quality> {
    Some(match k {
        "major" | "major-sixth" => Quality::Major,
        "minor" | "minor-sixth" => Quality::Minor,
        "dominant" | "dominant-ninth" | "dominant-11th" | "dominant-13th" => Quality::Dominant7,
        "major-seventh" | "major-ninth" | "major-11th" | "major-13th" => Quality::Major7,
        "minor-seventh" | "minor-ninth" | "minor-11th" | "minor-13th" => Quality::Minor7,
        "diminished" | "half-diminished" => Quality::Dim,
        "diminished-seventh" => Quality::Dim7,
        _ => return None,
    })
}

/// «tpc» de `<root-step>`/`<root-alter>` (o los del bajo).
fn xml_tpc(step: &str, alter: i64) -> Option<i32> {
    let mut letters = step.chars();
    match (letters.next(), letters.next()) {
        (Some(c), None) if c.is_ascii_uppercase() => crate::chords::tpc_of(c, alter as i32),
        _ => None,
    }
}

/// Clase de altura de una letra con su alteración.
fn xml_pc(step: &str, alter: i64) -> Option<u8> {
    xml_tpc(step, alter).map(crate::chords::tpc_to_pc)
}

/// `<harmony>` de un acorde; `offset` son ticks tras el inicio del evento donde se escribe.
fn xml_harmony(c: &ChordMark, fifths: i8, offset: u32, diagram: Option<&crate::diagrams::FretDiagram>) -> String {
    let (root, bass) = c.tpcs(fifths);
    let (rs, ra) = crate::chords::tpc_name(root);
    let mut h = String::from("      <harmony><root>");
    let _ = write!(h, "<root-step>{rs}</root-step>");
    if ra != 0 {
        let _ = write!(h, "<root-alter>{ra}</root-alter>");
    }
    let _ = write!(h, "</root><kind text=\"{}\">{}</kind>", c.quality.suffix(), xml_kind(c.quality));
    if c.bass != c.root {
        let (bs, ba) = crate::chords::tpc_name(bass);
        let _ = write!(h, "<bass><bass-step>{bs}</bass-step>");
        if ba != 0 {
            let _ = write!(h, "<bass-alter>{ba}</bass-alter>");
        }
        h.push_str("</bass>");
    }
    if let Some(d) = diagram {
        h.push_str(&d.xml_frame());
    }
    if offset > 0 {
        let _ = write!(h, "<offset>{offset}</offset>");
    }
    h.push_str("</harmony>
");
    h
}

pub fn export_musicxml(score: &Score) -> String {
    let mut x = String::new();
    x.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    x.push_str("<!DOCTYPE score-partwise PUBLIC \"-//Recordare//DTD MusicXML 4.0 Partwise//EN\" \"http://www.musicxml.org/dtds/partwise.dtd\">\n");
    x.push_str("<score-partwise version=\"4.0\">\n");
    let _ = writeln!(x, "  <work><work-title>{}</work-title></work>", esc(&score.title));
    let composer = if score.composer.is_empty() { String::new() } else { format!("<creator type=\"composer\">{}</creator>", esc(&score.composer)) };
    let lyricist = if score.lyricist.is_empty() { String::new() } else { format!("<creator type=\"lyricist\">{}</creator>", esc(&score.lyricist)) };
    let rights = if score.copyright.is_empty() { String::new() } else { format!("<rights>{}</rights>", esc(&score.copyright)) };
    let _ = writeln!(x, "  <identification>{composer}{lyricist}{rights}<encoding><software>NovaScore</software></encoding></identification>");
    if let Some(page) = score.page {
        let _ = writeln!(x, "{}", page.to_xml());
    }
    if !score.subtitle.is_empty() {
        let _ = writeln!(x, "  <credit page=\"1\"><credit-type>subtitle</credit-type><credit-words>{}</credit-words></credit>", esc(&score.subtitle));
    }
    let chans = score.midi_channels();
    x.push_str("  <part-list>\n");
    let instruments = score.instruments();
    for (i, r) in instruments.iter().enumerate() {
        // a family of instruments is a part group around them
        let families = score.groups();
        if let Some((_, f)) = families.iter().find(|(g, _)| g.start == r.start) {
            let _ = writeln!(x, "    <part-group type=\"start\" number=\"1\"><group-symbol>{}</group-symbol><group-barline>{}</group-barline></part-group>", f.kind.xml(), if f.barlines { "yes" } else { "no" });
        }
        let (first, p) = (r.start, &score.parts[r.start]);
        // the first instrument, then those it changes to, as MusicXML numbers them
        let all: Vec<(&str, u8)> = std::iter::once((p.name.as_str(), p.program)).chain(p.instrument_changes.iter().map(|c| (c.name.as_str(), c.program))).collect();
        let n = i + 1;
        let declared: String = all.iter().enumerate().map(|(k, (name, _))| format!("<score-instrument id=\"P{n}-I{}\"><instrument-name>{}</instrument-name></score-instrument>", k + 1, esc(name))).collect();
        // volume as a percentage and pan in degrees, left negative
        let mut mix = String::new();
        if p.volume != 100 {
            mix.push_str(&format!("<volume>{:.4}</volume>", p.volume as f64 * 100.0 / 127.0));
        }
        if p.pan != crate::PAN_CENTRE {
            mix.push_str(&format!("<pan>{:.4}</pan>", (p.pan as f64 - 64.0) * 90.0 / 63.0));
        }
        let midi: String = all.iter().enumerate().map(|(k, (_, program))| format!("<midi-instrument id=\"P{n}-I{}\"><midi-channel>{}</midi-channel><midi-program>{}</midi-program>{mix}</midi-instrument>", k + 1, chans[first] as u32 + 1, *program as u32 + 1)).collect();
        let _ = writeln!(x, "    <score-part id=\"P{n}\"><part-name>{}</part-name>{declared}{midi}</score-part>", esc(&p.name));
        if families.iter().any(|(g, _)| g.end == r.end) {
            x.push_str("    <part-group type=\"stop\" number=\"1\"/>\n");
        }
    }
    x.push_str("  </part-list>\n");

    let mut melismas: std::collections::HashMap<(usize, usize), LyricCovers> = Default::default();
    let mut tab_cache: std::collections::HashMap<(usize, usize), std::collections::HashMap<(usize, u32), Vec<Option<crate::tab::Fret>>>> = Default::default();
    // per staff and measure: what opens the measure, its notes, and what closes it
    let mut written: Vec<Vec<(String, String, String)>> = Vec::new();
    for (pi, part) in score.parts.iter().enumerate() {
        let staves = score.instrument_staves(pi);
        let mut measures_out = Vec::new();
        for (mi, m) in part.measures.iter().enumerate() {
            let mut x = String::new();
            let mlen = score.measure_len(mi);
            // the pick-up bar is number 0 and does not count
            let number = if score.has_pickup() { mi } else { mi + 1 };
            let nominal = score.time_at(mi).measure_ticks();
            let implicit = if mlen < nominal { " implicit=\"yes\"" } else { "" };
            let _ = writeln!(x, "    <measure number=\"{number}\"{implicit}>");
            if mi > 0 {
                if let Some(c) = part.instrument_changes.iter().find(|c| c.measure == mi) {
                    // before the key, which the new instrument reads its own way
                    let (d, ch) = c.transpose.map_or((0, 0), |t| (t.diatonic, t.chromatic));
                    let _ = writeln!(x, "      <attributes><transpose><diatonic>{d}</diatonic><chromatic>{ch}</chromatic></transpose></attributes>");
                    let n = score.instruments().iter().position(|r| r.contains(&pi)).unwrap_or(0) + 1;
                    let k = part.instrument_changes.iter().take_while(|x| x.measure <= mi).count() + 1;
                    let _ = writeln!(x, "      <sound><instrument-change id=\"P{n}-I{k}\"/></sound>");
                    let _ = writeln!(x, "      <direction placement=\"above\"><direction-type><words>{}</words></direction-type></direction>", esc(&c.name));
                }
                let written = |m: usize| part.transpose_at(m).map_or(score.part_key_at(pi, m), |t| t.written_fifths(score.part_key_at(pi, m)));
                if score.part_key_at(pi, mi) != score.part_key_at(pi, mi - 1) || written(mi) != written(mi - 1) {
                    let cf = score.part_key_at(pi, mi);
                    let f = part.transpose_at(mi).map_or(cf, |t| t.written_fifths(cf));
                    let _ = writeln!(x, "      <attributes><key><fifths>{f}</fifths></key></attributes>");
                }
                if let Some(c) = score.time_changes.iter().find(|c| c.measure == mi) {
                    let _ = writeln!(x, "      <attributes><time><beats>{}</beats><beat-type>{}</beat-type></time></attributes>", c.time.num, c.time.den);
                }
            }
            if mi == 0 {
                let (sign, line) = if part.tab_only && part.tuning.is_some() {
                    ("TAB", 5)
                } else {
                    part.clef.xml()
                };
                // A transposing instrument reads its own key and writes <transpose>; pitches below are written ones.
                let own_key = score.part_key_at(pi, 0);
                let fifths = part.transpose.map_or(own_key, |t| t.written_fifths(own_key));
                let transpose_xml = part.transpose.map_or(String::new(), |t| format!("<transpose><diatonic>{}</diatonic><chromatic>{}</chromatic></transpose>", t.diatonic, t.chromatic));
                // open strings, lowest first (line 1 of <staff-tuning>)
                let capo_xml = if part.capo > 0 { format!("<capo>{}</capo>", part.capo) } else { String::new() };
                let tuning_xml = part.tuning.as_ref().map_or_else(|| if part.capo > 0 { format!("<staff-details>{capo_xml}</staff-details>") } else { String::new() }, |tn| {
                    let lines: String = tn
                        .iter()
                        .enumerate()
                        .map(|(i, &m)| {
                            let (st, al) = xml_step(m % 12, 0);
                            format!("<staff-tuning line=\"{}\"><tuning-step>{}</tuning-step>{}<tuning-octave>{}</tuning-octave></staff-tuning>", i + 1, st, if al != 0 { format!("<tuning-alter>{al}</tuning-alter>") } else { String::new() }, m as i32 / 12 - 1)
                        })
                        .collect();
                    format!("<staff-details>{lines}{capo_xml}</staff-details>")
                });
                // an instrument of several staves declares how many there are and the clef of each
                let clefs = if staves.len() > 1 {
                    let list: String = staves
                        .clone()
                        .enumerate()
                        .map(|(k, i)| {
                            let (sign, line) = score.parts[i].clef.xml();
                            format!("<clef number=\"{}\"><sign>{sign}</sign><line>{line}</line></clef>", k + 1)
                        })
                        .collect();
                    format!("<staves>{}</staves>{list}", staves.len())
                } else {
                    format!("<clef><sign>{sign}</sign><line>{line}</line></clef>")
                };
                let _ = writeln!(
                    x,
                    "      <attributes><divisions>{}</divisions><key><fifths>{}</fifths></key><time><beats>{}</beats><beat-type>{}</beat-type></time>{clefs}{}{}</attributes>",
                    PPQ, fifths, score.time.num, score.time.den, tuning_xml, transpose_xml
                );
                if pi == 0 {
                    let _ = writeln!(
                        x,
                        "      <direction placement=\"above\"><direction-type><metronome><beat-unit>quarter</beat-unit><per-minute>{t}</per-minute></metronome></direction-type><sound tempo=\"{t}\"/></direction>",
                        t = score.tempo
                    );
                }
            }
            // Repeat signs and volta brackets travel as barlines.
            let voltas: Vec<(usize, usize, u8)> = part
                .spanners
                .iter()
                .filter(|s| s.kind == SpannerKind::Volta)
                .map(|s| (s.start.measure, if s.end.tick == 0 && s.end.measure > s.start.measure { s.end.measure - 1 } else { s.end.measure }, s.endings))
                .collect();
            let numbers = |mask: u8| (1..=8).filter(|n| mask & (1 << (n - 1)) != 0).map(|n| n.to_string()).collect::<Vec<_>>().join(", ");
            let opening = voltas.iter().find(|v| v.0 == mi);
            if m.start_repeat || opening.is_some() {
                let mut b = String::from("      <barline location=\"left\">");
                if m.start_repeat {
                    b.push_str("<bar-style>heavy-light</bar-style>");
                }
                if let Some(v) = opening {
                    let _ = write!(b, "<ending number=\"{}\" type=\"start\"/>", numbers(v.2));
                }
                if m.start_repeat {
                    b.push_str("<repeat direction=\"forward\"/>");
                }
                b.push_str("</barline>\n");
                x.push_str(&b);
            }
            if pi == 0 {
                for mk in m.markers.iter().filter(|k| matches!(k, Marker::Segno | Marker::Coda)) {
                    x.push_str(&xml_nav_marker(*mk));
                }
            }
            let body_from = x.len();
            for v in 0..m.voice_count() {
            let Some(evs) = m.voice(v) else { continue };
            if v > 0 {
                let _ = writeln!(x, "      <backup><duration>{mlen}</duration></backup>");
            }
            let prev_last = if mi > 0 { part.measures[mi - 1].voice(v).and_then(|e| e.last()) } else { None };
            let next_first = part.measures.get(mi + 1).and_then(|n| n.voice(v)).and_then(|e| e.first());
            let (xm, xm_tail) = xml_marks(score, part, v, mi, evs);
            let mel = melismas.entry((pi, v)).or_insert_with(|| score.lyric_covers(pi, v));
            let tabs = tab_cache.entry((pi, v)).or_insert_with(|| score.tab_positions(pi, v));
            for (ei, e) in evs.iter().enumerate() {
                // a clef change goes in the voice that has an event starting there (else in the first one)
                for c in part.clef_changes.iter().filter(|c| !part.percussion && c.measure == mi && e.start <= c.tick && c.tick < e.start + e.ticks) {
                    let starts = |w: usize| m.voice(w).map_or(false, |l| l.iter().any(|x| x.start == c.tick));
                    if (0..m.voice_count()).find(|&w| starts(w)).unwrap_or(0) == v {
                        let (sign, line) = c.clef.xml();
                        let _ = writeln!(x, "      <attributes><clef><sign>{sign}</sign><line>{line}</line></clef></attributes>");
                    }
                }
                if pi == 0 && v == 0 {
                    for c in score.tempo_changes.iter().filter(|c| c.measure == mi && e.start <= c.tick && c.tick < e.start + e.ticks) {
                        x.push_str(&xml_tempo(c, c.tick - e.start));
                    }
                    for c in score.swing.iter().filter(|c| c.measure == mi && e.start <= c.tick && c.tick < e.start + e.ticks) {
                        x.push_str(&xml_swing(c, c.tick - e.start));
                    }
                    // el acorde se escribe antes del evento que suena en su tick, con desplazamiento si cae a mitad
                    // MusicXML holds what is written, the symbols too
                    let fifths = part.transpose_at(mi).map_or(score.key_at(mi), |t| t.written_fifths(score.key_at(mi)));
                    let (semitones, steps) = score.chord_shift(pi, mi);
                    for c in score.chords.iter().filter(|c| c.measure == mi && e.start <= c.tick && c.tick < e.start + e.ticks) {
                        x.push_str(&xml_harmony(&c.moved(-semitones, -steps), fifths, c.tick - e.start, score.diagram_at(mi, c.tick)));
                    }
                }
                if v == 0 && ei == 0 && mi > 0 {
                    if let Some(b) = part.measures[mi - 1].layout_break {
                        let _ = writeln!(x, "      <print {}=\"yes\"/>", if b == LayoutBreak::Page { "new-page" } else { "new-system" });
                    }
                }
                if pi == 0 && v == 0 && ei == 0 {
                    if let (0, Some(n)) = (mi, score.numbering) {
                        let _ = writeln!(x, "      <print><measure-numbering>{}</measure-numbering></print>", match n { Numbering::System => "system", Numbering::Hidden => "none", _ => "measure" });
                    }
                    if let Some(r) = &part.measures[mi].rehearsal {
                        let _ = writeln!(x, "      <direction placement=\"above\"><direction-type><rehearsal{}>{}</rehearsal></direction-type></direction>", xml_adjust(part.measures[mi].rehearsal_adjust), esc(r));
                    }
                }
                x.push_str(&xm[ei].dir);
                if let Some(t) = &e.system_text {
                    let _ = writeln!(x, "      <direction placement=\"above\" system=\"only-top\"><direction-type><words{}{}>{}</words></direction-type></direction>", if e.adjust_of(Target::System).bold.is_none() { " font-weight=\"bold\"" } else { "" }, xml_adjust(e.adjust_of(Target::System)), esc(t));
                }
                if let Some(t) = &e.expression {
                    let _ = writeln!(x, "      <direction placement=\"below\"><direction-type><words{}{}>{}</words></direction-type></direction>", if e.adjust_of(Target::Expression).italic.is_none() { " font-style=\"italic\"" } else { "" }, xml_adjust(e.adjust_of(Target::Expression)), esc(t));
                }
                if let Some(t) = &e.text {
                    let _ = writeln!(x, "      <direction placement=\"above\"><direction-type><words{}>{}</words></direction-type></direction>", xml_adjust(e.adjust_of(Target::Text)), esc(t));
                }
                if let Some(d) = e.dynamic {
                    let _ = writeln!(x, "      <direction placement=\"below\"><direction-type><dynamics{}><{}/></dynamics></direction-type></direction>", xml_adjust(e.adjust_of(Target::Dynamic)), d.name());
                }
                let notes_from = x.len();
                let prev = if ei > 0 { evs.get(ei - 1) } else { prev_last };
                let next = evs.get(ei + 1).or(next_first);
                // Tuplet markup: <time-modification> plus start/stop notations on the group edges.
                let (tmod, tnot) = match e.tuplet {
                    Some(tp) => {
                        let last = evs.get(ei + 1).map_or(true, |n| n.tuplet != Some(tp));
                        (
                            format!("<time-modification><actual-notes>{}</actual-notes><normal-notes>{}</normal-notes></time-modification>", tp.actual, tp.normal),
                            format!("{}{}", if e.start == tp.start { "<tuplet type=\"start\"/>" } else { "" }, if last { "<tuplet type=\"stop\"/>" } else { "" }),
                        )
                    }
                    None => (String::new(), String::new()),
                };
                match &e.content {
                    Content::Rest => {
                        let full = e.start == 0 && e.ticks == mlen;
                        let (base, dot) = base_and_dots(e.notated_ticks());
                        let tnot = format!("{tnot}{}", xml_holds(e));
                        if full {
                            let marks = if tnot.is_empty() { String::new() } else { format!("<notations>{tnot}</notations>") };
                            let _ = writeln!(x, "      <note><rest measure=\"yes\"/><duration>{}</duration><voice>{}</voice>{marks}</note>", e.ticks, v + 1);
                        } else {
                            let _ = writeln!(
                                x,
                                "      <note><rest/><duration>{}</duration><voice>{}</voice><type>{}</type>{}{}{}</note>",
                                e.ticks, v + 1, type_name(base), "<dot/>".repeat(dot), tmod,
                                if tnot.is_empty() { String::new() } else { format!("<notations>{tnot}</notations>") }
                            );
                        }
                    }
                    Content::Note { pitches, tie } => {
                        // the two notes of a tremolo are written with twice their length
                        let starts_pair = evs.get(ei + 1).and_then(|n| crate::effects::pair(e, n));
                        let ends_pair = (ei > 0).then(|| crate::effects::pair(&evs[ei - 1], e)).flatten();
                        let in_pair = starts_pair.is_some() || ends_pair.is_some();
                        let (base, dot) = base_and_dots(if in_pair { 2 * e.ticks } else { e.notated_ticks() });
                        let tmod = if in_pair { "<time-modification><actual-notes>2</actual-notes><normal-notes>1</normal-notes></time-modification>".to_string() } else { tmod.clone() };
                        let tremolo = match (starts_pair, ends_pair, e.tremolo) {
                            (Some(n), _, _) => format!("<tremolo type=\"start\">{n}</tremolo>"),
                            (_, Some(n), _) => format!("<tremolo type=\"stop\">{n}</tremolo>"),
                            (_, _, Some(Tremolo::Single(n))) => format!("<tremolo type=\"single\">{n}</tremolo>"),
                            _ => String::new(),
                        };
                        let gliss_kind = |g: Gliss| if g == Gliss::Wavy { "wavy" } else { "solid" };
                        let is_note = |x: Option<&Event>| matches!(x.map(|x| &x.content), Some(Content::Note { .. }));
                        let mut gliss = String::new();
                        if let Some(g) = prev.and_then(|p| p.gliss).filter(|_| is_note(prev)) {
                            let _ = write!(gliss, "<glissando type=\"stop\" number=\"1\" line-type=\"{}\"/>", gliss_kind(g));
                        }
                        if let Some(g) = e.gliss.filter(|_| is_note(next)) {
                            let _ = write!(gliss, "<glissando type=\"start\" number=\"1\" line-type=\"{}\"/>", gliss_kind(g));
                        }
                        let roll = e.arpeggio.filter(|_| pitches.len() > 1).map_or("", |a| a.xml());
                        let stem = e.stem.map_or(String::new(), |d| format!("<stem>{}</stem>", d.name()));
                        // beams are written only where the player changed them
                        let beam = if evs.iter().any(|x| x.beam.is_some()) {
                            let time = score.time_at(mi);
                            let span = beam_span(time.num as u32, time.den as u32);
                            let offset = if mi == 0 { (time.num as u32 * 1920 / time.den as u32).saturating_sub(mlen) } else { 0 };
                            let joined = joins(evs, span, offset, true);
                            let after = joined.get(ei + 1) == Some(&true);
                            match (joined[ei], after) {
                                (false, true) => "<beam number=\"1\">begin</beam>",
                                (true, true) => "<beam number=\"1\">continue</beam>",
                                (true, false) => "<beam number=\"1\">end</beam>",
                                _ if e.notated_ticks() < 480 => "<beam number=\"1\">none</beam>",
                                _ => "",
                            }
                        } else {
                            ""
                        };
                        for g in &e.grace {
                            for (k, p) in g.pitches.iter().enumerate() {
                                let p = &part.transpose_at(mi).map_or(*p, |t| t.to_written(*p));
                                let slash = if g.slash { " slash=\"yes\"" } else { "" };
                                let chord = if k > 0 { "<chord/>" } else { "" };
                                let alter = if p.alter != 0 { format!("<alter>{}</alter>", p.alter) } else { String::new() };
                                let slur = if k == 0 && g.slur { "<notations><slur type=\"start\" number=\"7\"/></notations>" } else { "" };
                                let _ = writeln!(x, "      <note><grace{slash}/>{chord}<pitch><step>{}</step>{alter}<octave>{}</octave></pitch><voice>{}</voice><type>{}</type>{slur}</note>", STEPS[p.step as usize % 7], p.octave, v + 1, type_name(g.ticks));
                            }
                        }
                        if let Some(levels) = e.figures.as_deref().and_then(crate::figured::parse) {
                            let _ = writeln!(x, "      {}", crate::figured::xml(&levels, e.ticks, 480));
                        }
                        let grace_end = if e.grace.iter().any(|g| g.slur) { "<slur type=\"stop\" number=\"7\"/>" } else { "" };
                        for (k, p) in pitches.iter().enumerate() {
                            // ties compare sounding pitches (the events store those), the file gets the written one
                            let snd = p.midi();
                            let p = &part.transpose_at(mi).map_or(*p, |t| t.to_written(*p));
                            let tie_stop = matches!(prev.map(|v| &v.content), Some(Content::Note { pitches: pp, tie: true }) if pp.iter().any(|q| q.midi() == snd));
                            let tie_start = *tie && matches!(next.map(|v| &v.content), Some(Content::Note { pitches: np, .. }) if np.iter().any(|q| q.midi() == snd));
                            let mut s = String::from("      <note>");
                            if k > 0 {
                                s.push_str("<chord/>");
                            }
                            let _ = write!(s, "<pitch><step>{}</step>", STEPS[p.step as usize % 7]);
                            if p.alter != 0 {
                                let _ = write!(s, "<alter>{}</alter>", p.alter);
                            }
                            let _ = write!(s, "<octave>{}</octave></pitch><duration>{}</duration>", p.octave, e.ticks);
                            if tie_stop {
                                s.push_str("<tie type=\"stop\"/>");
                            }
                            if tie_start {
                                s.push_str("<tie type=\"start\"/>");
                            }
                            // a stopped string has a cross for a head, a harmonic a diamond
                            let head = match (part.tuning.is_some() && !part.percussion, e.guitar.dead, e.guitar.harmonic) {
                                (true, true, _) => "<notehead>x</notehead>",
                                (true, false, true) => "<notehead>diamond</notehead>",
                                _ => "",
                            };
                            let _ = write!(s, "<voice>{}</voice><type>{}</type>{}{}{stem}{head}{}", v + 1, type_name(base), "<dot/>".repeat(dot), tmod, if k == 0 { beam } else { "" });
                            let artics: String = if k == 0 && e.articulations.iter().any(|a| !a.is_ornament()) {
                                let inner: String = e
                                    .articulations
                                    .iter()
                                    .filter(|a| !a.is_ornament())
                                    .map(|a| match a {
                                        Artic::Marcato => "<strong-accent/>".to_string(),
                                        Artic::Portato => "<detached-legato/>".to_string(),
                                        other => format!("<{}/>", other.name()),
                                    })
                                    .collect();
                                format!("<articulations>{inner}</articulations>")
                            } else {
                                String::new()
                            };
                            let signs: String = e
                                .articulations
                                .iter()
                                .map(|a| match a {
                                    Artic::Mordent => "<mordent/>",
                                    Artic::ShortTrill => "<inverted-mordent/>",
                                    Artic::Turn => "<turn/>",
                                    Artic::InvertedTurn => "<inverted-turn/>",
                                    _ => "",
                                })
                                .collect();
                            let orn = if k == 0 && (!xm[ei].orn.is_empty() || !signs.is_empty() || !tremolo.is_empty()) { format!("<ornaments>{}{signs}{tremolo}</ornaments>", xm[ei].orn) } else { String::new() };
                            let tup = if k == 0 { format!("{tnot}{}{grace_end}{orn}{artics}{}", xm[ei].slur, xml_holds(e)) } else { String::new() };
                            // tablature: string and fret of this note
                            let finger = e.fingers.get(k).filter(|f| !f.is_empty() && !tabs.contains_key(&(mi, e.start)));
                            let mut tin = tabs.get(&(mi, e.start)).and_then(|v| v.get(k).copied().flatten()).map_or(String::new(), |f| format!("<string>{}</string><fret>{}</fret>", f.string, f.fret));
                            if let Some(f) = finger {
                                let _ = write!(tin, "<fingering>{}</fingering>", esc(f));
                            }
                            if k == 0 {
                                tin.push_str(&xml_tech(e, prev, next));
                            }
                            let tech = if tin.is_empty() { String::new() } else { format!("<technical>{tin}</technical>") };
                            let tup = format!("{tup}{tech}{}{roll}", if k == 0 { gliss.as_str() } else { "" });
                            if tie_stop || tie_start || !tup.is_empty() {
                                s.push_str("<notations>");
                                if tie_stop {
                                    s.push_str("<tied type=\"stop\"/>");
                                }
                                if tie_start {
                                    s.push_str("<tied type=\"start\"/>");
                                }
                                s.push_str(&tup);
                                s.push_str("</notations>");
                            }
                            if k == 0 {
                                for l in &e.lyrics {
                                    let syl = match l.syllabic {
                                        Syllabic::Single => "single",
                                        Syllabic::Begin => "begin",
                                        Syllabic::Middle => "middle",
                                        Syllabic::End => "end",
                                    };
                                    let origin_ext = if mel.origins.contains(&(mi, e.start, l.verse)) { "<extend type=\"start\"/>" } else { "" };
                                    let _ = write!(s, "<lyric number=\"{}\"><syllabic>{syl}</syllabic><text>{}</text>{origin_ext}</lyric>", l.verse as u32 + 1, esc(&l.text));
                                }
                                // Notes under a melisma line carry only the extender.
                                for &(verse, last) in mel.covered.get(&(mi, e.start)).into_iter().flatten() {
                                    let _ = write!(s, "<lyric number=\"{}\"><extend type=\"{}\"/></lyric>", verse as u32 + 1, if last { "stop" } else { "continue" });
                                }
                            }
                            // another staff than the one of its voice: marked here, resolved where the staves are numbered
                            if score.cross_target(pi, e.cross).is_some() {
                                let _ = write!(s, "<!--cross{}-->", e.cross);
                            }
                            s.push_str("</note>");
                            x.push_str(&s);
                            x.push('\n');
                        }
                    }
                }
                xml_note_adjust(&mut x, notes_from, e.adjust_of(Target::Note));
            }
            x.push_str(&xm_tail);
            }
            let body_to = x.len();
            if pi == 0 {
                for mk in m.markers.iter().filter(|k| matches!(k, Marker::ToCoda | Marker::Fine)) {
                    x.push_str(&xml_nav_marker(*mk));
                }
                if let Some(j) = m.jump {
                    let sound = if j.to_segno() { "dalsegno=\"segno\"" } else { "dacapo=\"yes\"" };
                    let _ = writeln!(x, "      <direction placement=\"above\"><direction-type><words>{}</words></direction-type><sound {sound}/></direction>", j.text());
                }
            }
            let closing = voltas.iter().find(|v| v.1 == mi);
            let special = score.barline_at(mi);
            if m.end_repeat > 0 || closing.is_some() || special.is_some() {
                let mut b = String::from("      <barline location=\"right\">");
                if m.end_repeat > 0 {
                    b.push_str("<bar-style>light-heavy</bar-style>");
                } else if let Some(k) = special {
                    let _ = write!(b, "<bar-style>{}</bar-style>", k.xml_style());
                }
                if let Some(v) = closing {
                    let _ = write!(b, "<ending number=\"{}\" type=\"{}\"/>", numbers(v.2), if m.end_repeat > 0 { "stop" } else { "discontinue" });
                }
                if m.end_repeat > 0 {
                    if m.end_repeat > 2 {
                        let _ = write!(b, "<repeat direction=\"backward\" times=\"{}\"/>", m.end_repeat);
                    } else {
                        b.push_str("<repeat direction=\"backward\"/>");
                    }
                }
                b.push_str("</barline>\n");
                x.push_str(&b);
            }
            x.push_str("    </measure>\n");
            let mut body = x[body_from..body_to].to_string();
            // with several instruments in the part, every note says which one plays it
            if !part.instrument_changes.is_empty() {
                let n = score.instruments().iter().position(|r| r.contains(&pi)).unwrap_or(0) + 1;
                let k = part.instrument_changes.iter().take_while(|c| c.measure <= mi).count() + 1;
                let id = format!("<instrument id=\"P{n}-I{k}\"/><voice>");
                body = body.split_inclusive('\n').map(|line| if line.trim_start().starts_with("<note") { line.replacen("<voice>", &id, 1) } else { line.to_string() }).collect();
            }
            measures_out.push((x[..body_from].to_string(), body, x[body_to..].to_string()));
        }
        written.push(measures_out);
    }
    for (i, staves) in instruments.iter().enumerate() {
        let _ = writeln!(x, "  <part id=\"P{}\">", i + 1);
        let first = staves.start;
        for (mi, (head, _, foot)) in written[first].iter().enumerate() {
            x.push_str(head);
            for (k, pi) in staves.clone().enumerate() {
                let Some((_, body, _)) = written[pi].get(mi) else { continue };
                if k > 0 {
                    let _ = writeln!(x, "      <backup><duration>{}</duration></backup>", score.measure_len(mi));
                }
                if staves.len() > 1 {
                    x.push_str(&xml_on_staff(body, k));
                } else {
                    x.push_str(body);
                }
            }
            x.push_str(foot);
        }
        x.push_str("  </part>\n");
    }
    x.push_str("</score-partwise>\n");
    x
}

// ----------------------------------------------------- MusicXML import

#[derive(Debug)]
pub struct ImportReport {
    pub score: Score,
    pub warnings: Vec<String>,
}

fn text_of(n: roxmltree::Node, tag: &str) -> Option<String> {
    n.children().find(|c| c.has_tag_name(tag)).and_then(|c| c.text()).map(|t| t.trim().to_string())
}

fn num_of(n: roxmltree::Node, tag: &str) -> Option<i64> {
    text_of(n, tag).and_then(|t| t.parse::<f64>().ok()).map(|f| f.round() as i64)
}

/// Furthest tick the notes of a `<measure>` reach (`divisions` is the value in force when it starts).
fn measure_reach(meas: roxmltree::Node, mut divisions: f64) -> i64 {
    let (mut pos, mut max) = (0i64, 0i64);
    for el in meas.children().filter(|n| n.is_element()) {
        if let Some(d) = num_of(el, "divisions") {
            divisions = d.max(1) as f64;
        }
        let dur = (num_of(el, "duration").unwrap_or(0) as f64 * PPQ as f64 / divisions).round() as i64;
        match el.tag_name().name() {
            "note" if !el.children().any(|c| c.has_tag_name("chord") || c.has_tag_name("grace")) => pos += dur,
            "forward" => pos += dur,
            "backup" => pos -= dur,
            _ => {}
        }
        max = max.max(pos);
    }
    max
}

/// A change of swing `offset` ticks after the current position.
fn xml_swing(c: &crate::swing::Swing, offset: u32) -> String {
    let swing = if c.unit == 0 {
        "<straight/>".to_string()
    } else {
        format!("<first>{}</first><second>{}</second><swing-type>{}</swing-type>", c.ratio, 100 - c.ratio, crate::swing::unit_name(c.unit))
    };
    let off = if offset > 0 { format!("<offset>{offset}</offset>") } else { String::new() };
    format!("      <sound><swing>{swing}</swing>{off}</sound>\n")
}

/// The swing a `<swing>` element asks for.
fn swing_from(el: roxmltree::Node) -> (u32, u8) {
    let value = |tag: &str| num_of(el, tag).filter(|&v| v > 0);
    match (value("first"), value("second")) {
        (Some(a), Some(b)) => {
            let unit = crate::swing::unit_of(text_of(el, "swing-type").as_deref().unwrap_or("eighth"));
            (unit, (100 * a / (a + b)).clamp(50, 75) as u8)
        }
        _ => (0, 60),
    }
}

/// A tempo change `offset` ticks after the current position (a silent one is only a `<sound>`).
fn xml_tempo(c: &TempoChange, offset: u32) -> String {
    let off = if offset > 0 { format!("<offset>{offset}</offset>") } else { String::new() };
    if c.hidden {
        format!("      <sound tempo=\"{}\">{off}</sound>\n", c.bpm)
    } else {
        format!("      <direction placement=\"above\"><direction-type><metronome><beat-unit>quarter</beat-unit><per-minute>{t}</per-minute></metronome></direction-type>{off}<sound tempo=\"{t}\"/></direction>\n", t = c.bpm)
    }
}

fn child_named<'a>(n: roxmltree::Node<'a, 'a>, tag: &str) -> Option<roxmltree::Node<'a, 'a>> {
    n.children().find(|c| c.has_tag_name(tag))
}

fn snap(ticks: u32) -> u32 {
    let mut best = MIN_TICKS;
    let mut bd = u32::MAX;
    let mut v = PPQ * 8;
    while v >= MIN_TICKS {
        // dotted values need their dots to fall on the grid
        for c in [Some(v), (v / 2 >= MIN_TICKS).then(|| v + v / 2), (v / 4 >= MIN_TICKS).then(|| v + v / 2 + v / 4)].into_iter().flatten() {
            let d = c.abs_diff(ticks);
            if d < bd {
                bd = d;
                best = c;
            }
        }
        v /= 2;
    }
    best
}

/// Lyric syllables of a MusicXML `<note>`, and its melisma marks `(verse, "start"|"continue"|"stop")`.
fn xml_lyrics(el: &roxmltree::Node) -> (Vec<Lyric>, Vec<(u8, String)>) {
    let mut out: Vec<Lyric> = Vec::new();
    let mut exts: Vec<(u8, String)> = Vec::new();
    for (i, l) in el.children().filter(|c| c.has_tag_name("lyric")).enumerate() {
        let verse = l
            .attribute("number")
            .and_then(|n| n.trim_start_matches(|c: char| !c.is_ascii_digit()).parse::<u32>().ok())
            .map(|n| n.saturating_sub(1))
            .unwrap_or(i as u32)
            .min(255) as u8;
        if let Some(x) = l.children().find(|c| c.has_tag_name("extend")) {
            exts.push((verse, x.attribute("type").unwrap_or("start").to_string()));
        }
        let text: Vec<String> = l.children().filter(|c| c.has_tag_name("text")).map(|c| c.text().unwrap_or("").to_string()).collect();
        let text = text.join(" ").trim().to_string();
        if text.is_empty() || out.iter().any(|x| x.verse == verse) {
            continue;
        }
        let syllabic = match l.children().find(|c| c.has_tag_name("syllabic")).and_then(|c| c.text()).map(str::trim) {
            Some("begin") => Syllabic::Begin,
            Some("middle") => Syllabic::Middle,
            Some("end") => Syllabic::End,
            _ => Syllabic::Single,
        };
        out.push(Lyric { verse, text, syllabic, extend_to: None });
    }
    (out, exts)
}

/// Pitch of a MusicXML `<note>` as written in the file (no transposition applied).
/// Highest sounding pitch of a note event.
fn top_midi(e: &Event) -> Option<i32> {
    match &e.content {
        Content::Note { pitches, .. } => pitches.iter().map(|p| p.midi()).max(),
        Content::Rest => None,
    }
}

/// `<technical>` contents for the guitar techniques of a note: its own start (towards `next`) and the stop of the
/// link that started on `prev`.
fn xml_tech(e: &Event, prev: Option<&Event>, next: Option<&Event>) -> String {
    let mut out = String::new();
    if let (Some(pt), Some(pm), Some(me)) = (prev.and_then(|p| p.tech), prev.and_then(top_midi), top_midi(e)) {
        match pt {
            Tech::Hammer => out.push_str(&format!("<{} type=\"stop\" number=\"1\"/>", if me >= pm { "hammer-on" } else { "pull-off" })),
            Tech::Slide => out.push_str("<slide type=\"stop\" number=\"1\"/>"),
            Tech::Bend(_) => {}
        }
    }
    match e.tech {
        Some(Tech::Hammer) => {
            if let (Some(me), Some(nm)) = (top_midi(e), next.and_then(top_midi)) {
                if nm >= me {
                    out.push_str("<hammer-on type=\"start\" number=\"1\">H</hammer-on>");
                } else {
                    out.push_str("<pull-off type=\"start\" number=\"1\">P</pull-off>");
                }
            }
        }
        Some(Tech::Slide) => {
            if next.and_then(top_midi).is_some() {
                out.push_str("<slide type=\"start\" number=\"1\" line-type=\"solid\"/>");
            }
        }
        Some(Tech::Bend(n)) => {
            use crate::guitar::BendShape;
            let up = |extra: &str| format!("<bend><bend-alter>{n}</bend-alter>{extra}</bend>");
            let down = format!("<bend><bend-alter>-{n}</bend-alter><release/></bend>");
            match e.guitar.bend {
                BendShape::Bend => out.push_str(&up("")),
                BendShape::Release => out.push_str(&(up("") + &down)),
                BendShape::PreBend => out.push_str(&up("<pre-bend/>")),
                BendShape::PreBendRelease => out.push_str(&(up("<pre-bend/>") + &down)),
            }
        }
        None => {}
    }
    if e.guitar.harmonic {
        out.push_str("<harmonic><natural/></harmonic>");
    }
    for (on, name) in [(e.guitar.vibrato, "vibrato"), (e.guitar.palm_mute, "palm mute"), (e.guitar.let_ring, "let ring")] {
        if on {
            out.push_str(&format!("<other-technical>{name}</other-technical>"));
        }
    }
    out
}

/// What a guitarist does to a `<note>` besides its `Tech`.
fn xml_guitar_of(el: &roxmltree::Node) -> crate::guitar::GuitarFx {
    use crate::guitar::BendShape;
    let mut fx = crate::guitar::GuitarFx::default();
    fx.dead = el.children().any(|c| c.has_tag_name("notehead") && c.text().map(str::trim) == Some("x"));
    let Some(t) = el.descendants().find(|c| c.has_tag_name("technical")) else { return fx };
    let (mut pre, mut release) = (false, false);
    for c in t.children().filter(|c| c.is_element()) {
        match c.tag_name().name() {
            "bend" => {
                pre |= c.children().any(|x| x.has_tag_name("pre-bend"));
                release |= c.children().any(|x| x.has_tag_name("release"));
            }
            "harmonic" => fx.harmonic = !c.children().any(|x| x.has_tag_name("artificial")),
            "other-technical" => match c.text().map(str::trim) {
                Some("vibrato") => fx.vibrato = true,
                Some("palm mute") => fx.palm_mute = true,
                Some("let ring") => fx.let_ring = true,
                _ => {}
            },
            _ => {}
        }
    }
    fx.bend = match (pre, release) {
        (false, false) => BendShape::Bend,
        (false, true) => BendShape::Release,
        (true, false) => BendShape::PreBend,
        (true, true) => BendShape::PreBendRelease,
    };
    fx
}

/// Guitar technique that starts at a `<note>` (hammer-on, pull-off, slide or bend).
/// Fingerings of a note, in the order of its sorted pitches (empty when there are none).
/// The fingering written on a MusicXML note ("" when there is none).
fn xml_finger(el: &roxmltree::Node) -> String {
    el.descendants().find(|c| c.has_tag_name("fingering")).and_then(|c| c.text()).map(|s| s.trim().to_string()).unwrap_or_default()
}

fn raw_fingers(r: &Raw) -> Vec<String> {
    if r.rest || r.fingers.iter().all(|f| f.is_empty()) {
        return Vec::new();
    }
    let mut pairs: Vec<(Pitch, String)> = r.pitches.iter().enumerate().map(|(i, p)| (*p, r.fingers.get(i).cloned().unwrap_or_default())).collect();
    pairs.sort_by_key(|(p, _)| (p.midi(), p.step));
    pairs.dedup_by_key(|(p, _)| p.midi());
    pairs.into_iter().map(|(_, f)| f).collect()
}

fn xml_tech_of(el: &roxmltree::Node) -> Option<Tech> {
    let t = el.descendants().find(|c| c.has_tag_name("technical"))?;
    for c in t.children().filter(|c| c.is_element()) {
        let starts = c.attribute("type") == Some("start");
        match c.tag_name().name() {
            "hammer-on" | "pull-off" if starts => return Some(Tech::Hammer),
            "slide" if starts => return Some(Tech::Slide),
            "bend" => {
                let alter = c.children().find(|x| x.has_tag_name("bend-alter")).and_then(|x| x.text()).and_then(|x| x.trim().parse::<f64>().ok()).unwrap_or(2.0);
                if alter > 0.0 {
                    return Some(Tech::Bend(alter.round().clamp(1.0, 4.0) as u8));
                }
            }
            _ => {}
        }
    }
    None
}

fn xml_note_pitch(el: &roxmltree::Node) -> Option<Pitch> {
    let p = el.children().find(|c| c.has_tag_name("pitch"))?;
    let step = STEPS.iter().position(|s| Some(*s) == text_of(p, "step").as_deref())? as u8;
    let alter = num_of(p, "alter").unwrap_or(0).clamp(-2, 2) as i8;
    Some(Pitch { step, alter, octave: num_of(p, "octave")? as i8 })
}

pub(crate) struct Raw {
    pub adjust: Vec<crate::adjust::Adjusted>,
    pub system_text: Option<String>,
    pub expression: Option<String>,
    pub stem: Option<StemDir>,
    pub beam: Option<BeamMode>,
    /// `<beam>` of a note of a file written by NovaScore.
    pub file_beam: Option<String>,
    pub arpeggio: Option<Arpeggio>,
    pub tremolo: Option<Tremolo>,
    pub gliss: Option<Gliss>,
    pub cross: i8,
    pub grace: Vec<Grace>,
    pub fermata: Option<Fermata>,
    pub breath: Option<Breath>,
    pub start: u32,
    pub ticks: u32,
    pub pitches: Vec<Pitch>,
    pub rest: bool,
    pub tie: bool,
    /// (actual, normal, group start tick) when the note belongs to a tuplet.
    pub tup: Option<(u8, u8, u32)>,
    pub extras: Vec<Extra>,
    pub dynamic: Option<Dynamic>,
    pub articulations: Vec<Artic>,
    pub lyrics: Vec<Lyric>,
    pub text: Option<String>,
    pub strings: Vec<u8>,
    /// Fingering of each of `pitches` (same order).
    pub fingers: Vec<String>,
    pub figures: Option<String>,
    pub tech: Option<Tech>,
    pub guitar: crate::guitar::GuitarFx,
}

/// Turn raw per-voice events of one staff into measures: durations are snapped to standard
/// values (tuplet events keep their exact length), voices are separated and gaps filled with rests.
pub(crate) fn build_measures(voices: &[Vec<Vec<Raw>>], max_measures: usize, lens: &[u32]) -> Vec<Measure> {
        let mut out = Vec::new();
        for mi in 0..max_measures {
          let mlen = lens.get(mi).or(lens.last()).copied().unwrap_or(1920);
          let mut built: Vec<Vec<Event>> = Vec::new();
          for vmeasures in voices {
            let raws = vmeasures.get(mi);
            let mut events: Vec<Event> = Vec::new();
            let mut pos = 0u32;
            if let Some(raws) = raws {
                let mut sorted: Vec<&Raw> = raws.iter().collect();
                sorted.sort_by_key(|r| r.start);
                for r in sorted {
                    if r.ticks == 0 || r.start < pos || r.start >= mlen {
                        continue;
                    }
                    // Tuplet notes keep their exact length when the written value is a standard one.
                    let tuplet = r.tup.filter(|&(a, n, _)| tuplet_notated(r.ticks, a, n).map_or(false, valid_duration) && r.start + r.ticks <= mlen);
                    if let Some((a, n, gs)) = tuplet {
                        let content = if r.rest { Content::Rest } else { Content::note(r.pitches.clone(), r.tie) };
                        events.push(Event { start: r.start, ticks: r.ticks, content, tuplet: Some(Tuplet { actual: a, normal: n, start: gs }), fermata: r.fermata, breath: r.breath, grace: r.grace.clone(), arpeggio: r.arpeggio, tremolo: r.tremolo, gliss: r.gliss, part_adjust: Vec::new(), cross: r.cross, stem: r.stem, beam: r.beam, system_text: r.system_text.clone(), expression: r.expression.clone(), extras: r.extras.clone(), dynamic: r.dynamic, articulations: r.articulations.clone(), lyrics: r.lyrics.clone(), text: r.text.clone(), strings: r.strings.clone(), fingers: raw_fingers(r), figures: r.figures.clone(), tech: r.tech, guitar: r.guitar, adjust: r.adjust.clone() });
                        pos = r.start + r.ticks;
                        continue;
                    }
                    let mut t = snap(r.ticks);
                    while r.start + t > mlen && t > MIN_TICKS {
                        t = split_standard(mlen - r.start).first().copied().unwrap_or(MIN_TICKS);
                    }
                    if r.start + t > mlen {
                        continue;
                    }
                    let content = if r.rest { Content::Rest } else { Content::note(r.pitches.clone(), r.tie) };
                    let mut ev = Event::new(r.start, t, content);
                    ev.extras = r.extras.clone();
                    ev.dynamic = r.dynamic;
                    ev.articulations = r.articulations.clone();
                    ev.lyrics = r.lyrics.clone();
                    ev.text = r.text.clone();
                    ev.strings = r.strings.clone();
                    ev.fingers = raw_fingers(r);
                    ev.figures = r.figures.clone();
                    ev.tech = r.tech;
                    ev.guitar = r.guitar;
                    ev.fermata = r.fermata;
                    ev.breath = r.breath;
                    ev.grace = r.grace.clone();
                    ev.arpeggio = r.arpeggio;
                    ev.tremolo = r.tremolo;
                    ev.gliss = r.gliss;
                    ev.cross = r.cross;
                    ev.stem = r.stem;
                    ev.beam = r.beam;
                    ev.system_text = r.system_text.clone();
                    ev.expression = r.expression.clone();
                    ev.adjust = r.adjust.clone();
                    events.push(ev);
                    pos = r.start + t;
                }
            }
            built.push(if raws.map_or(true, |r| r.is_empty()) { Vec::new() } else { fill_rests(events, mlen) });
          }
          let mut it = built.into_iter();
          let first = it.next().filter(|e| !e.is_empty()).unwrap_or_else(|| fill_rests(Vec::new(), mlen));
          let mut extra: Vec<Vec<Event>> = it.map(|v| if v.iter().all(|e| e.content == Content::Rest) { Vec::new() } else { v }).collect();
          while extra.last().map_or(false, |v| v.is_empty()) {
              extra.pop();
          }
          out.push(Measure { events: first, voices: extra, extras: Vec::new(), start_repeat: false, end_repeat: 0, markers: Vec::new(), jump: None, rehearsal: None, layout_break: None, rehearsal_adjust: Default::default(), part_rehearsal_adjust: Default::default(), part_break: None, frame: None });
        }
    out
}

/// The page of `<defaults>`, whose lengths are in tenths of the scaling.
fn xml_page(root: roxmltree::Node) -> Option<PageSetup> {
    let defaults = root.children().find(|c| c.has_tag_name("defaults"))?;
    let number = |from: roxmltree::Node, name: &str| from.descendants().find(|c| c.has_tag_name(name)).and_then(|c| c.text()).and_then(|t| t.trim().parse::<f64>().ok()).filter(|v| v.is_finite() && *v >= 0.0);
    let scale = number(defaults, "millimeters")? / number(defaults, "tenths")?.max(1.0);
    let layout = defaults.children().find(|c| c.has_tag_name("page-layout"))?;
    let hundredths = |v: f64| (v * scale * 100.0).round() as u32;
    let margins = layout.children().find(|c| c.has_tag_name("page-margins"));
    let margin = |name: &str| margins.and_then(|m| number(m, name)).map_or(PageSetup::A4.left, hundredths);
    PageSetup {
        width: hundredths(number(layout, "page-width")?),
        height: hundredths(number(layout, "page-height")?),
        left: margin("left-margin"),
        right: margin("right-margin"),
        top: margin("top-margin"),
        bottom: margin("bottom-margin"),
        space: hundredths(10.0),
    }
    .checked()
}

/// The part groups of a MusicXML part list as `(first staff, last staff, group)`; `first_staves` tells where the staves
/// of each part start.
fn xml_groups(root: &roxmltree::Node, first_staves: &std::collections::HashMap<String, usize>) -> Vec<(usize, usize, crate::groups::Group)> {
    let mut out = Vec::new();
    let Some(list) = root.children().find(|n| n.has_tag_name("part-list")) else { return out };
    // by number: the kind of the group and the first staff, once its first part is seen
    let mut open: std::collections::BTreeMap<String, (crate::groups::Group, Option<usize>, usize)> = Default::default();
    for el in list.children().filter(|n| n.is_element()) {
        let number = el.attribute("number").unwrap_or("1").to_string();
        match (el.tag_name().name(), el.attribute("type")) {
            ("part-group", Some("start")) => {
                let word = |name: &str| el.children().find(|c| c.has_tag_name(name)).and_then(|c| c.text()).map(str::trim);
                if let Some(kind) = word("group-symbol").and_then(crate::groups::GroupKind::from_xml) {
                    open.insert(number, (crate::groups::Group { kind, barlines: word("group-barline") == Some("yes") }, None, 0));
                }
            }
            ("part-group", Some("stop")) => {
                if let Some((group, Some(from), to)) = open.remove(&number) {
                    out.push((from, to, group));
                }
            }
            ("score-part", _) => {
                if let Some(&at) = el.attribute("id").and_then(|id| first_staves.get(id)) {
                    for g in open.values_mut() {
                        g.1.get_or_insert(at);
                        g.2 = at;
                    }
                }
            }
            _ => {}
        }
    }
    out
}

/// A `<transpose>` element, or `None` when it transposes nothing.
fn transpose_of(t: roxmltree::Node) -> Option<Transpose> {
    let oct = num_of(t, "octave-change").unwrap_or(0);
    let (d, c) = (num_of(t, "diatonic").unwrap_or(0) + 7 * oct, num_of(t, "chromatic").unwrap_or(0) + 12 * oct);
    (d != 0 || c != 0).then(|| Transpose { diatonic: d.clamp(-127, 127) as i8, chromatic: c.clamp(-127, 127) as i8 })
}

pub fn import_musicxml(text: &str) -> Result<ImportReport, String> {
    let opts = roxmltree::ParsingOptions { allow_dtd: true, ..Default::default() };
    let doc = roxmltree::Document::parse_with_options(text, opts).map_err(|e| format!("XML inválido: {e}"))?;
    let root = doc.root_element();
    if !root.has_tag_name("score-partwise") {
        return Err("Solo se admite MusicXML 'score-partwise' (sin comprimir)".into());
    }
    let mut warnings = Vec::new();
    let mut score = Score::new("Sin título", TimeSig { num: 4, den: 4 }, 0, 0);
    score.parts.clear();
    if let Some(t) = root.descendants().find(|n| n.has_tag_name("work-title") || n.has_tag_name("movement-title")).and_then(|n| n.text()) {
        score.title = t.trim().to_string();
    }
    if let Some(c) = root.descendants().find(|n| n.has_tag_name("creator") && n.attribute("type") == Some("composer")).and_then(|n| n.text()) {
        score.composer = c.trim().to_string();
    }
    if let Some(c) = root.descendants().find(|n| n.has_tag_name("creator") && matches!(n.attribute("type"), Some("lyricist" | "poet"))).and_then(|n| n.text()) {
        score.lyricist = c.trim().to_string();
    }
    if let Some(c) = root.descendants().find(|n| n.has_tag_name("rights")).and_then(|n| n.text()) {
        score.copyright = c.trim().to_string();
    }
    if let Some(c) = root.children().filter(|n| n.has_tag_name("credit")).find(|n| n.children().any(|k| k.has_tag_name("credit-type") && k.text().map(str::trim) == Some("subtitle"))) {
        score.subtitle = c.descendants().find(|n| n.has_tag_name("credit-words")).and_then(|n| n.text()).unwrap_or("").trim().to_string();
    }
    let mut time_map: std::collections::BTreeMap<usize, TimeSig> = Default::default();
    // (measure, tick) -> (tempo, silent)
    let mut tempo_marks: std::collections::BTreeMap<(usize, u32), (u32, bool)> = Default::default();
    let mut swing_marks: std::collections::BTreeMap<(usize, u32), (u32, u8)> = Default::default();
    let mut dropped = 0usize;

    // Part names/programs.
    let mut infos: std::collections::HashMap<String, (String, u8, bool)> = Default::default();
    for sp in root.descendants().filter(|n| n.has_tag_name("score-part")) {
        let id = sp.attribute("id").unwrap_or("").to_string();
        let name = text_of(sp, "part-name").unwrap_or_else(|| "Instrumento".into());
        let prog = sp.descendants().find(|n| n.has_tag_name("midi-program")).and_then(|n| n.text()).and_then(|t| t.trim().parse::<i32>().ok()).unwrap_or(1);
        let chan = sp.descendants().find(|n| n.has_tag_name("midi-channel")).and_then(|n| n.text()).and_then(|t| t.trim().parse::<i32>().ok());
        infos.insert(id, (name, (prog - 1).clamp(0, 127) as u8, chan == Some(10)));
    }
    // Unpitched (drum) notes refer to an instrument whose <midi-unpitched> is the drum note + 1.
    let drum_map: std::collections::HashMap<String, i32> = root
        .descendants()
        .filter(|n| n.has_tag_name("midi-instrument"))
        .filter_map(|n| Some((n.attribute("id")?.to_string(), num_of(n, "midi-unpitched")? as i32 - 1)))
        .collect();

    // (part index, staff) -> measures of raw events and clef
    // (name, program, clef, voices -> measures -> events)
    let mut staves: Vec<(String, u8, Clef, bool, Vec<Vec<Vec<Raw>>>)> = Vec::new();
    let mut staff_tr: std::collections::HashMap<usize, Transpose> = Default::default();
    let mut staff_changes: std::collections::HashMap<usize, Vec<crate::instruments::InstrumentChange>> = Default::default();
    let mut staff_capo: std::collections::HashMap<usize, u8> = Default::default();
    let mut staff_tab: std::collections::HashMap<usize, Vec<u8>> = Default::default();
    let mut staff_clefs: std::collections::HashMap<usize, Vec<((usize, u32), Clef)>> = Default::default();
    // staves that continue the instrument of the one before
    let mut joined_staves: std::collections::HashSet<usize> = Default::default();
    let mut staff_tab_only: std::collections::HashSet<usize> = Default::default();
    let mut key_read = false; // the score key comes from the first part
    let mut key_map: std::collections::BTreeMap<usize, i8> = Default::default();
    let mut staff_key: std::collections::HashMap<usize, PartKey> = Default::default();
    let mut perc_staves: std::collections::BTreeSet<usize> = Default::default();
    // Slurs and hairpins per staff: (voice, kind, start, end).
    let mut staff_sp: Vec<Vec<(usize, SpannerKind, SpPos, SpPos, u8, Adjust)>> = Vec::new();
    let mut rehearsal_adjusts: std::collections::BTreeMap<usize, Adjust> = Default::default();
    // repeat signs per staff: (measure, is start, times)
    let mut repeat_by_staff: std::collections::HashMap<usize, Vec<(usize, bool, u8)>> = Default::default();
    // Navigation found in any part: (measure, marker) and (measure, is D.S., words of the direction)
    let mut nav_marks: Vec<(usize, Marker)> = Vec::new();
    let mut nav_jumps: Vec<(usize, bool, String)> = Vec::new();
    let mut max_measures = 0usize;
    // How far the content of each measure reaches in any part, the measures marked as incomplete and special barlines.
    let mut reach: std::collections::HashMap<usize, i64> = Default::default();
    let mut implicit: std::collections::HashSet<usize> = Default::default();
    let mut barline_map: std::collections::BTreeMap<usize, Barline> = Default::default();
    let mut rehearsals: std::collections::BTreeMap<usize, String> = Default::default();
    let mut numbering: Option<Numbering> = None;
    // measure -> the break after it
    let mut breaks: std::collections::BTreeMap<usize, LayoutBreak> = Default::default();
    // stems and beams of other programs are their automatic ones: only NovaScore files say what was chosen by hand
    let own_file = root.descendants().any(|n| n.has_tag_name("software") && n.text() == Some("NovaScore"));
    let mut file_beams: std::collections::HashMap<(usize, usize, usize, u32), String> = Default::default();
    // Cifrado (`<harmony>`) de la primera parte que lo trae: (compás, tick) → acorde.
    let mut harmony_chords: Vec<ChordMark> = Vec::new();
    let mut harmony_diagrams: Vec<crate::diagrams::FretDiagram> = Vec::new();
    let mut harmony_part: Option<String> = None;
    let mut harmony_skipped = 0usize;
    // where the staves of each part start, for the part groups
    let mut first_staves: std::collections::HashMap<String, usize> = Default::default();

    // (name, program) of every instrument of the part list, by id
    let mut by_id: std::collections::HashMap<String, (String, Option<u8>)> = Default::default();
    for n in root.descendants() {
        let Some(id) = n.attribute("id") else { continue };
        if n.has_tag_name("score-instrument") {
            by_id.entry(id.to_string()).or_default().0 = text_of(n, "instrument-name").unwrap_or_default();
        } else if n.has_tag_name("midi-instrument") && n.ancestors().any(|a| a.has_tag_name("score-part")) {
            by_id.entry(id.to_string()).or_default().1 = num_of(n, "midi-program").map(|p| (p - 1).clamp(0, 127) as u8);
        }
    }

    let by_numbers = root.descendants().any(|n| n.has_tag_name("software") && n.text().is_some_and(|t| t == "NovaScore" || t.starts_with("MuseScore")));

    for part in root.children().filter(|n| n.has_tag_name("part")) {
        let pid = part.attribute("id").unwrap_or("").to_string();
        let (pname, prog, perc) = infos.get(&pid).cloned().unwrap_or(("Instrumento".into(), 0, false));
        let mut divisions = 1.0f64;
        let mut voice_ids: std::collections::HashMap<(u32, String), usize> = Default::default();
        let homes = voice_homes(part, by_numbers);
        // (staff, voice, kind, start, end) of finished slurs/hairpins; staves are resolved after the part.
        let mut part_spans: Vec<(u32, usize, SpannerKind, SpPos, SpPos)> = Vec::new();
        let mut pending_adjust: std::collections::HashMap<(u32, Target), Adjust> = Default::default();
        let mut line_adjusts: LineAdjusts = Default::default();
        let mut pending_dyn: std::collections::HashMap<u32, Dynamic> = Default::default();
        let mut pending_system: std::collections::HashMap<u32, String> = Default::default();
        let mut pending_expression: std::collections::HashMap<u32, String> = Default::default();
        let mut pending_grace: std::collections::HashMap<(u32, usize), Vec<Grace>> = Default::default();
        let mut pending_text: std::collections::HashMap<u32, String> = Default::default();
        let mut pending_figures: Option<String> = None;
        let mut lyric_open: std::collections::HashMap<(u32, usize, u8), (usize, usize)> = Default::default();
        let mut trill_open: std::collections::HashMap<(u32, usize, String), (usize, i64)> = Default::default();
        let mut part_repeats: Vec<(usize, bool, u8)> = Vec::new();
        let mut volta_open: Option<(usize, u8)> = None;
        let mut part_voltas: Vec<(usize, usize, u8)> = Vec::new();
        let mut slur_open: std::collections::HashMap<(u32, usize, String), (usize, i64)> = Default::default();
        let mut wedge_open: std::collections::HashMap<(u32, String), (SpannerKind, usize, (usize, i64))> = Default::default();
        let mut clefs: std::collections::HashMap<u32, Clef> = Default::default();
        // every clef of each staff with its position (measure, tick)
        let mut clef_marks: std::collections::HashMap<u32, Vec<((usize, u32), Clef)>> = Default::default();
        // <transpose> of this part: its notes are written pitches and are stored as sounding ones.
        let mut part_tr: Option<Transpose> = None;
        // the transposition the part starts with, and the instruments it changes to
        let mut first_tr: Option<Transpose> = None;
        let mut changes: std::collections::BTreeMap<usize, crate::instruments::InstrumentChange> = Default::default();
        let mut part_clef_tr: Option<Transpose> = None;
        // a part whose only staff is a TAB staff is a tablature-only part
        let mut part_tab_only = false;
        // initial key (concert) this part declares: its later changes count only if it agrees with the score's
        let mut part_key0: Option<i8> = None;
        let mut part_changes: std::collections::BTreeMap<usize, i8> = Default::default();
        // Tablature: open strings of the part, TAB staves (their notes only tell us strings) and the string of each note.
        let mut part_tuning: Option<Vec<u8>> = None;
        let mut part_capo = 0u8;
        let mut tab_staves: std::collections::HashSet<u32> = Default::default();
        let mut tab_strings: std::collections::HashMap<(usize, i64, i32), u8> = Default::default();
        let mut tab_techs: std::collections::HashMap<(usize, i64), Tech> = Default::default();
        let mut tab_fx: std::collections::HashMap<(usize, i64), crate::guitar::GuitarFx> = Default::default();
        let first_staff_idx = staves.len();
        first_staves.insert(pid.clone(), first_staff_idx);
        // `<staves>` of the part
        let mut declared_staves = 1u32;
        let mut staff_index: std::collections::HashMap<u32, usize> = Default::default();
        let mut mcount = 0usize;

        for (mi, meas) in part.children().filter(|n| n.has_tag_name("measure")).enumerate() {
            mcount = mi + 1;
            let mut pos: i64 = 0;
            if meas.attribute("implicit") == Some("yes") {
                implicit.insert(mi);
            }
            let r = reach.entry(mi).or_insert(0);
            *r = (*r).max(measure_reach(meas, divisions));
            // Open tuplet groups per (staff, voice): (actual, normal, start, count, explicit markup).
            let mut groups: std::collections::HashMap<(usize, usize), (u8, u8, i64, u32, bool)> = Default::default();
            let mut last_note: Option<(usize, usize, usize, i64)> = None; // (staff idx, voice idx, event idx, start) for chords
            // Another instrument from this measure on. It is looked for first: the key of the measure is read the
            // way the new instrument reads, and no <transpose> means that it does not transpose.
            let mut other_name: Option<String> = None;
            if let Some(id) = meas.descendants().find(|n| n.has_tag_name("instrument-change")).and_then(|n| n.attribute("id")).filter(|_| mi > 0) {
                let (name, program) = by_id.get(id).cloned().unwrap_or_default();
                let name = if name.is_empty() { pname.clone() } else { name };
                part_tr = meas.children().filter(|n| n.has_tag_name("attributes")).flat_map(|a| a.children()).find(|n| n.has_tag_name("transpose")).and_then(transpose_of);
                changes.insert(mi, crate::instruments::InstrumentChange { measure: mi, name: name.clone(), program: program.unwrap_or(prog), transpose: part_tr });
                other_name = Some(name);
            }
            for el in meas.children().filter(|n| n.is_element()) {
                match el.tag_name().name() {
                    "attributes" => {
                        if let Some(d) = num_of(el, "divisions") {
                            divisions = d.max(1) as f64;
                        }
                        if let Some(n) = num_of(el, "staves") {
                            declared_staves = n.clamp(1, 8) as u32;
                        }
                        if let Some(t) = el.children().find(|c| c.has_tag_name("transpose")) {
                            let new = transpose_of(t);
                            if mi == 0 {
                                first_tr = new;
                            } else if new != part_tr {
                                changes.insert(mi, crate::instruments::InstrumentChange { measure: mi, name: pname.clone(), program: prog, transpose: new });
                            }
                            part_tr = new;
                        }
                        if let Some(k) = el.children().find(|c| c.has_tag_name("key")) {
                            if let Some(f) = num_of(k, "fifths") {
                                let f = f.clamp(-7, 7) as i8;
                                // the file gives the written key; the score keeps the concert one
                                let concert = part_tr.and_then(|t| (-7..=7).find(|&c| t.written_fifths(c) == f)).unwrap_or(f);
                                if mi == 0 {
                                    part_key0.get_or_insert(concert);
                                    if staves.len() == first_staff_idx && !key_read {
                                        key_read = true;
                                        score.fifths = concert;
                                    }
                                } else if part_key0.map_or(true, |k0| k0 == score.fifths) {
                                    // the first part to give a change at a measure wins
                                    key_map.entry(mi).or_insert(concert);
                                } else {
                                    // a part in another key than the first one keeps its own
                                    part_changes.insert(mi, concert);
                                }
                            }
                        }
                        if let Some(t) = el.children().find(|c| c.has_tag_name("time")) {
                            if let (Some(b), Some(bt)) = (num_of(t, "beats"), num_of(t, "beat-type")) {
                                if b > 0 && b <= 32 && matches!(bt, 1 | 2 | 4 | 8 | 16) {
                                    time_map.entry(mi).or_insert(TimeSig { num: b as u32, den: bt as u32 });
                                }
                            }
                        }
                        for c in el.children().filter(|c| c.has_tag_name("clef")) {
                            let no = c.attribute("number").and_then(|v| v.parse().ok()).unwrap_or(1u32);
                            let sign = text_of(c, "sign").unwrap_or_default();
                            let clef = Clef::from_xml(&sign, num_of(c, "line"));
                            clefs.insert(no, clef);
                            if matches!(sign.as_str(), "G" | "F" | "C") {
                                clef_marks.entry(no).or_default().push(((mi, pos.max(0) as u32), clef));
                            }
                            // A clef with an octave sign (guitar: treble 8vb) only changes how the notes are drawn: the pitches
                            // of the file are already the sounding ones, so it is shown as a transposition without converting them.
                            if part_clef_tr.is_none() && text_of(c, "sign").as_deref() != Some("TAB") {
                                let oc = num_of(c, "clef-octave-change").unwrap_or(0);
                                if oc != 0 {
                                    part_clef_tr = Some(Transpose { diatonic: (7 * oc).clamp(-127, 127) as i8, chromatic: (12 * oc).clamp(-127, 127) as i8 });
                                }
                            }
                            if text_of(c, "sign").as_deref() == Some("TAB") {
                                tab_staves.insert(no);
                                if part_tuning.is_none() {
                                    part_tuning = Some(crate::tab::GUITAR.to_vec());
                                }
                            }
                        }
                        if !clefs.is_empty() && clefs.keys().all(|k| tab_staves.contains(k)) {
                            tab_staves.clear();
                            part_tab_only = true;
                        }
                        for sd in el.children().filter(|c| c.has_tag_name("staff-details")) {
                            if let Some(fret) = num_of(sd, "capo") {
                                part_capo = (fret.max(0) as u32).min(crate::guitar::MAX_CAPO as u32) as u8;
                            }
                            let mut lines: Vec<(i64, i32)> = Vec::new();
                            for st in sd.children().filter(|c| c.has_tag_name("staff-tuning")) {
                                let line = st.attribute("line").and_then(|v| v.parse::<i64>().ok()).unwrap_or(lines.len() as i64 + 1);
                                let step = text_of(st, "tuning-step").and_then(|t| xml_pc(&t, 0)).map(|pc| pc as i32);
                                let (alter, octave) = (num_of(st, "tuning-alter").unwrap_or(0) as i32, num_of(st, "tuning-octave"));
                                if let (Some(pc), Some(oct)) = (step, octave) {
                                    lines.push((line, (oct as i32 + 1) * 12 + pc + alter));
                                }
                            }
                            if !lines.is_empty() {
                                lines.sort();
                                part_tuning = Some(lines.iter().map(|l| l.1.clamp(0, 127) as u8).collect());
                            }
                        }
                    }
                    "figured-bass" => {
                        pending_figures = crate::figured::from_xml(el);
                    }
                    "harmony" => {
                        if harmony_part.as_deref().map_or(true, |p| p == pid) {
                            let root_el = child_named(el, "root");
                            let kind_text = text_of(el, "kind");
                            let q = kind_text.as_deref().and_then(quality_from_kind);
                            let rtpc = root_el.and_then(|r| xml_tpc(&text_of(r, "root-step")?, text_of(r, "root-alter").and_then(|a| a.parse::<f64>().ok()).unwrap_or(0.0).round() as i64));
                            match (rtpc, q) {
                                (Some(root), Some(quality)) => {
                                    harmony_part = Some(pid.clone());
                                    let bass = child_named(el, "bass").and_then(|b| xml_tpc(&text_of(b, "bass-step")?, text_of(b, "bass-alter").and_then(|a| a.parse::<f64>().ok()).unwrap_or(0.0).round() as i64)).unwrap_or(root);
                                    let off = (num_of(el, "offset").unwrap_or(0) as f64 * PPQ as f64 / divisions).round() as i64;
                                    let pc = crate::chords::tpc_to_pc;
                                    let written = ChordMark { measure: mi, tick: (pos + off).max(0) as u32, root: pc(root), quality, bass: pc(bass), manual: true, spelling: Some([root as i8, bass as i8]) };
                                    let (semitones, steps) = part_tr.map_or((0, 0), |t| (t.chromatic as i32, 7 * t.chromatic as i32 - 12 * t.diatonic as i32));
                                    harmony_chords.push(written.moved(semitones, steps));
                                    if let Some(d) = child_named(el, "frame").and_then(|f| crate::diagrams::FretDiagram::from_xml_frame(f, mi, written.tick)) {
                                        harmony_diagrams.push(d);
                                    }
                                }
                                // «none» y los rótulos de texto no son acordes; el resto (sus, aug…) no se reconocen
                                (Some(_), None) if kind_text.as_deref().map_or(false, |k| k != "none" && k != "other") => harmony_skipped += 1,
                                _ => {}
                            }
                        }
                    }
                    "direction" | "sound" => {
                        // the words that only name the new instrument are not a text of their own
                        let words = || el.descendants().find(|n| n.has_tag_name("words")).and_then(|n| n.text()).map(str::trim);
                        if other_name.is_some() && words() == other_name.as_deref() {
                            other_name = None;
                            continue;
                        }
                        // Dynamics apply to the next note of the staff.
                        if let Some(d) = el.descendants().filter(|n| n.has_tag_name("dynamics")).flat_map(|n| n.children().filter(|c| c.is_element())).find_map(|c| Dynamic::from_name(c.tag_name().name())) {
                            let staff = num_of(el, "staff").unwrap_or(1).max(1) as u32;
                            pending_dyn.insert(staff, d);
                            if let Some(n) = el.descendants().find(|n| n.has_tag_name("dynamics")) {
                                pending_adjust.insert((staff, Target::Dynamic), adjust_from(&n));
                            }
                        }
                        // Octave lines and pedal: <octave-shift type="down|up|stop" size="8|15"/>, <pedal type="start|stop|change"/>
                        for w in el.descendants().filter(|n| n.has_tag_name("octave-shift") || n.has_tag_name("pedal")) {
                            let staff = num_of(el, "staff").unwrap_or(1).max(1) as u32;
                            let vtxt = text_of(el, "voice").unwrap_or_else(|| "1".into());
                            let vi = voice_ids.get(&(staff, vtxt)).copied().unwrap_or(0);
                            let is_pedal = w.has_tag_name("pedal");
                            let key = (staff, if is_pedal { "pedal".to_string() } else { format!("o{}", w.attribute("number").unwrap_or("1")) });
                            let size15 = w.attribute("size") == Some("15");
                            let kind = if is_pedal {
                                Some(SpannerKind::Pedal)
                            } else {
                                match w.attribute("type") {
                                    Some("down") => Some(if size15 { SpannerKind::Ottava15ma } else { SpannerKind::Ottava8va }),
                                    Some("up") => Some(if size15 { SpannerKind::Ottava15mb } else { SpannerKind::Ottava8vb }),
                                    _ => None,
                                }
                            };
                            let ty = w.attribute("type");
                            // MuseScore writes pedal as resume/discontinue as well as start/stop/change.
                            let stops = matches!(ty, Some("stop") | Some("discontinue")) || (is_pedal && ty == Some("change"));
                            let starts = (is_pedal && matches!(ty, Some("start") | Some("resume") | Some("change"))) || (!is_pedal && kind.is_some());
                            if stops {
                                if let Some((k, v, s)) = wedge_open.remove(&key) {
                                    part_spans.push((staff, v, k, SpPos { measure: s.0, tick: s.1.max(0) as u32 }, SpPos { measure: mi, tick: pos.max(0) as u32 }));
                                    line_adjust(&mut line_adjusts, &w, staff, k, s, false);
                                }
                            }
                            if starts {
                                line_adjust(&mut line_adjusts, &w, staff, kind.unwrap(), (mi, pos), true);
                                wedge_open.insert(key, (kind.unwrap(), vi, (mi, pos)));
                            }
                        }
                        // "rit." and "accel." with a dashed line
                        for w in el.descendants().filter(|n| n.has_tag_name("dashes")) {
                            let staff = num_of(el, "staff").unwrap_or(1).max(1) as u32;
                            let key = (staff, format!("t{}", w.attribute("number").unwrap_or("1")));
                            match w.attribute("type") {
                                Some("start") => {
                                    let word = el.descendants().filter(|n| n.has_tag_name("words")).filter_map(|n| n.text()).collect::<String>().trim().to_lowercase();
                                    let kind = if word.starts_with("rit") || word.starts_with("rall") {
                                        Some(SpannerKind::Ritardando)
                                    } else {
                                        word.starts_with("accel").then_some(SpannerKind::Accelerando)
                                    };
                                    if let Some(kind) = kind {
                                        line_adjust(&mut line_adjusts, &w, staff, kind, (mi, pos), true);
                                        wedge_open.insert(key, (kind, 0, (mi, pos)));
                                    }
                                }
                                Some("stop") => {
                                    if let Some((kind, v, s)) = wedge_open.remove(&key) {
                                        part_spans.push((staff, v, kind, SpPos { measure: s.0, tick: s.1.max(0) as u32 }, SpPos { measure: mi, tick: pos.max(0) as u32 }));
                                        line_adjust(&mut line_adjusts, &w, staff, kind, s, false);
                                    }
                                }
                                _ => {}
                            }
                        }
                        // Hairpins: <wedge type="crescendo|diminuendo|stop" number="n"/>
                        for w in el.descendants().filter(|n| n.has_tag_name("wedge")) {
                            let staff = num_of(el, "staff").unwrap_or(1).max(1) as u32;
                            let vtxt = text_of(el, "voice").unwrap_or_else(|| "1".into());
                            let vi = voice_ids.get(&(staff, vtxt)).copied().unwrap_or(0);
                            let number = w.attribute("number").unwrap_or("1").to_string();
                            match w.attribute("type") {
                                Some("crescendo") => {
                                    line_adjust(&mut line_adjusts, &w, staff, SpannerKind::Crescendo, (mi, pos), true);
                                    wedge_open.insert((staff, number), (SpannerKind::Crescendo, vi, (mi, pos)));
                                }
                                Some("diminuendo") => {
                                    line_adjust(&mut line_adjusts, &w, staff, SpannerKind::Decrescendo, (mi, pos), true);
                                    wedge_open.insert((staff, number), (SpannerKind::Decrescendo, vi, (mi, pos)));
                                }
                                Some("stop") => {
                                    if let Some((kind, v, s)) = wedge_open.remove(&(staff, number)) {
                                        part_spans.push((staff, v, kind, SpPos { measure: s.0, tick: s.1.max(0) as u32 }, SpPos { measure: mi, tick: pos.max(0) as u32 }));
                                        line_adjust(&mut line_adjusts, &w, staff, kind, s, false);
                                    }
                                }
                                _ => {}
                            }
                        }
                        // Segno, coda, fine and the D.C./D.S. jumps are `<sound>` attributes.
                        let words = el.descendants().filter(|n| n.has_tag_name("words")).filter_map(|n| n.text()).collect::<Vec<_>>().join(" ").to_lowercase();
                        // MuseScore 4 writes `fine="yes"` on every marker and the signs as <symbol>; trust the text.
                        let symbols = el.descendants().filter(|n| n.has_tag_name("symbol")).filter_map(|n| n.text()).collect::<Vec<_>>().join(" ").to_lowercase();
                        let mut sound_segno = false;
                        let mut sound_coda = false;
                        for snd in el.descendants().filter(|n| n.has_tag_name("sound")) {
                            if snd.attribute("segno").is_some() {
                                nav_marks.push((mi, Marker::Segno));
                                sound_segno = true;
                            }
                            if snd.attribute("coda").is_some() {
                                nav_marks.push((mi, Marker::Coda));
                                sound_coda = true;
                            }
                            if snd.attribute("tocoda").is_some() || words.contains("to coda") {
                                nav_marks.push((mi, Marker::ToCoda));
                            }
                            if snd.attribute("fine").is_some() && (words.contains("fine") || (words.trim().is_empty() && symbols.trim().is_empty())) {
                                nav_marks.push((mi, Marker::Fine));
                            }
                            if snd.attribute("dacapo").map_or(false, |v| v == "yes") {
                                nav_jumps.push((mi, false, words.clone()));
                            }
                            if snd.attribute("dalsegno").is_some() {
                                nav_jumps.push((mi, true, words.clone()));
                            }
                        }
                        if !sound_segno && (el.descendants().any(|n| n.has_tag_name("segno")) || symbols.split_whitespace().any(|w| w == "segno")) {
                            nav_marks.push((mi, Marker::Segno));
                        }
                        if !sound_coda && (el.descendants().any(|n| n.has_tag_name("coda")) || symbols.split_whitespace().any(|w| w == "coda")) {
                            nav_marks.push((mi, Marker::Coda));
                        }
                        // Free text (no navigation, tempo or other sign in the same direction) is staff text.
                        let is_sign = el.descendants().any(|n| {
                            matches!(n.tag_name().name(), "metronome" | "segno" | "coda" | "symbol" | "dynamics" | "wedge" | "octave-shift" | "pedal" | "bracket" | "dashes")
                                || (n.has_tag_name("sound") && ["segno", "coda", "tocoda", "fine", "dacapo", "dalsegno"].iter().any(|a| n.attribute(*a).is_some()))
                        });
                        let raw_words = el.descendants().filter(|n| n.has_tag_name("words")).filter_map(|n| n.text()).collect::<Vec<_>>().join(" ");
                        if !is_sign && !raw_words.trim().is_empty() {
                            let staff = num_of(el, "staff").unwrap_or(1).max(1) as u32;
                            // an expression is written below in italics, or says that it is not
                            let italic = el.descendants().any(|n| n.has_tag_name("words") && matches!(n.attribute("font-style"), Some("italic" | "normal")));
                            let (map, of) = if el.attribute("system").is_some_and(|v| v != "none") {
                                (&mut pending_system, Target::System)
                            } else if italic && el.attribute("placement") == Some("below") {
                                (&mut pending_expression, Target::Expression)
                            } else {
                                (&mut pending_text, Target::Text)
                            };
                            if let Some(n) = el.descendants().find(|n| n.has_tag_name("words")) {
                                pending_adjust.insert((staff, of), text_adjust_from(&n, 10, of == Target::System, of == Target::Expression));
                            }
                            map.insert(staff, raw_words.trim().to_string());
                        }
                        if let Some((n, r)) = el.descendants().find(|n| n.has_tag_name("rehearsal")).and_then(|n| Some((n, n.text()?.trim()))).filter(|(_, t)| !t.is_empty()) {
                            rehearsal_adjusts.entry(mi).or_insert_with(|| text_adjust_from(&n, 14, true, false));
                            rehearsals.entry(mi).or_insert_with(|| r.to_string());
                        }
                        if let Some(s) = el.descendants().find(|n| n.has_tag_name("swing")) {
                            // inside `<sound>` the offset is its own; a `<direction>` has it beside it
                            let offset = (num_of(el, "offset").unwrap_or(0) as f64 * PPQ as f64 / divisions).round() as i64;
                            swing_marks.insert((mi, (pos + offset).max(0) as u32), swing_from(s));
                        }
                        let t = el
                            .descendants()
                            .find(|n| n.has_tag_name("sound") && n.attribute("tempo").is_some())
                            .and_then(|n| n.attribute("tempo").and_then(|v| v.parse::<f64>().ok()))
                            .or_else(|| el.attribute("tempo").and_then(|v| v.parse::<f64>().ok()));
                        if let Some(t) = t {
                            let offset = (num_of(el, "offset").unwrap_or(0) as f64 * PPQ as f64 / divisions).round() as i64;
                            let silent = el.has_tag_name("sound");
                            let mark = tempo_marks.entry((mi, (pos + offset).max(0) as u32)).or_insert((t.round() as u32, silent));
                            if mark.1 && !silent {
                                *mark = (t.round() as u32, false);
                            }
                        }
                    }
                    "print" => {
                        let new_page = el.attribute("new-page") == Some("yes");
                        if mi > 0 && (new_page || el.attribute("new-system") == Some("yes")) {
                            let kind = if new_page { LayoutBreak::Page } else { LayoutBreak::System };
                            breaks.insert(mi - 1, kind);
                        }
                        if let Some(n) = el.descendants().find(|n| n.has_tag_name("measure-numbering")).and_then(|n| n.text()) {
                            match n.trim() {
                                "system" => numbering = Some(Numbering::System),
                                "none" => numbering = Some(Numbering::Hidden),
                                _ => numbering = Some(Numbering::All),
                            }
                        }
                    }
                    "barline" => {
                        if el.attribute("location") != Some("left") && child_named(el, "repeat").is_none() {
                            if let Some(k) = text_of(el, "bar-style").as_deref().and_then(Barline::from_xml_style) {
                                barline_map.entry(mi).or_insert(k);
                            }
                        }
                        if let Some(rep) = child_named(el, "repeat") {
                            match rep.attribute("direction") {
                                Some("forward") => part_repeats.push((mi, true, 0)),
                                Some("backward") => part_repeats.push((mi, false, rep.attribute("times").and_then(|t| t.parse::<u8>().ok()).unwrap_or(2).max(2))),
                                _ => {}
                            }
                        }
                        if let Some(en) = child_named(el, "ending") {
                            let mask = en.attribute("number").unwrap_or("1").split(',').filter_map(|n| n.trim().parse::<u32>().ok()).filter(|n| (1..=8).contains(n)).fold(0u8, |m, n| m | 1 << (n - 1));
                            match en.attribute("type") {
                                Some("start") => volta_open = Some((mi, mask)),
                                Some("stop") | Some("discontinue") => {
                                    if let Some((sm, m)) = volta_open.take() {
                                        part_voltas.push((sm, mi, m));
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                    "backup" => pos -= (num_of(el, "duration").unwrap_or(0) as f64 * PPQ as f64 / divisions).round() as i64,
                    "forward" => pos += (num_of(el, "duration").unwrap_or(0) as f64 * PPQ as f64 / divisions).round() as i64,
                    "note" => {
                        let staff = num_of(el, "staff").unwrap_or(1).max(1) as u32;
                        let voice = text_of(el, "voice").unwrap_or_else(|| "1".into());
                        let grace = el.children().any(|c| c.has_tag_name("grace"));
                        let chord = el.children().any(|c| c.has_tag_name("chord"));
                        let dur = (num_of(el, "duration").unwrap_or(0) as f64 * PPQ as f64 / divisions).round() as i64;
                        // a note of a voice that lives on another staff stays in that voice, moved across
                        let home = homes.get(&voice).copied().unwrap_or(staff);
                        let cross = (staff as i64 - home as i64).clamp(-3, 3) as i8;
                        let staff = home;
                        // Voices of a staff map to our voice slots in order of appearance.
                        let vi = match voice_ids.get(&(staff, voice.clone())) {
                            Some(&v) => Some(v),
                            None => {
                                let used = voice_ids.keys().filter(|k| k.0 == staff).count();
                                if used < MAX_VOICES {
                                    voice_ids.insert((staff, voice.clone()), used);
                                    Some(used)
                                } else {
                                    None
                                }
                            }
                        };
                        let keep = vi.is_some() && !grace;
                        let keep_voice = vi.is_some();
                        let vi = vi.unwrap_or(0);
                        let start = if chord { last_note.map(|l| l.3).unwrap_or(pos) } else { pos };
                        if !chord && !grace {
                            pos += dur;
                        }
                        // A TAB staff repeats the notes of the staff above: only its strings are of interest.
                        if tab_staves.contains(&staff) {
                            if let (Some(sn), Some(p)) = (el.descendants().find(|c| c.has_tag_name("string")).and_then(|c| c.text()).and_then(|t| t.trim().parse::<u8>().ok()), xml_note_pitch(&el)) {
                                let p = part_tr.map_or(p, |t| t.to_sounding(p));
                                tab_strings.insert((mi, start, p.midi()), sn);
                            }
                            if let Some(t) = xml_tech_of(&el) {
                                tab_techs.entry((mi, start)).or_insert(t);
                            }
                            let fx = xml_guitar_of(&el);
                            if !fx.is_default() {
                                tab_fx.entry((mi, start)).or_insert(fx);
                            }
                            last_note = if chord { last_note } else { None };
                            continue;
                        }
                        // grace notes wait for the note they come before
                        if grace && keep_voice {
                            let pitch = xml_note_pitch(&el)
                                .map(|p| part_tr.map_or(p, |t| t.to_sounding(p)))
                                .or_else(|| el.children().find(|c| c.has_tag_name("instrument")).and_then(|c| c.attribute("id")).and_then(|i| drum_map.get(i)).map(|&m| Pitch::from_midi(m, true)));
                            if let Some(p) = pitch {
                                let list = pending_grace.entry((staff, vi)).or_default();
                                let room = list.len() < MAX_GRACES;
                                match list.last_mut() {
                                    Some(g) if chord => g.pitches.push(p),
                                    _ if !chord && room => list.push(Grace {
                                        pitches: vec![p],
                                        ticks: text_of(el, "type").and_then(|t| xml_type_ticks(&t)).unwrap_or(240),
                                        slash: el.children().any(|c| c.has_tag_name("grace") && c.attribute("slash") == Some("yes")),
                                        slur: el.descendants().any(|c| c.has_tag_name("slur") && c.attribute("type") == Some("start")),
                                    }),
                                    _ => {}
                                }
                            }
                        }
                        if !keep {
                            if !grace {
                                dropped += 1;
                            }
                            continue;
                        }
                        if !staff_index.contains_key(&staff) {
                            // the staves are created in order, also the ones above that have no note yet
                            for n in 1..=staff.max(declared_staves) {
                                if staff_index.contains_key(&n) || (n != staff && tab_staves.contains(&n)) {
                                    continue;
                                }
                                if staves.len() > first_staff_idx {
                                    joined_staves.insert(staves.len());
                                }
                                staff_index.insert(n, staves.len());
                                staves.push((pname.clone(), prog, Clef::Treble, perc, Vec::new()));
                                staff_sp.push(Vec::new());
                            }
                        }
                        let si = staff_index[&staff];
                        while staves[si].4.len() <= vi {
                            staves[si].4.push(Vec::new());
                        }
                        let ms = &mut staves[si].4[vi];
                        while ms.len() <= mi {
                            ms.push(Vec::new());
                        }
                        let rest = el.children().any(|c| c.has_tag_name("rest"));
                        let tie = el.children().any(|c| c.has_tag_name("tie") && c.attribute("type") == Some("start"));
                        let mut articulations: Vec<Artic> = Vec::new();
                        for a in el.descendants().filter(|c| c.has_tag_name("articulations")).flat_map(|c| c.children().filter(|x| x.is_element())) {
                            let art = match a.tag_name().name() {
                                "strong-accent" => Some(Artic::Marcato),
                                "detached-legato" => Some(Artic::Portato),
                                other => Artic::from_name(other),
                            };
                            if let Some(art) = art {
                                if !articulations.contains(&art) {
                                    articulations.push(art);
                                }
                            }
                        }
                        for o in el.descendants().filter(|c| c.has_tag_name("ornaments")).flat_map(|c| c.children().filter(|x| x.is_element())) {
                            let art = match o.tag_name().name() {
                                "mordent" => Some(Artic::Mordent),
                                "inverted-mordent" => Some(Artic::ShortTrill),
                                "turn" => Some(Artic::Turn),
                                "inverted-turn" => Some(Artic::InvertedTurn),
                                _ => None,
                            };
                            if let Some(art) = art {
                                if !articulations.contains(&art) {
                                    articulations.push(art);
                                }
                            }
                        }
                        // Trills: <trill-mark/> with an optional <wavy-line type="start|stop"/>
                        {
                            let has_mark = el.descendants().any(|c| c.has_tag_name("trill-mark"));
                            let mut wavy_start = false;
                            for w in el.descendants().filter(|c| c.has_tag_name("wavy-line")) {
                                let key = (staff, vi, w.attribute("number").unwrap_or("1").to_string());
                                match w.attribute("type") {
                                    Some("start") => {
                                        wavy_start = true;
                                        trill_open.insert(key, (mi, start));
                                    }
                                    Some("stop") => {
                                        if let Some(o) = trill_open.remove(&key) {
                                            part_spans.push((staff, vi, SpannerKind::Trill, SpPos { measure: o.0, tick: o.1.max(0) as u32 }, SpPos { measure: mi, tick: (start + dur).max(0) as u32 }));
                                        }
                                    }
                                    _ => {}
                                }
                            }
                            if has_mark && !wavy_start {
                                part_spans.push((staff, vi, SpannerKind::Trill, SpPos { measure: mi, tick: start.max(0) as u32 }, SpPos { measure: mi, tick: (start + dur).max(0) as u32 }));
                            }
                        }
                        for sl in el.descendants().filter(|c| c.has_tag_name("slur")) {
                            let key = (staff, vi, sl.attribute("number").unwrap_or("1").to_string());
                            match sl.attribute("type") {
                                Some("start") => {
                                    line_adjust(&mut line_adjusts, &sl, staff, SpannerKind::Slur, (mi, start), true);
                                    slur_open.insert(key, (mi, start));
                                }
                                Some("stop") => {
                                    if let Some(o) = slur_open.remove(&key) {
                                        part_spans.push((staff, vi, SpannerKind::Slur, SpPos { measure: o.0, tick: o.1.max(0) as u32 }, SpPos { measure: mi, tick: start.max(0) as u32 }));
                                        line_adjust(&mut line_adjusts, &sl, staff, SpannerKind::Slur, o, false);
                                    }
                                }
                                _ => {}
                            }
                        }
                        let mut pitch = el.children().find(|c| c.has_tag_name("pitch")).and_then(|p| {
                            let step = STEPS.iter().position(|s| Some(*s) == text_of(p, "step").as_deref())? as u8;
                            let alter = num_of(p, "alter").unwrap_or(0).clamp(-2, 2) as i8;
                            let octave = num_of(p, "octave")? as i8;
                            Some(Pitch { step, alter, octave })
                        });
                        if let Some(t) = part_tr {
                            pitch = pitch.map(|p| t.to_sounding(p));
                        }
                        if let (Some(p), Some(sn)) = (pitch, el.descendants().find(|c| c.has_tag_name("technical")).and_then(|t| t.children().find(|c| c.has_tag_name("string"))).and_then(|c| c.text()).and_then(|t| t.trim().parse::<u8>().ok())) {
                            tab_strings.insert((mi, start, p.midi()), sn);
                            if part_tuning.is_none() {
                                part_tuning = Some(crate::tab::GUITAR.to_vec());
                            }
                        }
                        if pitch.is_none() && el.children().any(|c| c.has_tag_name("unpitched")) {
                            let inst = el.children().find(|c| c.has_tag_name("instrument")).and_then(|c| c.attribute("id"));
                            if let Some(midi) = inst.and_then(|i| drum_map.get(i)) {
                                pitch = Some(Pitch::from_midi(*midi, true));
                                perc_staves.insert(si);
                            }
                        }
                        if chord {
                            if let (Some((lsi, lvi, lei, _)), Some(p)) = (last_note, pitch) {
                                if lsi == si && lvi == vi {
                                    let ev = &mut ms[mi][lei];
                                    ev.pitches.push(p);
                                    ev.fingers.push(xml_finger(&el));
                                    ev.tie |= tie;
                                    ev.arpeggio = ev.arpeggio.or_else(|| xml_arpeggio(&el));
                                }
                            }
                            continue;
                        }
                        let tm = el.children().find(|c| c.has_tag_name("time-modification")).and_then(|c| Some((num_of(c, "actual-notes")? as u8, num_of(c, "normal-notes")? as u8)));
                        let marks: Vec<String> = el.descendants().filter(|c| c.has_tag_name("tuplet")).filter_map(|c| c.attribute("type").map(|s| s.to_string())).collect();
                        let tup = match tm {
                            Some((a, n)) if tuplet_ratio_supported(a, n) => {
                                let key = (si, vi);
                                let explicit_start = marks.iter().any(|s| s == "start");
                                let reuse = match groups.get(&key) {
                                    Some(g) => g.0 == a && g.1 == n && !explicit_start && (g.4 || g.3 < a as u32),
                                    None => false,
                                };
                                if !reuse {
                                    groups.insert(key, (a, n, start, 0, false));
                                }
                                let g = groups.get_mut(&key).unwrap();
                                if explicit_start {
                                    g.4 = true;
                                }
                                g.3 += 1;
                                let gs = g.2.max(0) as u32;
                                if marks.iter().any(|s| s == "stop") {
                                    groups.remove(&key);
                                }
                                Some((a, n, gs))
                            }
                            _ => {
                                groups.remove(&(si, vi));
                                None
                            }
                        };
                        let (lyrics, lyric_exts) = xml_lyrics(&el);
                        let raw_idx = ms[mi].len();
                        let mut adjust: Vec<Adjusted> = Vec::new();
                        let mut own = adjust_from(&el);
                        (own.size, own.bold, own.italic) = (0, None, None);
                        own.hidden = el.attribute("print-object") == Some("no");
                        (own.x, own.y) = (0, 0);
                        if !own.is_default() {
                            adjust.push(Adjusted { of: Target::Note, how: own });
                        }
                        for (of, there) in [(Target::Dynamic, pending_dyn.contains_key(&staff)), (Target::Text, pending_text.contains_key(&staff)), (Target::Expression, pending_expression.contains_key(&staff)), (Target::System, pending_system.contains_key(&staff))] {
                            if let Some(how) = pending_adjust.remove(&(staff, of)).filter(|a| there && !a.is_default()) {
                                adjust.push(Adjusted { of, how });
                            }
                        }
                        ms[mi].push(Raw { cross, adjust, start: start.max(0) as u32, ticks: dur.max(0) as u32, pitches: pitch.into_iter().collect(), rest: rest || pitch.is_none(), tie, tup, extras: Vec::new(), dynamic: pending_dyn.remove(&staff), articulations, lyrics, text: pending_text.remove(&staff), strings: Vec::new(), fingers: vec![xml_finger(&el)], figures: { let f = pending_figures.take(); if rest || pitch.is_none() { None } else { f } }, tech: xml_tech_of(&el), guitar: xml_guitar_of(&el), fermata: el.descendants().find(|c| c.has_tag_name("fermata")).and_then(|f| Fermata::from_xml(f.text().unwrap_or("").trim())), breath: el.descendants().find_map(|c| if c.has_tag_name("breath-mark") { Some(Breath::Comma) } else if c.has_tag_name("caesura") { Some(Breath::Caesura) } else { None }), grace: pending_grace.remove(&(staff, vi)).filter(|_| !rest && pitch.is_some()).unwrap_or_default(), arpeggio: xml_arpeggio(&el), tremolo: el.descendants().find(|c| c.has_tag_name("tremolo")).and_then(|t| {
                            let n = t.text()?.trim().parse::<u8>().ok().filter(|n| (1..=3).contains(n))?;
                            match t.attribute("type") {
                                Some("start") => Some(Tremolo::Pair(n)),
                                Some("stop") => None,
                                _ => Some(Tremolo::Single(n)),
                            }
                        }), system_text: pending_system.remove(&staff), expression: pending_expression.remove(&staff), stem: if own_file { text_of(el, "stem").and_then(|t| StemDir::from_name(&t)) } else { None }, beam: None, file_beam: if own_file { text_of(el, "beam") } else { None }, gliss: el.descendants().find(|c| c.has_tag_name("glissando") && c.attribute("type") == Some("start")).map(|g| if g.attribute("line-type") == Some("wavy") { Gliss::Wavy } else { Gliss::Straight }) });
                        for (verse, kind) in lyric_exts {
                            let key = (staff, vi, verse);
                            if kind == "start" {
                                lyric_open.insert(key, (mi, raw_idx));
                            } else if let Some(&(om, oi)) = lyric_open.get(&key) {
                                if let Some(l) = ms[om][oi].lyrics.iter_mut().find(|l| l.verse == verse) {
                                    l.extend_to = Some(SpPos { measure: mi, tick: (start + dur).max(0) as u32 });
                                }
                                if kind == "stop" {
                                    lyric_open.remove(&key);
                                }
                            }
                        }
                        last_note = Some((si, vi, ms[mi].len() - 1, start));
                    }
                    _ => {}
                }
            }
        }
        for (staff, vi, kind, a, b) in part_spans {
            if let Some(&si) = staff_index.get(&staff) {
                let how = line_adjusts.get(&(staff, kind, a.measure, a.tick)).copied().unwrap_or_default();
                staff_sp[si].push((vi, kind, a, b, 0, how));
            }
        }
        // Repeat signs go to every staff of the part; voltas to its first staff.
        for si in first_staff_idx..staves.len() {
            repeat_by_staff.entry(si).or_default().extend(part_repeats.iter().copied());
        }
        if staves.len() > first_staff_idx {
            for &(sm, em, mask) in &part_voltas {
                staff_sp[first_staff_idx].push((0, SpannerKind::Volta, SpPos { measure: sm, tick: 0 }, SpPos { measure: em + 1, tick: 0 }, mask, Adjust::default()));
            }
        }
        for (staff, si) in &staff_index {
            if let Some(marks) = clef_marks.remove(staff) {
                staff_clefs.insert(*si, marks);
            }
        }
        for si in first_staff_idx..staves.len() {
            if let Some(k0) = part_key0.filter(|&k| k != score.fifths) {
                let mut prev = k0;
                let mut changes = Vec::new();
                for (&mi, &f) in &part_changes {
                    if f != prev {
                        changes.push(KeyChange { measure: mi, fifths: f });
                        prev = f;
                    }
                }
                staff_key.insert(si, PartKey { fifths: k0, changes });
            }
            if let Some(t) = first_tr.or(part_clef_tr) {
                staff_tr.insert(si, t);
            }
            staff_changes.insert(si, changes.values().cloned().collect());
            if part_tab_only {
                staff_tab_only.insert(si);
            }
            if part_capo > 0 {
                staff_capo.insert(si, part_capo);
            }
            // hi-hat crosses and violin harmonics are not guitar techniques
            if part_tuning.is_none() || staves[si].3 {
                for raw in staves[si].4.iter_mut().flat_map(|v| v.iter_mut().flatten()) {
                    raw.guitar = Default::default();
                }
            }
            if let Some(tuning) = &part_tuning {
                staff_tab.insert(si, tuning.clone());
                if !tab_fx.is_empty() {
                    for (mi, ms) in staves[si].4.iter_mut().flat_map(|v| v.iter_mut().enumerate()) {
                        for raw in ms.iter_mut().filter(|r| !r.rest && r.guitar.is_default()) {
                            raw.guitar = tab_fx.get(&(mi, raw.start as i64)).copied().unwrap_or_default();
                        }
                    }
                }
                if !tab_techs.is_empty() {
                    for (mi, ms) in staves[si].4.iter_mut().flat_map(|v| v.iter_mut().enumerate()) {
                        for raw in ms.iter_mut().filter(|r| !r.rest && r.tech.is_none()) {
                            raw.tech = tab_techs.get(&(mi, raw.start as i64)).copied();
                        }
                    }
                }
                if !tab_strings.is_empty() {
                    for (mi, ms) in staves[si].4.iter_mut().flat_map(|v| v.iter_mut().enumerate()).map(|(mi, r)| (mi, r)) {
                        for raw in ms.iter_mut().filter(|r| !r.rest) {
                            let mut pairs: Vec<(Pitch, Option<u8>)> = raw.pitches.iter().map(|p| (*p, tab_strings.get(&(mi, raw.start as i64, p.midi())).copied())).collect();
                            pairs.sort_by_key(|(p, _)| (p.midi(), p.step));
                            pairs.dedup_by_key(|(p, _)| p.midi());
                            if !pairs.is_empty() && pairs.iter().all(|(_, s)| s.map_or(false, |s| s >= 1 && (s as usize) <= tuning.len())) {
                                raw.strings = pairs.iter().map(|(_, s)| s.unwrap()).collect();
                            }
                        }
                    }
                }
            }
        }
        max_measures = max_measures.max(mcount);
    }
    if dropped > 0 {
        warnings.push(format!("{dropped} notas de voces adicionales no se importaron (se admiten hasta 4 voces por pentagrama)."));
    }
    if staves.is_empty() {
        return Err("La partitura no contiene notas".into());
    }

    for si in perc_staves {
        staves[si].3 = true;
    }
    score.time = time_map.get(&0).copied().unwrap_or(TimeSig { num: 4, den: 4 });
    let mut prev = score.time;
    for (&mi, &ts) in &time_map {
        if mi > 0 && ts != prev {
            score.time_changes.push(TimeChange { measure: mi, time: ts });
            prev = ts;
        }
    }
    let mut prev_key = score.fifths;
    for (&mi, &f) in &key_map {
        if f != prev_key {
            score.key_changes.push(KeyChange { measure: mi, fifths: f });
            prev_key = f;
        }
    }
    harmony_chords.sort_by_key(|c| (c.measure, c.tick));
    harmony_chords.dedup_by_key(|c| (c.measure, c.tick));
    score.chords = harmony_chords;
    harmony_diagrams.sort_by_key(|d| (d.measure, d.tick));
    harmony_diagrams.dedup_by_key(|d| (d.measure, d.tick));
    score.diagrams = harmony_diagrams;
    if harmony_skipped > 0 {
        warnings.push(format!("{harmony_skipped} acordes con una calidad no reconocida (suspendidos, aumentados…) no se importaron."));
    }
    // A measure that goes past its signature keeps its length; a shorter one only when it says so, when it is the first
    // (a pick-up bar), or when MuseScore wrote the file: it always fills its measures, but does not mark every short one.
    let filled = root.descendants().any(|n| n.has_tag_name("software") && n.text().map_or(false, |t| t.contains("MuseScore")));
    for m in 0..max_measures {
        let (nominal, got) = (score.time_at(m).measure_ticks() as i64, reach.get(&m).copied().unwrap_or(0));
        let short = got > 0 && got < nominal && (m == 0 || filled || implicit.contains(&m));
        if (short || got > nominal) && got % MIN_TICKS as i64 == 0 && got <= crate::measures::MAX_MEASURE_TICKS as i64 {
            score.measure_lengths.push(MeasureLength { measure: m, ticks: got as u32 });
        }
    }
    score.set_tempo_marks(tempo_marks, max_measures);
    // straight at the start says nothing
    score.swing = swing_marks.into_iter().filter(|&((m, t), (unit, _))| m < max_measures && !((m, t) == (0, 0) && unit == 0)).map(|((measure, tick), (unit, ratio))| crate::swing::Swing { measure, tick, unit, ratio }).collect();
    score.numbering = numbering;
    score.page = xml_page(root);
    // the final barline of the last measure is the usual one
    score.barlines = barline_map.into_iter().filter(|&(m, k)| m < max_measures && !(k == Barline::Final && m + 1 == max_measures)).map(|(measure, kind)| BarlineMark { measure, kind }).collect();
    let lens: Vec<u32> = (0..max_measures).map(|i| score.measure_len(i)).collect();
    // "al Fine" or "al Coda" comes from the words of the jump, else from the markers the score has.
    nav_marks.sort_by_key(|&(m, k)| (m, k as u8));
    nav_marks.dedup();
    nav_jumps.sort();
    nav_jumps.dedup();
    let has = |k: Marker| nav_marks.iter().any(|&(_, x)| x == k);
    let jumps: Vec<(usize, Jump)> = nav_jumps
        .iter()
        .map(|(m, ds, words)| {
            let al_fine = words.contains("fine") || (!words.contains("coda") && has(Marker::Fine) && !has(Marker::ToCoda));
            let al_coda = !words.contains("fine") && (words.contains("coda") || (has(Marker::ToCoda) && !has(Marker::Fine)));
            let j = match (*ds, al_fine, al_coda) {
                (false, true, _) => Jump::DcAlFine,
                (false, _, true) => Jump::DcAlCoda,
                (false, _, _) => Jump::Dc,
                (true, true, _) => Jump::DsAlFine,
                (true, _, true) => Jump::DsAlCoda,
                (true, _, _) => Jump::Ds,
            };
            (*m, j)
        })
        .collect();
    for (si, (name, program, clef, perc, voices)) in staves.into_iter().enumerate() {
        let mut out = build_measures(&voices, max_measures, &lens);
        for (v, measures) in voices.iter().enumerate() {
            for (m, raws) in measures.iter().enumerate() {
                for r in raws {
                    if let Some(b) = &r.file_beam {
                        file_beams.insert((si, m, v, r.start), b.clone());
                    }
                }
            }
        }
        for (&m, &kind) in &breaks {
            if let Some(me) = out.get_mut(m) {
                me.layout_break = Some(kind);
            }
        }
        for (&m, text) in &rehearsals {

            if let Some(me) = out.get_mut(m) {
                me.rehearsal = Some(text.clone());
                me.rehearsal_adjust = rehearsal_adjusts.get(&m).copied().unwrap_or_default();
            }
        }
        for &(m, k) in &nav_marks {
            if let Some(me) = out.get_mut(m) {
                me.markers.push(k);
            }
        }
        for &(m, j) in &jumps {
            if let Some(me) = out.get_mut(m) {
                me.jump = Some(j);
            }
        }
        for &(m, is_start, times) in repeat_by_staff.get(&si).into_iter().flatten() {
            if let Some(me) = out.get_mut(m) {
                if is_start {
                    me.start_repeat = true;
                } else {
                    me.end_repeat = times;
                }
            }
        }
        let mut part = Part::new(name, clef, program, out);
        part.transpose = staff_tr.get(&si).copied();
        part.instrument_changes = staff_changes.remove(&si).unwrap_or_default();
        part.key = staff_key.get(&si).cloned();
        part.tuning = staff_tab.get(&si).cloned();
        part.capo = staff_capo.get(&si).copied().unwrap_or(0);
        part.tab_only = part.tuning.is_some() && staff_tab_only.contains(&si);
        part.spanners = staff_sp[si]
            .iter()
            .filter_map(|&(vi, kind, start, mut end, endings, adjust)| {
                // A hairpin that stops on a barline belongs to the measure it closes.
                if kind != SpannerKind::Slur && end.tick == 0 && end.measure > 0 {
                    end = SpPos { measure: end.measure - 1, tick: lens[end.measure - 1] };
                }
                let ok = vi < MAX_VOICES && start < end && end.measure < part.measures.len() && end.tick <= lens.get(end.measure).copied().unwrap_or(0);
                ok.then_some(Spanner { kind, voice: vi as u8, start, end, endings, adjust, part_adjust: Default::default() })
            })
            .collect();
        part.percussion = perc;
        part.joined = joined_staves.contains(&si);
        score.parts.push(part);
        if let Some(marks) = staff_clefs.remove(&si).filter(|_| !perc) {
            let pi = score.parts.len() - 1;
            score.set_clef_marks(pi, marks);
        }
    }
    score.unify_instruments();
    score.drop_lost_crosses();
    // volume (percentage) and pan (degrees) of the part list
    for sp in root.descendants().filter(|n| n.has_tag_name("score-part")) {
        let Some(&at) = sp.attribute("id").and_then(|id| first_staves.get(id)) else { continue };
        let Some(midi) = sp.descendants().find(|n| n.has_tag_name("midi-instrument")) else { continue };
        let value = |tag: &str| text_of(midi, tag).and_then(|t| t.trim().parse::<f64>().ok());
        if at >= score.parts.len() {
            continue;
        }
        for k in score.instrument_staves(at) {
            if let Some(v) = value("volume") {
                score.parts[k].volume = (v * 127.0 / 100.0).round().clamp(0.0, 127.0) as u8;
            }
            if let Some(v) = value("pan") {
                score.parts[k].pan = (64.0 + v * 63.0 / 90.0).round().clamp(0.0, 127.0) as u8;
            }
        }
    }
    for (from, to, group) in xml_groups(&root, &first_staves) {
        let _ = score.set_group(from, to, Some(group));
    }
    score.unify_repeats();
    score.set_file_beams(&file_beams);
    Ok(ImportReport { score, warnings })
}

// --------------------------------------------------------- MIDI import

/// Import MusicXML given as bytes: plain text or compressed (`.mxl`, a zip whose `META-INF/container.xml`
/// names the score file; this is what Audiveris writes).
pub fn import_musicxml_bytes(bytes: &[u8]) -> Result<ImportReport, String> {
    use std::io::Read;
    if !bytes.starts_with(b"PK") {
        return import_musicxml(&String::from_utf8_lossy(bytes));
    }
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| format!("Archivo .mxl inválido: {e}"))?;
    let names: Vec<String> = zip.file_names().filter_map(|n| n.ok().map(|c| c.into_owned())).collect();
    let mut root: Option<String> = None;
    if let Ok(mut f) = zip.by_name("META-INF/container.xml") {
        let mut s = String::new();
        if f.read_to_string(&mut s).is_ok() {
            if let Ok(doc) = roxmltree::Document::parse(&s) {
                root = doc.descendants().filter(|n| n.has_tag_name("rootfile")).filter_map(|n| n.attribute("full-path")).next().map(str::to_string);
            }
        }
    }
    let is_score = |n: &&String| {
        let l = n.to_lowercase();
        !l.starts_with("meta-inf/") && (l.ends_with(".xml") || l.ends_with(".musicxml"))
    };
    let name = root.filter(|r| names.contains(r)).or_else(|| names.iter().find(is_score).cloned()).ok_or("El .mxl no contiene ninguna partitura")?;
    let mut text = String::new();
    zip.by_name(&name).map_err(|e| e.to_string())?.read_to_string(&mut text).map_err(|e| format!("No se pudo leer {name}: {e}"))?;
    import_musicxml(&text)
}

/// Import a Standard MIDI File. Notes are quantized to 16th notes; each (track, channel)
/// becomes one part with a single voice (overlapping notes are cut at the next onset).
pub fn import_midi(bytes: &[u8]) -> Result<ImportReport, String> {
    use midly::{MetaMessage, MidiMessage, Smf, Timing, TrackEventKind};
    use std::collections::BTreeMap;

    const GRID: u32 = 120;
    const MAX_MEASURES: u32 = 1000;

    let smf = Smf::parse(bytes).map_err(|e| format!("MIDI inválido: {e}"))?;
    let tpq = match smf.header.timing {
        Timing::Metrical(t) => u32::from(t.as_int()).max(1),
        Timing::Timecode(..) => return Err("MIDI con temporización SMPTE no soportado".into()),
    };
    let scale = |t: u64| -> u32 { ((t * PPQ as u64 + tpq as u64 / 2) / tpq as u64) as u32 };

    let mut warnings = Vec::new();
    let mut score = Score::new("MIDI importado", TimeSig { num: 4, den: 4 }, 0, 1);
    score.parts.clear();
    let mut got_key = false;
    let mut tempo_events: Vec<(u32, u32)> = Vec::new();
    let mut ts_events: Vec<(u32, TimeSig)> = Vec::new();
    let mut key_events: Vec<(u32, i8)> = Vec::new();

    struct Stream {
        name: String,
        program: u8,
        percussion: bool,
        channel: u8,
        notes: Vec<(u32, u32, u8)>, // start, end (ticks @ PPQ), key
    }
    let mut streams: Vec<Stream> = Vec::new();

    for (ti, track) in smf.tracks.iter().enumerate() {
        let mut t: u64 = 0;
        let mut track_name = String::new();
        let mut by_ch: BTreeMap<u8, usize> = BTreeMap::new();
        let mut open: std::collections::HashMap<(u8, u8), Vec<u32>> = Default::default();
        for ev in track {
            t += ev.delta.as_int() as u64;
            match ev.kind {
                TrackEventKind::Meta(MetaMessage::TrackName(n)) if track_name.is_empty() => {
                    track_name = String::from_utf8_lossy(n).trim().to_string();
                }
                TrackEventKind::Meta(MetaMessage::Tempo(us)) => {
                    let us = us.as_int().max(1);
                    tempo_events.push((scale(t), ((60_000_000.0 / us as f64).round() as u32).clamp(20, 300)));
                }
                TrackEventKind::Meta(MetaMessage::TimeSignature(n, d, _, _)) => {
                    let den = 1u32 << d.min(5);
                    if n > 0 && n <= 32 && matches!(den, 1 | 2 | 4 | 8 | 16) {
                        ts_events.push((scale(t), TimeSig { num: n as u32, den }));
                    }
                }
                TrackEventKind::Meta(MetaMessage::KeySignature(sf, _)) => {
                    if !got_key {
                        score.fifths = sf.clamp(-7, 7);
                        got_key = true;
                    } else {
                        key_events.push((scale(t), sf.clamp(-7, 7)));
                    }
                }
                TrackEventKind::Midi { channel, message } => {
                    let ch = channel.as_int();
                    let stream = |streams: &mut Vec<Stream>, by_ch: &mut BTreeMap<u8, usize>| -> usize {
                        *by_ch.entry(ch).or_insert_with(|| {
                            let name = if ch == 9 {
                                "Percusión".to_string()
                            } else if track_name.is_empty() {
                                format!("Instrumento {}", streams.len() + 1)
                            } else {
                                track_name.clone()
                            };
                            streams.push(Stream { name, program: 0, percussion: ch == 9, channel: ch, notes: Vec::new() });
                            streams.len() - 1
                        })
                    };
                    match message {
                        MidiMessage::ProgramChange { program } => {
                            let i = stream(&mut streams, &mut by_ch);
                            if streams[i].notes.is_empty() {
                                streams[i].program = program.as_int();
                            }
                        }
                        MidiMessage::NoteOn { key, vel } if vel.as_int() > 0 => {
                            open.entry((ch, key.as_int())).or_default().push(scale(t));
                        }
                        MidiMessage::NoteOn { key, .. } | MidiMessage::NoteOff { key, .. } => {
                            if let Some(start) = open.get_mut(&(ch, key.as_int())).and_then(|v| if v.is_empty() { None } else { Some(v.remove(0)) }) {
                                let i = stream(&mut streams, &mut by_ch);
                                streams[i].notes.push((start, scale(t), key.as_int()));
                            }
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        let _ = ti;
    }
    streams.retain(|s| !s.notes.is_empty());
    if streams.is_empty() {
        return Err("El archivo MIDI no contiene notas".into());
    }

    // Time signatures: the first sets the initial one; later ones must fall on a barline.
    ts_events.sort_by_key(|e| e.0);
    let mut cur = TimeSig { num: 4, den: 4 };
    let mut skip = 0;
    if ts_events.first().map_or(false, |e| e.0 == 0) {
        cur = ts_events[0].1;
        skip = 1;
    }
    score.time = cur;
    let (mut bound, mut bar) = (0u32, 0usize);
    let mut misaligned = 0;
    for &(tick, ts) in &ts_events[skip..] {
        while bound + cur.measure_ticks() <= tick {
            bound += cur.measure_ticks();
            bar += 1;
        }
        if ts == cur {
            continue;
        }
        if bound == tick {
            score.time_changes.push(TimeChange { measure: bar, time: ts });
            cur = ts;
        } else {
            misaligned += 1;
        }
    }
    if misaligned > 0 {
        warnings.push(format!("{misaligned} cambio(s) de compás no coinciden con una barra de compás y se ignoraron."));
    }
    // Key changes: they apply from the barline at or after their tick (a change in mid-bar cannot be written).
    key_events.sort_by_key(|e| e.0);
    key_events.dedup();
    let (mut cur_key, mut mid_bar) = (score.fifths, 0usize);
    for &(tick, f) in &key_events {
        if f == cur_key {
            continue;
        }
        let (m, off) = score.locate(tick);
        let m = if off == 0 {
            m
        } else {
            mid_bar += 1;
            m + 1
        };
        if m > 0 {
            score.set_key_at(m, f);
            cur_key = f;
        }
    }
    if mid_bar > 0 {
        warnings.push(format!("{mid_bar} cambio(s) de tonalidad caen a mitad de compás y se pasaron al compás siguiente."));
    }
    let q = |t: u32| ((t + GRID / 2) / GRID) * GRID;
    let mlen = score.time.measure_ticks();
    let limit = MAX_MEASURES * mlen;
    let mut truncated = false;
    // Compound meters (6/8, 12/8...) divide the beat in three on their own: no tuplet detection there.
    let simple_meter = score.time.den != 8 && score.time_changes.iter().all(|c| c.time.den != 8);
    // a constant meter in whole beats lets the importer look for septuplets that span two beats
    let bar_beats = (score.time_changes.is_empty() && mlen % PPQ == 0).then_some(mlen / PPQ);
    let (mut tuplet_count, mut voice_extra, mut hand_splits, mut dropped) = ([0usize; 4], 0usize, 0usize, false);

    // consecutive tracks with the same name and channel are the staves of one instrument
    let mut previous: Option<(&str, u8)> = None;
    for s in &streams {
        let first_of_stream = score.parts.len();
        let same_instrument = !s.percussion && previous == Some((s.name.as_str(), s.channel));
        previous = (!s.percussion).then_some((s.name.as_str(), s.channel));
        let mean = s.notes.iter().map(|n| n.2 as u32).sum::<u32>() / s.notes.len() as u32;
        if s.percussion {
            // Drum hits are short and need neither tuplets nor voices.
            let mut onsets: BTreeMap<u32, Vec<(u8, u32)>> = BTreeMap::new();
            for &(st, en, key) in &s.notes {
                let qs = q(st);
                let qe = q(en).max(qs + GRID);
                if qs >= limit {
                    truncated = true;
                    continue;
                }
                onsets.entry(qs).or_default().push((key, qe.min(limit) - qs));
            }
            let mut part = Part::new(s.name.clone(), Clef::Treble, s.program, vec![Measure::empty(mlen)]);
            part.percussion = true;
            score.parts.push(part);
            let pi = score.parts.len() - 1;
            let starts: Vec<u32> = onsets.keys().copied().collect();
            for (i, st) in starts.iter().enumerate() {
                let group = &onsets[st];
                let mut dur = group.iter().map(|g| g.1).min().unwrap_or(GRID);
                if let Some(next) = starts.get(i + 1) {
                    dur = dur.min(next - st);
                }
                let sharps = score.key_at(score.locate(*st).0) >= 0;
                let pitches: Vec<Pitch> = group.iter().map(|g| Pitch::from_midi(g.0 as i32, sharps)).collect();
                score.put_abs(pi, *st, dur.max(GRID), &pitches).map_err(|e| e.to_string())?;
            }
            continue;
        }
        // Groups of 3, 5 or 6 notes per beat are detected from the onsets and written as tuplets.
        let starts: Vec<f64> = s.notes.iter().map(|n| n.0 as f64).collect();
        let tuplets = if simple_meter { crate::quantize::detect_tuplet_beats_ext(&starts, true, bar_beats) } else { Default::default() };
        for &v in tuplets.values() {
            match v {
                3 => tuplet_count[0] += 1,
                5 => tuplet_count[1] += 1,
                7 | 70 => tuplet_count[3] += 1,
                71 => {}
                _ => tuplet_count[2] += 1,
            }
        }
        let mut notes: Vec<crate::quantize::Q> = Vec::new();
        for &(st, en, key) in &s.notes {
            let qs = crate::quantize::snap(st as f64, &tuplets);
            if qs >= limit {
                truncated = true;
                continue;
            }
            let qe = crate::quantize::snap(en as f64, &tuplets).max(qs + crate::quantize::slot_ticks(qs / PPQ, &tuplets));
            notes.push(crate::quantize::Q { s: qs, e: qe.min(limit), pitch: key });
        }
        // A legato overlap of up to one sixteenth is a performance detail, not a second voice.
        let mut onset_list: Vec<u32> = notes.iter().map(|n| n.s).collect();
        onset_list.sort_unstable();
        onset_list.dedup();
        for n in &mut notes {
            if let Some(&next) = onset_list.get(onset_list.partition_point(|&o| o <= n.s)) {
                if n.e > next && n.e - next <= GRID {
                    n.e = next;
                }
            }
        }
        // A wide range in one track (a piano) goes to two staves, split at middle C.
        let low = notes.iter().filter(|n| n.pitch < 60).count();
        let high = notes.len() - low;
        let hands = low.min(high) >= 4 && low.min(high) * 12 >= notes.len();
        let staves: Vec<(String, Clef, Vec<crate::quantize::Q>)> = if hands {
            hand_splits += 1;
            vec![
                (s.name.clone(), Clef::Treble, notes.iter().copied().filter(|n| n.pitch >= 60).collect()),
                (s.name.clone(), Clef::Bass, notes.iter().copied().filter(|n| n.pitch < 60).collect()),
            ]
        } else {
            vec![(s.name.clone(), if mean < 57 { Clef::Bass } else { Clef::Treble }, notes)]
        };
        for (name, clef, staff_notes) in staves {
            let mut part = Part::new(name, clef, s.program, vec![Measure::empty(mlen)]);
            part.percussion = false;
            score.parts.push(part);
            let pi = score.parts.len() - 1;
            dropped |= crate::quantize::place_staff(&mut score, pi, staff_notes, 4, GRID, false, &tuplets);
            voice_extra += score.parts[pi].measures.iter().map(|m| m.voices.iter().filter(|v| !v.is_empty()).count()).max().unwrap_or(0);
            score.parts[pi].joined = if pi == first_of_stream { same_instrument } else { true };
        }
    }
    let max_len = score.parts.iter().map(|p| p.measures.len()).max().unwrap_or(1);
    let score_lens: Vec<u32> = (0..max_len).map(|i| score.measure_len(i)).collect();
    for p in &mut score.parts {
        while p.measures.len() < max_len {
            let l = score_lens.get(p.measures.len()).copied().unwrap_or(mlen);
            p.measures.push(Measure::empty(l));
        }
    }
    if truncated {
        warnings.push(format!("El archivo se recortó a {MAX_MEASURES} compases."));
    }
    if dropped {
        warnings.push("Algunas notas no pudieron colocarse y se omitieron.".into());
    }
    let kinds: Vec<String> = [(tuplet_count[0], "tresillos"), (tuplet_count[1], "quintillos"), (tuplet_count[2], "seisillos"), (tuplet_count[3], "septillos")]
        .iter()
        .filter(|(n, _)| *n > 0)
        .map(|(n, name)| format!("{n} pulsos de {name}"))
        .collect();
    if !kinds.is_empty() {
        warnings.push(format!("Se detectaron grupos irregulares y se escribieron como tales: {}.", kinds.join(", ")));
    }
    if voice_extra > 0 {
        warnings.push("Las notas que suenan a la vez con distinta duración se repartieron en voces (hasta 4 por pentagrama).".into());
    }
    if hand_splits > 0 {
        warnings.push(format!("{hand_splits} pista(s) con un registro amplio se dividieron en dos pentagramas (mano derecha e izquierda, corte en do central)."));
    }
    warnings.push("Las notas se cuantizaron a semicorcheas (y a tercios, quintos o sextos de negra en los grupos irregulares); la percusión (canal 10) se importa como pentagrama de percusión.".into());
    // Tempo: the first mark is the initial tempo; later ones are changes. A recording of a performance can have
    // hundreds: they sound but are not printed.
    tempo_events.sort_by_key(|e| e.0);
    if let Some(&(_, first)) = tempo_events.first() {
        let mut changes: Vec<(u32, u32)> = vec![(0, first)];
        for &(tick, bpm) in &tempo_events[1..] {
            let tick = ((tick + GRID / 2) / GRID) * GRID;
            if changes.last().map_or(false, |c| c.0 == tick) {
                changes.pop();
            }
            if changes.last().map_or(true, |c| c.1 != bpm) {
                changes.push((tick, bpm));
            }
        }
        let silent = changes.len() > 33;
        if silent {
            warnings.push(format!("{} cambios de tempo: se aplican al reproducir pero no se escriben en la partitura.", changes.len() - 1));
        }
        let measures = score.parts.iter().map(|p| p.measures.len()).max().unwrap_or(0);
        let marks: Vec<((usize, u32), (u32, bool))> = changes.iter().map(|&(tick, bpm)| (score.locate(tick), (bpm, silent && tick > 0))).collect();
        score.set_tempo_marks(marks, measures);
    }
    Ok(ImportReport { score, warnings })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn midi_export_import_roundtrip() {
        let mut s = Score::new("x", TimeSig { num: 3, den: 4 }, 0, 2);
        s.tempo = 80;
        let p = |step, octave| Pitch { step, alter: 0, octave };
        s.put_note(0, 0, 0, 0, 480, vec![p(0, 4), p(2, 4)]).unwrap();
        s.put_note(0, 0, 0, 480, 240, vec![p(4, 4)]).unwrap();
        s.put_note(0, 0, 0, 1200, 480, vec![p(5, 4)]).unwrap(); // tied across the barline
        s.parts[0].program = 40;
        let r = import_midi(&export_midi(&s)).unwrap();
        assert_eq!(r.score.tempo, 80);
        assert_eq!(r.score.time, s.time);
        assert_eq!(r.score.parts.len(), 1);
        assert_eq!(r.score.parts[0].program, 40);
        assert_eq!(sounds(&r.score), sounds(&s));
    }

    /// Sounds without the part index, sorted: the same notes wherever the importer put them.
    fn flat(s: &Score) -> Vec<(u32, u32, i32)> {
        let mut v: Vec<_> = sounds(s).iter().map(|x| (x.start, x.ticks, x.midi)).collect();
        v.sort();
        v
    }

    #[test]
    fn compressed_musicxml_mxl_is_read() {
        use std::io::Write;
        let xml = include_str!("../../../../samples/demo.musicxml");
        let mut buf = Vec::new();
        {
            let mut z = zip::ZipWriter::new(std::io::Cursor::new(&mut buf));
            let o = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
            z.start_file("META-INF/container.xml", o).unwrap();
            z.write_all(b"<?xml version=\"1.0\"?><container><rootfiles><rootfile full-path=\"obra/demo.xml\"/></rootfiles></container>").unwrap();
            z.start_file("obra/demo.xml", o).unwrap();
            z.write_all(xml.as_bytes()).unwrap();
            z.finish().unwrap();
        }
        let a = import_musicxml_bytes(&buf).unwrap().score;
        let b = import_musicxml(xml).unwrap().score;
        assert_eq!(a.parts[0].measures, b.parts[0].measures);
        // plain text goes through the same function, and garbage is an error
        assert_eq!(import_musicxml_bytes(xml.as_bytes()).unwrap().score.parts.len(), b.parts.len());
        assert!(import_musicxml_bytes(b"PK nope").is_err());
    }

    #[test]
    fn midi_import_writes_triplets_as_tuplets() {
        let p = |m: i32| Pitch::from_midi(m, true);
        let mut s = Score::new("t", TimeSig { num: 4, den: 4 }, 0, 1);
        // eight beats of eighth-note triplets alternating with quarter notes, then plain eighths
        for b in 0..8u32 {
            if b % 2 == 0 {
                let items: Vec<(u32, u32, Vec<Pitch>, bool)> = (0..3).map(|k| (k, 1, vec![p(72 + k as i32 + b as i32)], false)).collect();
                s.put_triplet_beat(0, 0, b * 480, &items).unwrap();
            } else {
                s.put_abs(0, b * 480, 480, &[p(70)]).unwrap();
            }
        }
        for k in 0..4u32 {
            s.put_abs(0, 3840 + k * 240, 240, &[p(74 + k as i32)]).unwrap();
        }
        let r = import_midi(&export_midi(&s)).unwrap();
        assert_eq!(flat(&r.score), flat(&s));
        let evs = &r.score.parts[0].measures[0].events;
        assert!(evs.iter().filter(|e| e.tuplet.is_some()).count() == 6, "{:?}", evs.iter().map(|e| (e.start, e.ticks, e.tuplet.is_some())).collect::<Vec<_>>());
        assert!(evs.iter().filter(|e| e.tuplet.is_some()).all(|e| e.ticks == 160 && e.tuplet.map_or(false, |t| t.actual == 3 && t.normal == 2)));
        assert!(r.score.parts[0].measures[2].events.iter().all(|e| e.tuplet.is_none()), "plain eighths stay plain");
        assert!(r.warnings.iter().any(|w| w.contains("tresillos")), "{:?}", r.warnings);
    }

    #[test]
    fn midi_import_writes_septuplets_as_7_to_4_groups() {
        let p = |m: i32| Pitch::from_midi(m, true);
        let mut s = Score::new("s", TimeSig { num: 4, den: 4 }, 0, 1);
        // the 7:4 group of a quarter note, eight times, then plain quarters
        for b in 0..8u32 {
            let items: Vec<(u32, u32, Vec<Pitch>, bool)> = (0..7).map(|k| (k, 1, vec![p(60 + ((b * 7 + k) % 12) as i32)], false)).collect();
            s.put_tuplet_beat(0, 0, b * 480, 7, &items).unwrap();
        }
        for b in 8..12u32 {
            s.put_abs(0, b * 480, 480, &[p(67)]).unwrap();
        }
        let r = import_midi(&export_midi(&s)).unwrap();
        assert_eq!(flat(&r.score), flat(&s));
        let evs = &r.score.parts[0].measures[0].events;
        assert_eq!(evs.iter().filter(|e| e.tuplet.map_or(false, |t| t.actual == 7 && t.normal == 4)).count(), 28);
        assert_eq!(evs[..7].iter().map(|e| e.start).collect::<Vec<_>>(), vec![0, 69, 137, 206, 274, 343, 411]);
        assert!(r.warnings.iter().any(|w| w.contains("septillos")), "{:?}", r.warnings);
        assert!(r.score.parts[0].measures[2].events.iter().all(|e| e.tuplet.is_none()));
    }

    #[test]
    fn tablature_roundtrips_through_musicxml_and_reads_a_tab_staff() {
        let p = |m: i32| Pitch::from_midi(m, true);
        let mut s = Score::new("t", TimeSig { num: 4, den: 4 }, 0, 1);
        s.parts[0].tuning = Some(crate::tab::GUITAR.to_vec());
        s.put_note(0, 0, 0, 0, 480, vec![p(52)]).unwrap(); // automatic: D string, fret 2
        s.put_note(0, 0, 0, 480, 480, vec![p(52)]).unwrap();
        s.set_string(0, 0, 0, 480, 52, 5).unwrap(); // pinned to the A string, fret 7
        s.put_note(0, 0, 0, 960, 960, vec![p(40), p(55), p(64)]).unwrap();
        let xml = export_musicxml(&s);
        assert!(xml.contains("<string>4</string><fret>2</fret>") && xml.contains("<string>5</string><fret>7</fret>"), "{xml}");
        assert!(xml.contains("<staff-tuning line=\"1\"><tuning-step>E</tuning-step><tuning-octave>2</tuning-octave>"));
        let back = import_musicxml(&xml).unwrap().score;
        assert_eq!(back.parts[0].tuning, s.parts[0].tuning);
        assert_eq!(back.tab_positions(0, 0), s.tab_positions(0, 0));
        assert_eq!(back.parts[0].measures[0].events[1].strings, vec![5]);
        // a guitar written with a second TAB staff (as MuseScore exports it) is one part with its strings
        let r = import_musicxml(include_str!("../../../../samples/tablatura.musicxml")).unwrap();
        assert_eq!(r.score.parts.len(), 1, "the TAB staff is not a part of its own");
        let part = &r.score.parts[0];
        assert_eq!(part.tuning.as_deref(), Some(&crate::tab::GUITAR[..]));
        // the 8vb clef of the guitar is shown as a written octave above the sound; the pitches stay the sounding ones
        assert_eq!(part.transpose, Some(Transpose { diatonic: -7, chromatic: -12 }));
        assert!(matches!(&part.measures[0].events[0].content, Content::Note { pitches, .. } if pitches[0].midi() == 52));
        let pos = r.score.tab_positions(0, 0);
        assert_eq!(pos[&(0, 0)], vec![Some(crate::tab::Fret { string: 5, fret: 7 })]);
        assert_eq!(pos[&(0, 480)], vec![Some(crate::tab::Fret { string: 3, fret: 0 })]);
        assert_eq!(part.measures[0].events[0].strings, vec![5]);
    }

    #[test]
    fn a_tablature_only_part_survives_musicxml_and_musescore() {
        let p = |m: i32| Pitch::from_midi(m, true);
        let mut s = Score::new("t", TimeSig { num: 4, den: 4 }, 0, 1);
        s.parts[0].tuning = Some(crate::tab::GUITAR.to_vec());
        s.parts[0].tab_only = true;
        s.put_note(0, 0, 0, 0, 480, vec![p(52)]).unwrap();
        s.put_note(0, 0, 0, 480, 480, vec![p(52)]).unwrap();
        s.set_string(0, 0, 0, 480, 52, 5).unwrap();
        let xml = export_musicxml(&s);
        assert!(xml.contains("<sign>TAB</sign>"));
        let back = import_musicxml(&xml).unwrap().score;
        assert_eq!(back.parts.len(), 1);
        assert!(back.parts[0].tab_only && back.parts[0].tuning.is_some());
        assert_eq!(back.tab_positions(0, 0), s.tab_positions(0, 0));
        let ms = crate::mscx::import_mscx(&crate::mscx_write::export_mscx(&s)).unwrap().score;
        assert_eq!(ms.parts.len(), 1, "no standard staff is written");
        assert!(ms.parts[0].tab_only);
        assert_eq!(ms.tab_positions(0, 0), s.tab_positions(0, 0));
        // the standard staff next to a tab staff stays a "both" part
        let both = import_musicxml(include_str!("../../../../samples/tablatura.musicxml")).unwrap().score;
        assert!(!both.parts[0].tab_only);
    }

    #[test]
    fn ties_of_a_transposing_instrument_are_written_to_musicxml() {
        let p = |m: i32| Pitch::from_midi(m, true);
        let mut s = Score::new("t", TimeSig { num: 4, den: 4 }, 0, 1);
        s.parts[0].transpose = Some(Transpose { diatonic: -7, chromatic: -12 });
        s.put_note(0, 0, 0, 0, 480, vec![p(52)]).unwrap();
        s.put_note(0, 0, 0, 480, 480, vec![p(52)]).unwrap();
        s.toggle_tie(0, 0, 0, 0).unwrap();
        let xml = export_musicxml(&s);
        assert!(xml.contains("<tie type=\"start\"/>") && xml.contains("<tie type=\"stop\"/>"), "{xml}");
        let back = import_musicxml(&xml).unwrap().score;
        assert!(matches!(back.parts[0].measures[0].events[0].content, Content::Note { tie: true, .. }));
    }

    #[test]
    fn key_changes_survive_musicxml_even_in_a_transposing_part() {
        let p = |m: i32| Pitch::from_midi(m, true);
        let mut s = Score::new("k", TimeSig { num: 4, den: 4 }, 0, 4);
        s.add_part("Clarinete", Clef::Treble, 71, false);
        s.parts[1].transpose = Some(Transpose { diatonic: -1, chromatic: -2 });
        s.put_note(0, 0, 0, 0, 1920, vec![p(60)]).unwrap();
        s.set_key_at(2, 2);
        s.set_key_at(3, -3);
        let xml = export_musicxml(&s);
        // the clarinet in B flat reads two sharps more than the concert key
        assert!(xml.contains("<fifths>4</fifths>") && xml.contains("<fifths>-1</fifths>"), "{xml}");
        let back = import_musicxml(&xml).unwrap().score;
        assert_eq!((back.fifths, back.key_changes.clone()), (0, vec![KeyChange { measure: 2, fifths: 2 }, KeyChange { measure: 3, fifths: -3 }]));
    }

    #[test]
    fn key_changes_survive_midi_and_set_the_spelling() {
        let mut s = Score::new("k", TimeSig { num: 4, den: 4 }, 0, 4);
        s.set_key_at(2, -3);
        for m in 0..4 {
            s.put_note(0, 0, m, 0, 1920, vec![Pitch::from_midi(70, m < 2)]).unwrap();
        }
        let back = import_midi(&export_midi(&s)).unwrap().score;
        assert_eq!((back.fifths, back.key_changes.clone()), (0, vec![KeyChange { measure: 2, fifths: -3 }]));
        let first = |m: usize| match &back.parts[0].measures[m].events[0].content {
            Content::Note { pitches, .. } => (pitches[0].step, pitches[0].alter),
            _ => panic!("not a note"),
        };
        assert_eq!(first(0), (5, 1), "A sharp in C major");
        assert_eq!(first(3), (6, -1), "B flat once the key has three flats");
    }

    #[test]
    fn key_changes_come_from_any_part_when_the_first_has_none() {
        let part = |id: &str, name: &str, key0: i32, key1: Option<i32>| {
            let attr = key1.map_or(String::new(), |k| format!("<attributes><key><fifths>{k}</fifths></key></attributes>"));
            format!(
                "<part id=\"{id}\"><measure number=\"1\"><attributes><divisions>1</divisions><key><fifths>{key0}</fifths></key><time><beats>4</beats><beat-type>4</beat-type></time><clef><sign>G</sign><line>2</line></clef></attributes><note><pitch><step>C</step><octave>5</octave></pitch><duration>4</duration><type>whole</type></note></measure><measure number=\"2\">{attr}<note><pitch><step>C</step><octave>5</octave></pitch><duration>4</duration><type>whole</type></note></measure></part><!--{name}-->"
            )
        };
        let wrap = |a: String, b: String| format!("<score-partwise version=\"3.1\"><part-list><score-part id=\"P1\"><part-name>Uno</part-name></score-part><score-part id=\"P2\"><part-name>Dos</part-name></score-part></part-list>{a}{b}</score-partwise>");
        // only the second part writes the change
        let r = import_musicxml(&wrap(part("P1", "uno", 0, None), part("P2", "dos", 0, Some(2)))).unwrap();
        assert_eq!(r.score.key_changes, vec![KeyChange { measure: 1, fifths: 2 }]);
        assert!(!r.warnings.iter().any(|w| w.contains("tonalidad")));
        // the first one to write a change wins
        let r = import_musicxml(&wrap(part("P1", "uno", 0, Some(1)), part("P2", "dos", 0, Some(2)))).unwrap();
        assert_eq!(r.score.key_changes, vec![KeyChange { measure: 1, fifths: 1 }]);
        // a part that starts in another key keeps its own, changes included, and the score's key is untouched
        let r = import_musicxml(&wrap(part("P1", "uno", 0, None), part("P2", "dos", 3, Some(4)))).unwrap();
        assert!(r.score.key_changes.is_empty() && r.score.fifths == 0);
        assert_eq!(r.score.parts[1].key, Some(PartKey { fifths: 3, changes: vec![KeyChange { measure: 1, fifths: 4 }] }));
        assert!(r.score.parts[0].key.is_none() && !r.warnings.iter().any(|w| w.contains("tonalidad")));
        // and it is written back the same way
        let back = import_musicxml(&export_musicxml(&r.score)).unwrap().score;
        assert_eq!((back.fifths, back.parts[1].key.clone()), (0, r.score.parts[1].key.clone()));
    }

    #[test]
    fn guitar_techniques_survive_musicxml() {
        let p = |m: i32| Pitch::from_midi(m, true);
        let mut s = Score::new("t", TimeSig { num: 4, den: 4 }, 0, 1);
        s.parts[0].tuning = Some(crate::tab::GUITAR.to_vec());
        s.parts[0].tab_only = true;
        // hammer-on (up), pull-off (down), slide, bend of a tone, and a plain note
        for (i, m) in [52, 54, 52, 57, 59].iter().enumerate() {
            s.put_note(0, 0, 0, i as u32 * 360, 360, vec![p(*m)]).unwrap();
        }
        s.set_tech(0, 0, 0, 0, Some(Tech::Hammer)).unwrap();
        s.set_tech(0, 0, 0, 360, Some(Tech::Hammer)).unwrap();
        s.set_tech(0, 0, 0, 720, Some(Tech::Slide)).unwrap();
        s.set_tech(0, 0, 0, 1080, Some(Tech::Bend(2))).unwrap();
        let xml = export_musicxml(&s);
        assert!(xml.contains("<hammer-on type=\"start\" number=\"1\">H</hammer-on>"), "{xml}");
        assert!(xml.contains("<pull-off type=\"start\" number=\"1\">P</pull-off>"), "{xml}");
        assert!(xml.contains("<hammer-on type=\"stop\"") && xml.contains("<pull-off type=\"stop\"") && xml.contains("<slide type=\"stop\""), "{xml}");
        assert!(xml.contains("<bend><bend-alter>2</bend-alter></bend>"), "{xml}");
        let back = import_musicxml(&xml).unwrap().score;
        let techs: Vec<Option<Tech>> = back.parts[0].measures[0].events.iter().filter(|e| matches!(e.content, Content::Note { .. })).map(|e| e.tech).collect();
        assert_eq!(techs, vec![Some(Tech::Hammer), Some(Tech::Hammer), Some(Tech::Slide), Some(Tech::Bend(2)), None]);
        // the same technique again removes it, and a rest cannot carry one
        s.set_tech(0, 0, 0, 0, Some(Tech::Hammer)).unwrap();
        assert_eq!(s.parts[0].measures[0].events[0].tech, None);
        s.set_tech(0, 0, 0, 0, Some(Tech::Bend(9))).unwrap();
        assert_eq!(s.parts[0].measures[0].events[0].tech, Some(Tech::Bend(4)), "bends are limited to two tones");
    }

    #[test]
    fn midi_import_writes_two_beat_septuplets() {
        let p = |m: i32| Pitch::from_midi(m, true);
        let mut s = Score::new("s", TimeSig { num: 4, den: 4 }, 0, 1);
        // a 7:4 of eighths over two beats, three times, with plain quarters around them
        for (i, b) in [0u32, 2, 4].iter().enumerate() {
            let items: Vec<(u32, u32, Vec<Pitch>, bool)> = (0..7).map(|k| (k, 1, vec![p(60 + (i as u32 * 7 + k) as i32 % 12)], false)).collect();
            s.put_tuplet_group(0, 0, b * 480, 2, 7, &items).unwrap();
        }
        for b in 6..12u32 {
            s.put_abs(0, b * 480, 480, &[p(67)]).unwrap();
        }
        let r = import_midi(&export_midi(&s)).unwrap();
        assert_eq!(flat(&r.score), flat(&s));
        let evs = &r.score.parts[0].measures[0].events;
        assert_eq!(evs.iter().filter(|e| e.tuplet.map_or(false, |t| t.actual == 7 && t.normal == 4)).count(), 14);
        assert!(r.warnings.iter().any(|w| w.contains("septillos")), "{:?}", r.warnings);
        assert!(r.score.parts[0].measures[2].events.iter().all(|e| e.tuplet.is_none()));
        // straight sixteenths are never taken for a septuplet
        let mut t = Score::new("t", TimeSig { num: 4, den: 4 }, 0, 1);
        for k in 0..32u32 {
            t.put_abs(0, k * 120, 120, &[p(60 + (k % 5) as i32)]).unwrap();
        }
        let r = import_midi(&export_midi(&t)).unwrap();
        assert!(r.score.parts[0].measures.iter().flat_map(|m| &m.events).all(|e| e.tuplet.is_none()), "{:?}", r.warnings);
    }

    #[test]
    fn midi_import_separates_voices_and_hands() {
        let p = |m: i32| Pitch::from_midi(m, true);
        // one track: a held upper note over a moving line (two voices), plus a bass line (second hand)
        let mut s = Score::new("v", TimeSig { num: 4, den: 4 }, 0, 1);
        for m in 0..4u32 {
            s.put_abs_voice(0, 0, m * 1920, 1920, &[p(79)]).unwrap();
            for k in 0..4u32 {
                s.put_abs_voice(0, 1, m * 1920 + k * 480, 480, &[p(64 + (k as i32 % 3))]).unwrap();
            }
        }
        let bass = s.add_part("Bajo", Clef::Bass, 0, false);
        for m in 0..4u32 {
            s.put_abs(bass, m * 1920, 1920, &[p(45)]).unwrap();
        }
        // each part is its own channel, so the bass is a stream by itself and the first one has two voices
        let r = import_midi(&export_midi(&s)).unwrap();
        assert_eq!(flat(&r.score), flat(&s));
        assert_eq!(r.score.parts.len(), 2);
        // the first stream keeps two voices
        let m0 = &r.score.parts[0].measures[0];
        assert_eq!(m0.voices.iter().filter(|v| !v.is_empty()).count(), 1, "second voice");
        assert!(m0.events.iter().all(|e| e.ticks == 1920) || m0.events.iter().all(|e| e.ticks == 480), "{:?}", m0.events.iter().map(|e| e.ticks).collect::<Vec<_>>());
    }

    #[test]
    fn midi_import_splits_a_wide_track_into_two_hands() {
        let p = |m: i32| Pitch::from_midi(m, true);
        let mut s = Score::new("h", TimeSig { num: 4, den: 4 }, 0, 1);
        for m in 0..4u32 {
            for k in 0..4u32 {
                s.put_abs(0, m * 1920 + k * 480, 480, &[p(72 + k as i32), p(48 + k as i32)]).unwrap();
            }
        }
        s.parts[0].name = "Piano".into();
        let r = import_midi(&export_midi(&s)).unwrap();
        assert_eq!(flat(&r.score), flat(&s));
        assert_eq!(r.score.parts.len(), 2);
        assert_eq!((r.score.parts[0].clef, r.score.parts[1].clef), (Clef::Treble, Clef::Bass));
        assert_eq!((r.score.parts[0].name.as_str(), r.score.parts[1].name.as_str()), ("Piano", "Piano"));
        assert_eq!(r.score.instruments(), vec![0..2]);
        assert!(r.warnings.iter().any(|w| w.contains("dos pentagramas")), "{:?}", r.warnings);
    }

    #[test]
    fn legato_overlaps_do_not_create_voices() {
        // hand-made performance: each quarter note lasts 540 ticks (60 over the next onset)
        let mut track: Vec<(u32, bool, u8)> = Vec::new();
        for k in 0..8u32 {
            track.push((k * 480, true, 72 + (k % 4) as u8));
            track.push((k * 480 + 540, false, 72 + (k % 4) as u8));
        }
        track.sort_by_key(|e| (e.0, e.1));
        let mut data: Vec<u8> = Vec::new();
        let mut last = 0u32;
        for (t, on, key) in track {
            let mut d = t - last;
            last = t;
            let mut vl = vec![(d & 0x7f) as u8];
            d >>= 7;
            while d > 0 {
                vl.insert(0, ((d & 0x7f) as u8) | 0x80);
                d >>= 7;
            }
            data.extend(vl);
            data.extend([if on { 0x90 } else { 0x80 }, key, 64]);
        }
        data.extend([0, 0xff, 0x2f, 0]);
        let mut smf = b"MThd".to_vec();
        smf.extend(6u32.to_be_bytes());
        smf.extend([0, 0, 0, 1, 0x01, 0xe0]);
        smf.extend(b"MTrk");
        smf.extend((data.len() as u32).to_be_bytes());
        smf.extend(data);
        let r = import_midi(&smf).unwrap();
        assert!(r.score.parts[0].measures[0].voices.iter().all(|v| v.is_empty()), "overlap of 60 ticks is legato, not a voice");
        assert_eq!(r.score.parts[0].measures[0].events.iter().map(|e| e.ticks).collect::<Vec<_>>(), vec![480; 4]);
    }

    #[test]
    fn percussion_part_roundtrips_through_midi_and_musicxml() {
        let mut s = Score::new("d", TimeSig { num: 4, den: 4 }, 0, 1);
        let drum = s.add_part("Bateria", Clef::Treble, 0, true);
        let p = |m: i32| Pitch::from_midi(m, true);
        s.put_note(drum, 0, 0, 0, 480, vec![p(36)]).unwrap(); // kick
        s.put_note(drum, 0, 0, 480, 480, vec![p(42)]).unwrap(); // closed hi-hat
        assert_eq!(s.midi_channels(), vec![0, 9]);
        assert!(sounds(&s).iter().all(|x| x.channel == if x.part == 1 { 9 } else { 0 }));

        let midi = export_midi(&s);
        assert!(midi.windows(2).any(|w| w == [0x99, 36]));
        let r = import_midi(&midi).unwrap();
        assert!(r.score.parts[0].percussion && r.score.parts[0].name == "Percusión");
        assert_eq!(sounds(&r.score).iter().map(|x| x.midi).collect::<Vec<_>>(), vec![36, 42]);

        let x = import_musicxml(&export_musicxml(&s)).unwrap();
        assert_eq!(x.score.parts.len(), 2);
        assert!(x.score.parts[1].percussion && !x.score.parts[0].percussion);
    }

    #[test]
    fn midi_import_rejects_garbage() {
        assert!(import_midi(b"nope").is_err());
    }


    fn p(step: u8, alter: i8, octave: i8) -> Pitch {
        Pitch { step, alter, octave }
    }

    fn sample() -> Score {
        let mut s = Score::new("Prueba & <ok>", TimeSig { num: 3, den: 4 }, 2, 3);
        s.composer = "Yo".into();
        s.tempo = 90;
        s.put_note(0, 0, 0, 0, 480, vec![p(0, 0, 4), p(2, 0, 4), p(4, 0, 4)]).unwrap();
        s.put_note(0, 0, 0, 480, 720, vec![p(3, 1, 4)]).unwrap();
        s.put_note(0, 0, 0, 1200, 480, vec![p(1, 0, 5)]).unwrap(); // crosses into measure 1, tied
        s
    }

    #[test]
    fn ties_are_merged_in_sounds() {
        let s = sample();
        let snd = sounds(&s);
        let d5: Vec<_> = snd.iter().filter(|x| x.midi == 74).collect();
        assert_eq!(d5.len(), 1);
        assert_eq!(d5[0].ticks, 480);
        assert_eq!(snd.len(), 5);
    }

    #[test]
    fn midi_header_and_notes() {
        let b = export_midi(&sample());
        assert_eq!(&b[0..4], b"MThd");
        assert_eq!(u16::from_be_bytes([b[10], b[11]]), 2); // conductor + 1 part
        let note_ons = b.windows(1).count(); // sanity: non-empty
        assert!(note_ons > 20);
        let on = b.iter().enumerate().filter(|(i, &v)| v == 0x90 && *i > 40).count();
        assert!(on >= 5);
    }

    #[test]
    fn musicxml_roundtrip() {
        let s = sample();
        let xml = export_musicxml(&s);
        assert!(xml.contains("&amp;"));
        let r = import_musicxml(&xml).unwrap();
        assert!(r.warnings.is_empty(), "{:?}", r.warnings);
        assert_eq!(r.score, s);
    }

    #[test]
    fn two_voices_sound_and_roundtrip() {
        let p = |step, octave| Pitch { step, alter: 0, octave };
        let mut s = Score::new("v", TimeSig { num: 4, den: 4 }, 0, 2);
        s.put_note(0, 0, 0, 0, 480, vec![p(4, 5)]).unwrap();
        s.put_note(0, 0, 0, 480, 960, vec![p(2, 5)]).unwrap();
        s.put_note(0, 1, 0, 0, 1920, vec![p(0, 4)]).unwrap(); // voice 2: whole note
        s.put_note(0, 1, 1, 960, 960, vec![p(4, 3)]).unwrap(); // voice 2 in measure 2, half rest first
        let snd = sounds(&s);
        assert_eq!(snd.len(), 4);
        assert!(snd.iter().any(|x| x.midi == 60 && x.ticks == 1920));
        let xml = export_musicxml(&s);
        assert!(xml.contains("<backup>") && xml.contains("<voice>2</voice>"));
        let r = import_musicxml(&xml).unwrap();
        assert!(r.warnings.is_empty(), "{:?}", r.warnings);
        assert_eq!(r.score, s);
    }

    #[test]
    fn tuplets_roundtrip_through_musicxml_and_sound_correctly() {
        let p = |step, octave| Pitch { step, alter: 0, octave };
        let mut s = Score::new("t", TimeSig { num: 4, den: 4 }, 0, 2);
        s.put_note(0, 0, 0, 0, 480, vec![p(0, 5)]).unwrap();
        s.make_tuplet(0, 0, 0, 0, 3, 2).unwrap(); // eighth-note triplet
        s.put_note(0, 0, 0, 160, 240, vec![p(1, 5)]).unwrap();
        s.put_note(0, 0, 0, 320, 240, vec![p(2, 5)]).unwrap();
        s.put_note(0, 0, 0, 480, 480, vec![p(3, 5)]).unwrap();
        s.make_tuplet(0, 0, 0, 480, 5, 4).unwrap(); // quintuplet of sixteenths
        let snd = sounds(&s);
        assert_eq!(&snd.iter().take(3).map(|x| (x.start, x.ticks)).collect::<Vec<_>>(), &[(0, 160), (160, 160), (320, 160)]);
        let xml = export_musicxml(&s);
        assert!(xml.contains("<actual-notes>3</actual-notes>") && xml.contains("<tuplet type=\"start\"/>") && xml.contains("<tuplet type=\"stop\"/>"));
        assert!(xml.contains("<type>eighth</type>") && xml.contains("<type>16th</type>"));
        let r = import_musicxml(&xml).unwrap();
        assert!(r.warnings.is_empty(), "{:?}", r.warnings);
        assert_eq!(r.score, s);
    }

    #[test]
    fn septuplets_roundtrip_through_musicxml() {
        let mut s = Score::new("sept", TimeSig { num: 4, den: 4 }, 0, 2);
        s.put_note(0, 0, 0, 0, 960, vec![p(0, 0, 5)]).unwrap();
        s.make_tuplet(0, 0, 0, 0, 7, 4).unwrap();
        for i in 0..7u32 {
            let start = s.parts[0].measures[0].events[i as usize].start;
            s.put_note(0, 0, 0, start, 240, vec![p((i % 7) as u8, 0, 5)]).unwrap();
        }
        let xml = export_musicxml(&s);
        assert!(xml.contains("<actual-notes>7</actual-notes><normal-notes>4</normal-notes>"));
        let back = import_musicxml(&xml).unwrap().score;
        assert_eq!(back.parts[0].measures[0].events, s.parts[0].measures[0].events);
        // playing time: the group lasts exactly a half note
        let snd = sounds(&s);
        assert_eq!(snd.iter().filter(|x| x.start < 960).count(), 7);
        assert_eq!(snd.iter().filter(|x| x.start < 960).map(|x| x.ticks).sum::<u32>(), 960);
    }

    #[test]
    fn import_groups_tuplets_without_explicit_markup() {
        // Two consecutive triplets (divisions=3, so a triplet eighth lasts 1) with no <tuplet> elements.
        let note = |d: &str| format!("<note><pitch><step>{d}</step><octave>4</octave></pitch><duration>1</duration><time-modification><actual-notes>3</actual-notes><normal-notes>2</normal-notes></time-modification></note>");
        let notes: String = ["C", "D", "E", "F", "G", "A"].iter().map(|d| note(d)).collect();
        let rest = "<note><rest/><duration>6</duration></note>";
        let xml = format!("<score-partwise><part-list><score-part id=\"P1\"><part-name>x</part-name></score-part></part-list><part id=\"P1\"><measure number=\"1\"><attributes><divisions>3</divisions><time><beats>4</beats><beat-type>4</beat-type></time></attributes>{notes}{rest}</measure></part></score-partwise>");
        let r = import_musicxml(&xml).unwrap();
        let ev = &r.score.parts[0].measures[0].events;
        let starts: Vec<_> = ev.iter().filter_map(|e| e.tuplet.map(|t| t.start)).collect();
        assert_eq!(starts, vec![0, 0, 0, 480, 480, 480]);
        assert!(ev.iter().take(6).all(|e| e.ticks == 160 && e.notated_ticks() == 240));
    }

    fn changing_meter_score() -> Score {
        let p = |step, octave| Pitch { step, alter: 0, octave };
        let mut s = Score::new("m", TimeSig { num: 4, den: 4 }, 0, 4);
        s.set_time_at(2, TimeSig { num: 3, den: 4 });
        s.put_note(0, 0, 1, 0, 1920, vec![p(0, 4)]).unwrap();
        s.put_note(0, 0, 2, 0, 1440, vec![p(2, 4)]).unwrap(); // dotted half, whole 3/4 measure
        s.put_note(0, 0, 3, 480, 480, vec![p(4, 4)]).unwrap();
        s
    }

    #[test]
    fn time_changes_in_sounds_midi_and_musicxml() {
        let s = changing_meter_score();
        // absolute positions follow the real measure lengths: 1920*2 = 3840 starts the 3/4 part
        let snd = sounds(&s);
        assert_eq!(snd.iter().map(|x| (x.start, x.ticks)).collect::<Vec<_>>(), vec![(1920, 1920), (3840, 1440), (5280 + 480, 480)]);
        // MIDI: two time signature meta events, the second at tick 3840
        let midi = export_midi(&s);
        assert_eq!(midi.windows(3).filter(|w| w == &[0xff, 0x58, 0x04]).count(), 2);
        let r = import_midi(&midi).unwrap();
        assert_eq!(r.score.time_changes, s.time_changes);
        assert_eq!(sounds(&r.score), sounds(&s));
        // MusicXML roundtrip keeps the change and the notes
        let xml = export_musicxml(&s);
        assert_eq!(xml.matches("<beats>").count(), 2);
        let x = import_musicxml(&xml).unwrap();
        assert!(x.warnings.is_empty(), "{:?}", x.warnings);
        assert_eq!(x.score, s);
    }

    #[test]
    fn slurs_and_hairpins_roundtrip_through_musicxml() {
        let p = |step, octave| Pitch { step, alter: 0, octave };
        let mut s = Score::new("e", TimeSig { num: 4, den: 4 }, 0, 3);
        for (i, st) in [0u32, 480, 960, 1440].into_iter().enumerate() {
            s.put_note(0, 0, 0, st, 480, vec![p(i as u8, 5)]).unwrap();
        }
        s.put_note(0, 0, 1, 0, 1920, vec![p(2, 5)]).unwrap();
        let sp = |kind, a: (usize, u32), b: (usize, u32)| Spanner { kind, voice: 0, start: SpPos { measure: a.0, tick: a.1 }, end: SpPos { measure: b.0, tick: b.1 }, endings: 0, adjust: Default::default(), part_adjust: Default::default() };
        for x in [
            sp(SpannerKind::Slur, (0, 0), (0, 960)),
            sp(SpannerKind::Slur, (0, 1440), (1, 0)), // across the barline
            sp(SpannerKind::Crescendo, (0, 480), (0, 1440)),
            sp(SpannerKind::Decrescendo, (0, 1440), (0, 1920)), // up to the barline
        ] {
            s.add_spanner(0, x).unwrap();
        }
        let xml = export_musicxml(&s);
        assert_eq!(xml.matches("<slur type=").count(), 4);
        assert_eq!(xml.matches("<wedge type=").count(), 4);
        let r = import_musicxml(&xml).unwrap();
        let mut want = s.parts[0].spanners.clone();
        let mut got = r.score.parts[0].spanners.clone();
        want.sort_by_key(|x| (x.start, x.end));
        got.sort_by_key(|x| (x.start, x.end));
        assert_eq!(got, want);
        assert_eq!(r.score.parts[0].measures, s.parts[0].measures);
    }

    #[test]
    fn dynamics_and_articulations_drive_velocity_and_length() {
        let p = |step, octave| Pitch { step, alter: 0, octave };
        let mut s = Score::new("d", TimeSig { num: 4, den: 4 }, 0, 3);
        for m in 0..2 {
            for (i, st) in [0u32, 480, 960, 1440].into_iter().enumerate() {
                s.put_note(0, 0, m, st, 480, vec![p(i as u8, 4)]).unwrap();
            }
        }
        s.set_dynamic(0, 0, 0, 0, Some(Dynamic::P)).unwrap();
        s.set_dynamic(0, 0, 1, 0, Some(Dynamic::F)).unwrap();
        s.toggle_articulation(0, 0, SpPos { measure: 0, tick: 480 }, SpPos { measure: 0, tick: 480 }, Artic::Staccato).unwrap();
        s.toggle_articulation(0, 0, SpPos { measure: 0, tick: 960 }, SpPos { measure: 0, tick: 960 }, Artic::Accent).unwrap();
        let snd = sounds(&s);
        assert_eq!(snd[0].velocity, 49); // p
        assert_eq!((snd[1].ticks, snd[1].velocity), (240, 49)); // staccato halves the length
        assert_eq!((snd[2].ticks, snd[2].velocity), (480, 69)); // accent adds 20
        assert_eq!(snd[4].velocity, 96); // f from the next measure on
        // a crescendo over measure 0 ramps towards the next marking (f = 96)
        s.add_spanner(0, Spanner { kind: SpannerKind::Crescendo, voice: 0, start: SpPos { measure: 0, tick: 0 }, end: SpPos { measure: 0, tick: 1920 }, endings: 0, adjust: Default::default(), part_adjust: Default::default() }).unwrap();
        let ramp = sounds(&s);
        assert_eq!(ramp[0].velocity, 49);
        assert!(ramp[1].velocity > 49 && ramp[3].velocity > ramp[1].velocity && ramp[3].velocity < 96);
        // the MIDI file carries the velocities
        let midi = export_midi(&s);
        assert!(midi.windows(3).any(|w| w[0] == 0x90 && w[2] == 96));
    }

    #[test]
    fn dynamics_and_articulations_roundtrip_through_musicxml() {
        let p = |step, octave| Pitch { step, alter: 0, octave };
        let mut s = Score::new("x", TimeSig { num: 4, den: 4 }, 0, 1);
        s.put_note(0, 0, 0, 0, 960, vec![p(0, 5)]).unwrap();
        s.put_note(0, 0, 0, 960, 960, vec![p(1, 5)]).unwrap();
        s.set_dynamic(0, 0, 0, 0, Some(Dynamic::Mf)).unwrap();
        s.set_dynamic(0, 0, 0, 960, Some(Dynamic::Sfz)).unwrap();
        s.toggle_articulation(0, 0, SpPos { measure: 0, tick: 0 }, SpPos { measure: 0, tick: 0 }, Artic::Staccato).unwrap();
        s.toggle_articulation(0, 0, SpPos { measure: 0, tick: 0 }, SpPos { measure: 0, tick: 960 }, Artic::Marcato).unwrap();
        let xml = export_musicxml(&s);
        assert!(xml.contains("<mf/>") && xml.contains("<sfz/>") && xml.contains("<strong-accent/>") && xml.contains("<staccato/>"));
        let r = import_musicxml(&xml).unwrap();
        assert_eq!(r.score.parts[0].measures, s.parts[0].measures);
    }

    #[test]
    fn lyrics_roundtrip_through_musicxml_and_musescore() {
        let p = |step, octave| Pitch { step, alter: 0, octave };
        let mut s = Score::new("l", TimeSig { num: 4, den: 4 }, 0, 1);
        s.put_note(0, 0, 0, 0, 960, vec![p(0, 5)]).unwrap();
        s.put_note(0, 0, 0, 960, 960, vec![p(1, 5)]).unwrap();
        s.set_lyric(0, 0, 0, 0, 0, "Ca & <fe>", Syllabic::Begin).unwrap();
        s.set_lyric(0, 0, 0, 0, 1, "uno", Syllabic::Single).unwrap();
        s.set_lyric(0, 0, 0, 960, 0, "sa", Syllabic::End).unwrap();
        let xml = export_musicxml(&s);
        assert!(xml.contains("<syllabic>begin</syllabic><text>Ca &amp; &lt;fe&gt;</text>") && xml.contains("<lyric number=\"2\">"));
        let r = import_musicxml(&xml).unwrap();
        assert_eq!(r.score.parts[0].measures, s.parts[0].measures);
        let back = crate::mscx::import_mscx(&crate::mscx_write::export_mscx(&s)).unwrap();
        assert_eq!(back.score.parts[0].measures[0].events[0].lyrics, s.parts[0].measures[0].events[0].lyrics);
        assert_eq!(back.score.parts[0].measures[0].events[1].lyrics, s.parts[0].measures[0].events[1].lyrics);
    }

    #[test]
    fn transposing_instruments_store_sounding_pitch_and_write_written_pitch() {
        let r = import_musicxml(include_str!("../../../../samples/transpositor.musicxml")).unwrap();
        let s = &r.score;
        let bb = Transpose { diatonic: -1, chromatic: -2 };
        assert_eq!(s.parts[0].transpose, Some(bb));
        assert_eq!(s.parts[1].transpose, None);
        // the file reads D major with written D E F# G; the score keeps the concert key C major and C D E F
        assert_eq!(s.fifths, 0);
        let midis: Vec<i32> = s.parts[0].measures[0].events.iter().filter_map(|e| if let Content::Note { pitches, .. } = &e.content { Some(pitches[0].midi()) } else { None }).collect();
        assert_eq!(midis, vec![72, 74, 76, 77]);
        // the piano, written in the same file as concert pitch, is not shifted
        assert!(matches!(&s.parts[1].measures[0].events[0].content, Content::Note { pitches, .. } if pitches[0].midi() == 72));
        let xml = export_musicxml(s);
        assert!(xml.contains("<transpose><diatonic>-1</diatonic><chromatic>-2</chromatic></transpose>"));
        let back = import_musicxml(&xml).unwrap().score;
        assert_eq!(back.parts[0].measures, s.parts[0].measures);
        assert_eq!((back.fifths, back.parts[0].transpose), (0, Some(bb)));
        let ms = crate::mscx::import_mscx(&crate::mscx_write::export_mscx(s)).unwrap().score;
        assert_eq!(ms.parts[0].transpose, Some(bb));
        assert_eq!(ms.parts[0].measures[0].events.iter().map(|e| e.content.clone()).collect::<Vec<_>>(), s.parts[0].measures[0].events.iter().map(|e| e.content.clone()).collect::<Vec<_>>());
    }

    #[test]
    fn melisma_lines_roundtrip_through_musicxml_and_musescore() {
        let p = |step, octave| Pitch { step, alter: 0, octave };
        let mut s = Score::new("m", TimeSig { num: 4, den: 4 }, 0, 2);
        for (m, t, st) in [(0, 0, 0u8), (0, 480, 1), (0, 960, 2), (0, 1440, 3), (1, 0, 4)] {
            s.put_note(0, 0, m, t, 480, vec![p(st, 5)]).unwrap();
        }
        s.set_lyric(0, 0, 0, 0, 0, "la", Syllabic::Single).unwrap();
        s.set_lyric(0, 0, 0, 1440, 0, "si", Syllabic::Begin).unwrap();
        // the first line covers two notes, the second crosses the barline
        s.set_lyric_extend(0, 0, 0, 0, 0, Some(SpPos { measure: 0, tick: 1440 })).unwrap();
        s.set_lyric_extend(0, 0, 0, 1440, 0, Some(SpPos { measure: 1, tick: 480 })).unwrap();
        let c = s.lyric_covers(0, 0);
        assert_eq!(c.covered.get(&(0, 480)), Some(&vec![(0, false)]));
        assert_eq!(c.covered.get(&(0, 960)), Some(&vec![(0, true)]));
        assert_eq!(c.covered.get(&(1, 0)), Some(&vec![(0, true)]));
        assert!(c.origins.contains(&(0, 0, 0)) && c.origins.contains(&(0, 1440, 0)));
        let xml = export_musicxml(&s);
        assert!(xml.contains("<extend type=\"start\"/>") && xml.contains("<extend type=\"continue\"/>") && xml.contains("<extend type=\"stop\"/>"));
        let ext = |sc: &Score| sc.parts[0].measures.iter().flat_map(|m| m.events.iter().flat_map(|e| e.lyrics.iter().map(|l| l.extend_to))).collect::<Vec<_>>();
        assert_eq!(ext(&import_musicxml(&xml).unwrap().score), ext(&s));
        let back = crate::mscx::import_mscx(&crate::mscx_write::export_mscx(&s)).unwrap();
        assert_eq!(ext(&back.score), ext(&s));
    }

    #[test]
    fn staff_text_roundtrips_and_is_not_confused_with_jumps() {
        let p = |step, octave| Pitch { step, alter: 0, octave };
        let mut s = Score::new("t", TimeSig { num: 4, den: 4 }, 0, 2);
        s.put_note(0, 0, 0, 0, 960, vec![p(0, 5)]).unwrap();
        s.put_note(0, 0, 0, 960, 960, vec![p(1, 5)]).unwrap();
        s.set_text(0, 0, 0, 0, "dolce & <suave>").unwrap();
        s.set_text(0, 0, 0, 960, "pizz.").unwrap();
        s.toggle_marker(1, Marker::Fine).unwrap();
        s.set_jump(1, Some(Jump::DcAlFine)).unwrap();
        let xml = export_musicxml(&s);
        let r = import_musicxml(&xml).unwrap();
        let texts = |sc: &Score| sc.parts[0].measures.iter().flat_map(|m| m.events.iter().map(|e| e.text.clone())).collect::<Vec<_>>();
        assert_eq!(texts(&r.score), texts(&s));
        assert_eq!(r.score.parts[0].measures[1].jump, Some(Jump::DcAlFine));
        assert!(r.score.parts[0].measures[1].events.iter().all(|e| e.text.is_none()), "Fine / D.C. al Fine are not staff text");
        let back = crate::mscx::import_mscx(&crate::mscx_write::export_mscx(&s)).unwrap();
        assert_eq!(texts(&back.score), texts(&s));
    }

    #[test]
    fn octave_lines_and_pedal_roundtrip_through_musicxml() {
        let p = |step, octave| Pitch { step, alter: 0, octave };
        let mut s = Score::new("o", TimeSig { num: 4, den: 4 }, 0, 2);
        s.put_note(0, 0, 0, 0, 1920, vec![p(0, 6)]).unwrap();
        s.put_note(0, 0, 1, 0, 1920, vec![p(0, 2)]).unwrap();
        let sp = |kind, a: (usize, u32), b: (usize, u32)| Spanner { kind, voice: 0, start: SpPos { measure: a.0, tick: a.1 }, end: SpPos { measure: b.0, tick: b.1 }, endings: 0, adjust: Default::default(), part_adjust: Default::default() };
        for x in [
            sp(SpannerKind::Ottava15ma, (0, 0), (0, 1920)),
            sp(SpannerKind::Ottava8vb, (1, 0), (1, 1920)),
            sp(SpannerKind::Pedal, (0, 0), (1, 1920)),
        ] {
            s.add_spanner(0, x).unwrap();
        }
        let xml = export_musicxml(&s);
        assert!(xml.contains("<octave-shift type=\"down\" size=\"15\"") && xml.contains("<octave-shift type=\"up\" size=\"8\"") && xml.contains("<pedal type=\"start\""));
        let r = import_musicxml(&xml).unwrap();
        let mut got = r.score.parts[0].spanners.clone();
        let mut want = s.parts[0].spanners.clone();
        got.sort_by_key(|x| (x.start, x.end));
        want.sort_by_key(|x| (x.start, x.end));
        assert_eq!(got, want);
        assert_eq!(r.score.parts[0].measures, s.parts[0].measures); // MusicXML pitches are the sounding ones
    }

    #[test]
    fn markers_and_jumps_roundtrip_through_musicxml() {
        let mut s = Score::new("nav", TimeSig { num: 4, den: 4 }, 0, 6);
        s.add_part("Bajo", Clef::Bass, 0, false);
        for m in 0..6 {
            s.put_note(0, 0, m, 0, 1920, vec![Pitch { step: (m % 7) as u8, alter: 0, octave: 5 }]).unwrap();
        }
        s.toggle_marker(1, Marker::Segno).unwrap();
        s.toggle_marker(2, Marker::ToCoda).unwrap();
        s.toggle_marker(5, Marker::Coda).unwrap();
        s.set_jump(4, Some(Jump::DsAlCoda)).unwrap();
        let xml = export_musicxml(&s);
        assert!(xml.contains("<segno/>") && xml.contains("<coda/>") && xml.contains("tocoda=\"coda\"") && xml.contains("dalsegno=\"segno\""));
        assert_eq!(xml.matches("<segno/>").count(), 1, "written once, in the first part");
        let back = import_musicxml(&xml).unwrap().score;
        for part in &back.parts {
            assert_eq!(part.measures.iter().map(|m| (m.markers.clone(), m.jump)).collect::<Vec<_>>(), s.parts[0].measures.iter().map(|m| (m.markers.clone(), m.jump)).collect::<Vec<_>>());
        }
        assert_eq!(back.playback_order(), s.playback_order());
        // al Fine and the plain forms are told apart by the words and the markers
        for j in [Jump::Dc, Jump::DcAlFine, Jump::DcAlCoda, Jump::Ds, Jump::DsAlFine, Jump::DsAlCoda] {
            let mut t = Score::new("j", TimeSig { num: 4, den: 4 }, 0, 3);
            t.toggle_marker(0, Marker::Segno).unwrap();
            t.toggle_marker(1, Marker::Fine).unwrap();
            t.toggle_marker(1, Marker::ToCoda).unwrap();
            t.set_jump(2, Some(j)).unwrap();
            assert_eq!(import_musicxml(&export_musicxml(&t)).unwrap().score.parts[0].measures[2].jump, Some(j));
        }
    }

    #[test]
    fn repeats_voltas_and_trills_roundtrip_through_musicxml() {
        let p = |step, octave| Pitch { step, alter: 0, octave };
        let mut s = Score::new("r", TimeSig { num: 4, den: 4 }, 0, 5);
        for m in 0..5 {
            s.put_note(0, 0, m, 0, 1920, vec![p(m as u8 % 7, 5)]).unwrap();
        }
        s.toggle_repeat(0, true).unwrap();
        s.toggle_repeat(2, false).unwrap();
        s.parts[0].measures[4].end_repeat = 3;
        let sp = |kind, a: (usize, u32), b: (usize, u32), endings| Spanner { kind, voice: 0, start: SpPos { measure: a.0, tick: a.1 }, end: SpPos { measure: b.0, tick: b.1 }, endings, adjust: Default::default(), part_adjust: Default::default() };
        for x in [
            sp(SpannerKind::Volta, (2, 0), (2, 1920), 0b01),
            sp(SpannerKind::Volta, (3, 0), (3, 1920), 0b10),
            sp(SpannerKind::Trill, (0, 0), (1, 1920), 0), // over two measures
            sp(SpannerKind::Trill, (4, 0), (4, 1920), 0), // a single note
        ] {
            s.add_spanner(0, x).unwrap();
        }
        let xml = export_musicxml(&s);
        assert!(xml.contains("<repeat direction=\"forward\"/>") && xml.contains("<repeat direction=\"backward\"/>") && xml.contains("times=\"3\""));
        assert!(xml.contains("<ending number=\"1\" type=\"start\"/>") && xml.contains("type=\"stop\"") && xml.contains("type=\"discontinue\""));
        let r = import_musicxml(&xml).unwrap().score;
        let mut got = r.parts[0].spanners.clone();
        let mut want = s.parts[0].spanners.clone();
        got.sort_by_key(|x| (x.start, x.end));
        want.sort_by_key(|x| (x.start, x.end));
        assert_eq!(got, want);
        let flags = |s: &Score| s.parts[0].measures.iter().map(|m| (m.start_repeat, m.end_repeat)).collect::<Vec<_>>();
        assert_eq!(flags(&r), flags(&s));
        assert_eq!(r.playback_order(), s.playback_order());
    }

    #[test]
    fn mordents_and_turns_play_their_notes_and_roundtrip_through_musicxml() {
        let mut s = Score::new("orn", TimeSig { num: 4, den: 4 }, 0, 2);
        let at = |t: u32| SpPos { measure: 0, tick: t };
        for (i, (a, step)) in [(Artic::Mordent, 4u8), (Artic::ShortTrill, 4), (Artic::Turn, 4), (Artic::InvertedTurn, 4)].into_iter().enumerate() {
            s.put_note(0, 0, 0, (i as u32) * 480, 480, vec![p(step, 0, 5)]).unwrap(); // G5
            s.toggle_articulation(0, 0, at(i as u32 * 480), at(i as u32 * 480), a).unwrap();
        }
        s.put_note(0, 0, 1, 0, 60, vec![p(4, 0, 5)]).unwrap(); // too short to hold a mordent
        s.toggle_articulation(0, 0, SpPos { measure: 1, tick: 0 }, SpPos { measure: 1, tick: 0 }, Artic::Mordent).unwrap();
        let sounds = sounds(&s);
        let of = |from: u32, to: u32| sounds.iter().filter(|x| x.start >= from && x.start < to).map(|x| (x.midi, x.ticks)).collect::<Vec<_>>();
        let g = 79; // G5; the scale of C has A above (81) and F below (77)
        assert_eq!(of(0, 480), vec![(g, 60), (77, 60), (g, 360)]); // mordent: lower neighbour
        assert_eq!(of(480, 960), vec![(g, 60), (81, 60), (g, 360)]); // upper mordent
        assert_eq!(of(960, 1440), vec![(81, 90), (g, 90), (77, 90), (g, 210)]); // turn
        assert_eq!(of(1440, 1920), vec![(77, 90), (g, 90), (81, 90), (g, 210)]); // inverted turn
        assert_eq!(of(1920, 2400), vec![(g, 60)]); // too short: plain note
        let xml = export_musicxml(&s);
        assert!(xml.contains("<mordent/>") && xml.contains("<inverted-mordent/>") && xml.contains("<turn/>") && xml.contains("<inverted-turn/>"));
        let back = import_musicxml(&xml).unwrap().score;
        let arts = |s: &Score| s.parts[0].measures.iter().flat_map(|m| m.events.iter().map(|e| e.articulations.clone())).collect::<Vec<_>>();
        assert_eq!(arts(&back), arts(&s));
    }

    #[test]
    fn ornaments_and_trills_follow_the_key_of_their_measure() {
        // E5 with an upper mordent: F in C major, F sharp once the key changes to G major
        let mut s = Score::new("k", TimeSig { num: 4, den: 4 }, 0, 2);
        s.set_key_at(1, 1);
        for m in 0..2 {
            s.put_note(0, 0, m, 0, 480, vec![p(2, 0, 5)]).unwrap();
            s.toggle_articulation(0, 0, SpPos { measure: m, tick: 0 }, SpPos { measure: m, tick: 0 }, Artic::ShortTrill).unwrap();
        }
        // and a trill over a whole note in each bar
        s.put_note(0, 0, 0, 480, 1440, vec![p(2, 0, 5)]).unwrap();
        s.put_note(0, 0, 1, 480, 1440, vec![p(2, 0, 5)]).unwrap();
        for m in 0..2 {
            s.parts[0].spanners.push(Spanner { kind: SpannerKind::Trill, voice: 0, start: SpPos { measure: m, tick: 480 }, end: SpPos { measure: m, tick: 1920 }, endings: 0, adjust: Default::default(), part_adjust: Default::default() });
        }
        let snd = sounds(&s);
        let notes = |from: u32, to: u32| snd.iter().filter(|x| x.start >= from && x.start < to).map(|x| x.midi).collect::<std::collections::BTreeSet<_>>();
        assert_eq!(notes(0, 480), [76, 77].into_iter().collect(), "C major: F above");
        assert_eq!(notes(1920, 2400), [76, 78].into_iter().collect(), "G major: F sharp above");
        assert_eq!(notes(480, 1920), [76, 77].into_iter().collect());
        assert_eq!(notes(2400, 3840), [76, 78].into_iter().collect());
    }

    #[test]
    fn trill_alternates_with_the_scale_note_above() {
        let p = |step, octave| Pitch { step, alter: 0, octave };
        let mut s = Score::new("t", TimeSig { num: 4, den: 4 }, 2, 1); // D major
        s.put_note(0, 0, 0, 0, 480, vec![p(2, 5)]).unwrap(); // E5 -> F#5 (a semitone is not in D major: F# is)
        s.put_note(0, 0, 0, 480, 480, vec![p(1, 5)]).unwrap(); // D5, not trilled
        s.add_spanner(0, Spanner { kind: SpannerKind::Trill, voice: 0, start: SpPos { measure: 0, tick: 0 }, end: SpPos { measure: 0, tick: 480 }, endings: 0, adjust: Default::default(), part_adjust: Default::default() }).unwrap();
        let snd = sounds(&s);
        assert_eq!(snd.len(), 8 + 1); // eight 32nds and the plain D
        assert!(snd[..8].iter().enumerate().all(|(i, x)| x.midi == if i % 2 == 0 { 76 } else { 78 } && x.ticks == 60 && x.start == i as u32 * 60));
        assert_eq!(snd[8].midi, 74);
    }

    #[test]
    fn import_rejects_garbage() {
        assert!(import_musicxml("hola").is_err());
        assert!(import_musicxml("<score-timewise/>").is_err());
    }
}
