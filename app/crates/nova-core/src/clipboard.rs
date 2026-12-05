//! Copy, cut, paste and repeat. A `Clip` holds a stretch of time of one or several voices, with the slurs, lines and
//! chord symbols inside it; pasting overwrites the same length of the destination.
use std::collections::{BTreeMap, BTreeSet};

use crate::chords::ChordMark;
use crate::selection::EventRef;
use crate::{fill_rests, split_standard, valid_duration, Content, EditError, Event, Score, SpPos, Spanner, SpannerKind, Tuplet, MAX_VOICES};

/// Measures a paste may add at the end of the score.
const MAX_ADDED: usize = 500;

#[derive(Debug, Clone, PartialEq, Eq)]
struct ClipEvent {
    /// Ticks from the start of the clip.
    off: u32,
    /// `start` and the tuplet's `start` are meaningless here: `off` and `group_off` replace them.
    event: Event,
    group_off: u32,
    /// Ends of the melisma lines of the event, from the start of the clip (by verse).
    extends: Vec<(u8, u32)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ClipLane {
    /// Staves below the first one of the clip.
    part: usize,
    voice: usize,
    events: Vec<ClipEvent>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ClipSpanner {
    part: usize,
    voice: u8,
    kind: SpannerKind,
    start: u32,
    end: u32,
    endings: u8,
    adjust: crate::Adjust,
}

/// What was copied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Clip {
    ticks: u32,
    /// Tuning of each staff of the clip: pinned strings only make sense on the same one.
    tunings: Vec<Option<Vec<u8>>>,
    lanes: Vec<ClipLane>,
    spanners: Vec<ClipSpanner>,
    chords: Vec<(u32, ChordMark)>,
}

/// The first and last events of what was pasted, to select them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct Pasted {
    pub first: EventRef,
    pub last: EventRef,
}

/// Where a selection is: time `from..to` of some voices, and its first staff.
struct Region {
    from: u32,
    to: u32,
    part: usize,
    /// (part, voice)
    lanes: BTreeSet<(usize, usize)>,
}

/// MuseScore ids must be unique: a copy gets none and MuseScore assigns them again.
fn without_ids(xml: &str) -> String {
    let mut out = xml.to_string();
    while let (Some(a), Some(b)) = (out.find("<eid>"), out.find("</eid>")) {
        if b < a {
            break;
        }
        out.replace_range(a..b + "</eid>".len(), "");
    }
    out
}

impl Score {
    fn measures_total(&self) -> usize {
        self.parts.iter().map(|p| p.measures.len()).max().unwrap_or(0)
    }

    /// Start of every measure plus the end of the last one.
    fn timeline(&self) -> Vec<u32> {
        let mut at = vec![0];
        for m in 0..self.measures_total() {
            at.push(at[m] + self.measure_len(m));
        }
        at
    }

    /// The stretch the references cover. Tuplet groups are taken whole.
    fn region(&self, refs: &[EventRef], at: &[u32]) -> Option<Region> {
        let (mut from, mut to, mut part) = (u32::MAX, 0, usize::MAX);
        let mut lanes = BTreeSet::new();
        for r in refs {
            let Some(events) = self.parts.get(r.part).and_then(|p| p.measures.get(r.measure)).and_then(|m| m.voice(r.voice)) else { continue };
            let Some(e) = events.iter().find(|e| e.start == r.start) else { continue };
            let (mut a, mut b) = (e.start, e.start + e.ticks);
            if let Some(t) = e.tuplet {
                for o in events.iter().filter(|o| o.tuplet == Some(t)) {
                    a = a.min(o.start);
                    b = b.max(o.start + o.ticks);
                }
            }
            from = from.min(at[r.measure] + a);
            to = to.max(at[r.measure] + b);
            part = part.min(r.part);
            lanes.insert((r.part, r.voice));
        }
        (from < to).then_some(Region { from, to, part, lanes })
    }

    /// Copy what the references cover.
    pub fn copy(&self, refs: &[EventRef]) -> Option<Clip> {
        let at = self.timeline();
        let region = self.region(refs, &at)?;
        let (from, to) = (region.from, region.to);
        let abs = |p: SpPos| at.get(p.measure).map(|&s| s + p.tick);
        let mut lanes = Vec::new();
        let mut spanners = Vec::new();
        for &(part, voice) in &region.lanes {
            let p = &self.parts[part];
            let mut events = Vec::new();
            for (mi, me) in p.measures.iter().enumerate() {
                for e in me.voice(voice).into_iter().flatten() {
                    let a = at[mi] + e.start;
                    if a < from || a + e.ticks > to {
                        continue;
                    }
                    let mut event = e.clone();
                    for x in &mut event.extras {
                        x.xml = without_ids(&x.xml);
                    }
                    let extends = e.lyrics.iter().filter_map(|l| l.extend_to.and_then(abs).filter(|&end| end <= to).map(|end| (l.verse, end - from))).collect();
                    events.push(ClipEvent { off: a - from, group_off: e.tuplet.map_or(0, |t| at[mi] + t.start - from), event, extends });
                }
            }
            lanes.push(ClipLane { part: part - region.part, voice, events });
            for s in p.spanners.iter().filter(|s| s.voice as usize == voice && s.kind != SpannerKind::Volta) {
                let (Some(a), Some(b)) = (abs(s.start), abs(s.end)) else { continue };
                // a slur ends where its last note starts, a line where it stops
                let inside = a >= from && if s.kind == SpannerKind::Slur { b < to } else { b <= to };
                if inside {
                    spanners.push(ClipSpanner { part: part - region.part, voice: s.voice, kind: s.kind, start: a - from, end: b - from, endings: s.endings, adjust: s.adjust });
                }
            }
        }
        let chords = if region.part == 0 {
            self.chords.iter().filter_map(|c| abs(SpPos { measure: c.measure, tick: c.tick }).filter(|&a| a >= from && a < to).map(|a| (a - from, *c))).collect()
        } else {
            Vec::new()
        };
        let staves = lanes.iter().map(|l| l.part).max().unwrap_or(0) + 1;
        let tunings = (0..staves).map(|i| self.parts[region.part + i].tuning.clone()).collect();
        Some(Clip { ticks: to - from, tunings, lanes, spanners, chords })
    }

    /// Leave rests where the references point, without the slurs and lines inside.
    pub fn erase(&mut self, refs: &[EventRef]) -> Result<(), EditError> {
        let at = self.timeline();
        let region = self.region(refs, &at).ok_or(EditError::OutOfRange)?;
        for &(part, voice) in &region.lanes {
            self.overwrite(part, voice, region.from, region.to, Vec::new(), &at)?;
        }
        Ok(())
    }

    /// Give the note or rest at `start` another written value. A longer one takes the room of what follows (tied over
    /// barlines); a shorter one leaves rests. Its marks stay.
    pub fn set_duration(&mut self, part: usize, voice: usize, m: usize, start: u32, ticks: u32) -> Result<(), EditError> {
        if !valid_duration(ticks) {
            return Err(EditError::BadDuration);
        }
        let old = self
            .parts
            .get(part)
            .and_then(|p| p.measures.get(m))
            .and_then(|me| me.voice(voice))
            .and_then(|es| es.iter().find(|e| e.start == start))
            .cloned()
            .ok_or(EditError::OutOfRange)?;
        if old.tuplet.is_some() {
            // inside a tuplet the value is the written one and it cannot leave the group
            if old.notated_ticks() == ticks {
                return Ok(());
            }
            let t = old.tuplet.ok_or(EditError::BadDuration)?;
            self.enter_in_tuplet(part, voice, m, start, ticks, old.content.clone(), t)?;
            let new = self.voice_events_mut(part, voice, m)?.iter_mut().find(|e| e.start == start).ok_or(EditError::OutOfRange)?;
            *new = Event { start, ticks: new.ticks, tuplet: new.tuplet, ..old };
            self.drop_ties_of(part, voice, m);
            return Ok(());
        }
        if old.ticks == ticks {
            return Ok(());
        }
        let from = self.timeline()[m] + start;
        let (new_end, to) = (from + ticks, from + ticks.max(old.ticks));
        while self.timeline().last().copied().unwrap_or(0) < to {
            self.insert_measures(self.measures_total(), 1)?;
        }
        let at = self.timeline();
        // slurs and lines stay where they are, except slurs that lose a note to the longer one
        let abs = |p: SpPos| at.get(p.measure).map_or(u32::MAX, |&s| s + p.tick);
        let mut spanners = self.parts[part].spanners.clone();
        let taken = |a: u32| a > from && a < new_end;
        spanners.retain(|s| !(s.voice as usize == voice && s.kind == SpannerKind::Slur && (taken(abs(s.start)) || taken(abs(s.end)))));
        let mut event = old;
        event.ticks = ticks;
        self.overwrite(part, voice, from, to, vec![ClipEvent { off: 0, event, group_off: 0, extends: Vec::new() }], &at)?;
        self.parts[part].spanners = spanners;
        Ok(())
    }

    /// Paste at a position. A clip of one voice goes into `voice`; a larger one keeps its voices and staves.
    pub fn paste(&mut self, clip: &Clip, part: usize, voice: usize, pos: SpPos) -> Result<Pasted, EditError> {
        if part >= self.parts.len() || pos.measure >= self.parts[part].measures.len() || pos.tick >= self.measure_len(pos.measure) || voice >= MAX_VOICES {
            return Err(EditError::OutOfRange);
        }
        let from = self.timeline()[pos.measure] + pos.tick;
        self.paste_at(clip, part, voice, from)
    }

    /// Paste again right after the selection.
    pub fn repeat(&mut self, refs: &[EventRef]) -> Result<Pasted, EditError> {
        let clip = self.copy(refs).ok_or(EditError::OutOfRange)?;
        let region = self.region(refs, &self.timeline()).ok_or(EditError::OutOfRange)?;
        let voice = region.lanes.iter().next().map_or(0, |l| l.1);
        self.paste_at(&clip, region.part, voice, region.to)
    }

    fn paste_at(&mut self, clip: &Clip, part: usize, voice: usize, from: u32) -> Result<Pasted, EditError> {
        let to = from + clip.ticks;
        let before = self.measures_total();
        while self.timeline().last().copied().unwrap_or(0) < to {
            if self.measures_total() >= before + MAX_ADDED {
                return Err(EditError::OutOfRange);
            }
            self.insert_measures(self.measures_total(), 1)?;
        }
        let at = self.timeline();
        let locate = |abs: u32| {
            let m = at.partition_point(|&s| s <= abs) - 1;
            (m, abs - at[m])
        };
        // an exclusive end that falls on a barline belongs to the measure before it
        let end_pos = |abs: u32| {
            let (m, tick) = locate(abs);
            if tick == 0 && m > 0 {
                SpPos { measure: m - 1, tick: at[m] - at[m - 1] }
            } else {
                SpPos { measure: m, tick }
            }
        };

        let one_voice = clip.lanes.len() == 1;
        let (mut first, mut last): (Option<EventRef>, Option<EventRef>) = (None, None);
        for lane in &clip.lanes {
            let dest = part + lane.part;
            if dest >= self.parts.len() {
                continue;
            }
            let v = if one_voice { voice } else { lane.voice };
            let same_tuning = clip.tunings.get(lane.part) == Some(&self.parts[dest].tuning);
            let items = lane
                .events
                .iter()
                .map(|c| {
                    let mut c = c.clone();
                    if !same_tuning {
                        c.event.strings.clear();
                    }
                    for l in &mut c.event.lyrics {
                        l.extend_to = c.extends.iter().find(|x| x.0 == l.verse).map(|x| end_pos(from + x.1));
                    }
                    c
                })
                .collect();
            let placed = self.overwrite(dest, v, from, to, items, &at)?;
            if let (Some(&(m0, s0)), Some(&(m1, s1))) = (placed.first(), placed.last()) {
                let a = EventRef { part: dest, voice: v, measure: m0, start: s0 };
                let b = EventRef { part: dest, voice: v, measure: m1, start: s1 };
                if first.map_or(true, |f| (a.part, a.measure, a.start) < (f.part, f.measure, f.start)) {
                    first = Some(a);
                }
                if last.map_or(true, |l| (b.part, b.measure, b.start) > (l.part, l.measure, l.start)) {
                    last = Some(b);
                }
            }
            for s in clip.spanners.iter().filter(|s| s.part == lane.part && s.voice as usize == lane.voice) {
                let (m, tick) = locate(from + s.start);
                let start = SpPos { measure: m, tick };
                let end = if s.kind == SpannerKind::Slur {
                    let (m, tick) = locate(from + s.end);
                    SpPos { measure: m, tick }
                } else {
                    end_pos(from + s.end)
                };
                self.add_spanner(dest, Spanner { kind: s.kind, voice: v as u8, start, end, endings: s.endings, adjust: s.adjust, part_adjust: Default::default() })?;
            }
        }
        let (Some(first), Some(last)) = (first, last) else { return Err(EditError::OutOfRange) };
        if part == 0 {
            let at = &at;
            self.chords.retain(|c| {
                let a = at[c.measure] + c.tick;
                a < from || a >= to
            });
            for &(off, mut c) in &clip.chords {
                let (m, tick) = locate(from + off);
                (c.measure, c.tick) = (m, tick);
                self.chords.push(c);
            }
            self.chords.sort_by_key(|c| (c.measure, c.tick));
        }
        Ok(Pasted { first, last })
    }

    /// Replace `from..to` of a voice with the given events (offsets from `from`); what they leave empty becomes rests.
    /// Returns the `(measure, start)` of the events written.
    fn overwrite(&mut self, part: usize, voice: usize, from: u32, to: u32, items: Vec<ClipEvent>, at: &[u32]) -> Result<Vec<(usize, u32)>, EditError> {
        // what each measure receives
        let mut incoming: BTreeMap<usize, Vec<Event>> = BTreeMap::new();
        let measure_of = |abs: u32| at.partition_point(|&s| s <= abs) - 1;
        for item in items {
            let (a, b) = (from + item.off, from + item.off + item.event.ticks);
            if item.event.tuplet.is_some() {
                // a tuplet group cannot cross a barline
                let t = item.event.tuplet.ok_or(EditError::BadDuration)?;
                let m = measure_of(a);
                if b > at[m + 1] || from + item.group_off < at[m] {
                    return Err(EditError::BadDuration);
                }
                let mut e = item.event;
                e.start = a - at[m];
                e.tuplet = Some(Tuplet { start: from + item.group_off - at[m], ..t });
                incoming.entry(m).or_default().push(e);
                continue;
            }
            // split at the barlines, and into standard values, with ties
            let tie_out = matches!(item.event.content, Content::Note { tie: true, .. });
            let mut pieces = Vec::new();
            let mut cur = a;
            while cur < b {
                let m = measure_of(cur);
                let seg = b.min(at[m + 1]) - cur;
                for p in if valid_duration(seg) { vec![seg] } else { split_standard(seg) } {
                    pieces.push((m, cur - at[m], p));
                    cur += p;
                }
                // what is left of a segment cannot be written
                cur = cur.max(b.min(at[m + 1]));
            }
            let n = pieces.len();
            for (i, (m, start, ticks)) in pieces.into_iter().enumerate() {
                let mut e = if i == 0 { item.event.clone() } else { Event::new(0, ticks, item.event.content.clone()) };
                (e.start, e.ticks) = (start, ticks);
                e.breath = item.event.breath.filter(|_| i + 1 == n);
                e.gliss = item.event.gliss.filter(|_| i + 1 == n);
                if i > 0 {
                    e.strings = item.event.strings.clone();
                }
                if let Content::Note { tie, .. } = &mut e.content {
                    *tie = i + 1 < n || tie_out;
                }
                incoming.entry(m).or_default().push(e);
            }
        }

        let mut placed = Vec::new();
        let (first_m, last_m) = (measure_of(from), measure_of(to - 1));
        for m in first_m..=last_m {
            let len = at[m + 1] - at[m];
            let lo = from.max(at[m]) - at[m];
            let hi = to.min(at[m + 1]) - at[m];
            let new = incoming.remove(&m).unwrap_or_default();
            let Some(meas) = self.parts.get_mut(part).and_then(|p| p.measures.get_mut(m)) else { return Err(EditError::OutOfRange) };
            if new.is_empty() && meas.voice(voice).is_none() {
                continue;
            }
            let events = meas.voice_create(voice, len);
            // overwriting part of a tuplet group removes the whole group
            let broken: Vec<Tuplet> = events.iter().filter(|e| e.start < hi && e.start + e.ticks > lo).filter_map(|e| e.tuplet).collect();
            let mut kept = Vec::new();
            for e in events.drain(..) {
                if e.tuplet.is_some_and(|t| broken.contains(&t)) {
                    continue;
                }
                let end = e.start + e.ticks;
                if end <= lo || e.start >= hi {
                    kept.push(e);
                } else if e.start < lo {
                    // the part before the paste stays, written with the values that fit
                    let mut pos = e.start;
                    let parts = split_standard(lo - e.start);
                    let n = parts.len();
                    for (i, p) in parts.into_iter().enumerate() {
                        let mut head = if i == 0 { e.clone() } else { Event::new(pos, p, e.content.clone()) };
                        (head.start, head.ticks) = (pos, p);
                        head.breath = e.breath.filter(|_| i + 1 == n);
                        head.gliss = e.gliss.filter(|_| i + 1 == n);
                        if let Content::Note { tie, .. } = &mut head.content {
                            *tie = i + 1 < n;
                        }
                        kept.push(head);
                        pos += p;
                    }
                }
                // the part after the paste becomes rests
            }
            placed.extend(new.iter().map(|e| (m, e.start)));
            kept.extend(new);
            *events = fill_rests(kept, len);
            if voice > 0 && events.iter().all(|e| e.content == Content::Rest && e.dynamic.is_none() && e.text.is_none() && e.fermata.is_none() && e.system_text.is_none() && e.expression.is_none() && e.tuplet.is_none() && e.extras.is_empty()) {
                meas.voices[voice - 1].clear();
                placed.retain(|&(pm, _)| pm != m);
            }
        }

        // slurs and lines that were entirely inside the replaced stretch go with it
        let abs = |p: SpPos| at.get(p.measure).map_or(u32::MAX, |&s| s + p.tick);
        self.parts[part].spanners.retain(|s| {
            let inside = abs(s.start) >= from && if s.kind == SpannerKind::Slur { abs(s.end) < to } else { abs(s.end) <= to };
            !(s.voice as usize == voice && s.kind != SpannerKind::Volta && inside)
        });
        // ties into, inside and out of the stretch must still lead to the same pitch
        for m in first_m.saturating_sub(1)..=last_m {
            self.drop_ties_of(part, voice, m);
        }
        Ok(placed)
    }

    /// Remove the ties of a voice in a measure that no longer lead to the same pitch.
    fn drop_ties_of(&mut self, part: usize, voice: usize, m: usize) {
        let pitches = |e: &Event| match &e.content {
            Content::Note { pitches, .. } => pitches.iter().map(|q| q.midi()).collect(),
            Content::Rest => Vec::new(),
        };
        let p = &mut self.parts[part];
        let after: Vec<i32> = p.measures.get(m + 1).and_then(|me| me.voice(voice)).and_then(|es| es.first()).map_or_else(Vec::new, pitches);
        let Some(events) = p.measures.get_mut(m).and_then(|me| me.voice_mut(voice)) else { return };
        for i in 0..events.len() {
            let next = events.get(i + 1).map_or_else(|| after.clone(), pitches);
            if let Content::Note { pitches, tie } = &mut events[i].content {
                *tie = *tie && pitches.iter().any(|q| next.contains(&q.midi()));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Clef, Dynamic, Pitch, Syllabic, TimeSig, PPQ};

    fn pitch(step: u8) -> Vec<Pitch> {
        vec![Pitch { step, alter: 0, octave: 4 }]
    }
    fn r(part: usize, voice: usize, measure: usize, start: u32) -> EventRef {
        EventRef { part, voice, measure, start }
    }
    fn pos(measure: usize, tick: u32) -> SpPos {
        SpPos { measure, tick }
    }
    /// (start, ticks, step, tie) of a voice in a measure; step `None` for a rest.
    fn voice(s: &Score, part: usize, v: usize, m: usize) -> Vec<(u32, u32, Option<u8>, bool)> {
        s.parts[part].measures[m]
            .voice(v)
            .into_iter()
            .flatten()
            .map(|e| match &e.content {
                Content::Note { pitches, tie } => (e.start, e.ticks, Some(pitches[0].step), *tie),
                Content::Rest => (e.start, e.ticks, None, false),
            })
            .collect()
    }
    fn filled(s: &Score) {
        for p in &s.parts {
            assert_eq!(p.measures.len(), s.measures_total());
            for (i, m) in p.measures.iter().enumerate() {
                for events in std::iter::once(&m.events).chain(m.voices.iter().filter(|v| !v.is_empty())) {
                    assert_eq!(events.iter().map(|e| e.ticks).sum::<u32>(), s.measure_len(i), "compás {i}");
                    assert!(events.windows(2).all(|w| w[0].start + w[0].ticks == w[1].start), "huecos en el compás {i}");
                }
            }
        }
    }
    /// C D E F in quarters in measure 0, G whole note in measure 1, two measures free.
    fn score() -> Score {
        let mut s = Score::new("t", TimeSig { num: 4, den: 4 }, 0, 4);
        for (i, step) in [0, 1, 2, 3].into_iter().enumerate() {
            s.put_note(0, 0, 0, i as u32 * PPQ, PPQ, pitch(step)).unwrap();
        }
        s.put_note(0, 0, 1, 0, PPQ * 4, pitch(4)).unwrap();
        s
    }
    fn quarters() -> Vec<EventRef> {
        (0..4).map(|i| r(0, 0, 0, i * PPQ)).collect()
    }

    #[test]
    fn changing_the_value_of_a_note() {
        let mut s = score();
        s.set_dynamic(0, 0, 0, 0, Dynamic::from_name("p")).unwrap();
        s.add_spanner(0, Spanner { kind: SpannerKind::Crescendo, voice: 0, start: pos(0, 0), end: pos(0, PPQ), endings: 0, adjust: Default::default(), part_adjust: Default::default() }).unwrap();
        // shorter: a rest takes the room, the marks and the line stay
        s.set_duration(0, 0, 0, 0, PPQ / 2).unwrap();
        assert_eq!(voice(&s, 0, 0, 0)[..3], [(0, 240, Some(0), false), (240, 240, None, false), (480, 480, Some(1), false)]);
        assert_eq!((s.parts[0].measures[0].events[0].dynamic, s.parts[0].spanners.len()), (Dynamic::from_name("p"), 1));
        // double dotted: 480 + 240 + 120, taking part of the next notes
        s.set_duration(0, 0, 0, 0, 840).unwrap();
        assert_eq!(voice(&s, 0, 0, 0)[..2], [(0, 840, Some(0), false), (840, 120, None, false)]);
        filled(&s);
        // longer than the measure: tied over the barline
        s.set_duration(0, 0, 0, PPQ * 3, PPQ * 2).unwrap();
        assert_eq!(voice(&s, 0, 0, 0).last(), Some(&(1440, 480, Some(3), true)));
        assert_eq!(voice(&s, 0, 0, 1)[0], (0, 480, Some(3), false));
        filled(&s);
        // a breve in 4/4 is two tied wholes, and a value that cannot be written is refused
        s.set_duration(0, 0, 2, 0, PPQ * 8).unwrap();
        assert_eq!(voice(&s, 0, 0, 2), vec![(0, 1920, None, false)]);
        assert!(s.set_duration(0, 0, 0, 0, 45).is_err() && s.set_duration(0, 0, 0, 0, 100).is_err() && s.set_duration(0, 0, 0, 7, 480).is_err());
    }

    #[test]
    fn changing_a_value_inside_a_tuplet_and_dropping_slurs_to_notes_taken() {
        let mut s = score();
        s.add_spanner(0, Spanner { kind: SpannerKind::Slur, voice: 0, start: pos(0, 0), end: pos(0, PPQ), endings: 0, adjust: Default::default(), part_adjust: Default::default() }).unwrap();
        s.set_duration(0, 0, 0, 0, PPQ * 2).unwrap();
        assert!(s.parts[0].spanners.is_empty());
        s.make_tuplet(0, 0, 0, 0, 3, 2).unwrap();
        s.set_dynamic(0, 0, 0, 0, Dynamic::from_name("f")).unwrap();
        // three written quarters in the time of two: a whole note does not fit in the group, a half does
        s.set_duration(0, 0, 0, 0, PPQ * 4).unwrap_err();
        s.set_duration(0, 0, 0, 0, PPQ * 2).unwrap();
        let e = &s.parts[0].measures[0].events[0];
        assert_eq!((e.ticks, e.notated_ticks(), e.dynamic, e.tuplet.is_some()), (640, 960, Dynamic::from_name("f"), true));
        filled(&s);
    }

    #[test]
    fn long_and_double_dotted_values_survive_the_formats() {
        let mut s = Score::new("v", TimeSig { num: 4, den: 2 }, 0, 4);
        s.put_note(0, 0, 0, 0, PPQ * 8, pitch(0)).unwrap();
        s.put_note(0, 0, 1, 0, 840, pitch(1)).unwrap();
        s.put_note(0, 0, 1, 840, 120, pitch(2)).unwrap();
        s.put_note(0, 0, 2, 0, 210, pitch(3)).unwrap();
        s.put_note(0, 0, 2, 210, 30, pitch(4)).unwrap();
        let values = |s: &Score| (0..3).map(|m| voice(s, 0, 0, m)).collect::<Vec<_>>();
        let xml = crate::io::export_musicxml(&s);
        assert!(xml.contains("<type>breve</type>") && xml.contains("<dot/><dot/>"), "{xml}");
        assert_eq!(values(&crate::io::import_musicxml(&xml).unwrap().score), values(&s));
        let bytes = crate::mscx_write::export_mscz(&s, "v").unwrap();
        assert_eq!(values(&crate::mscx::import_mscz(&bytes).unwrap().score), values(&s));
    }

    #[test]
    fn a_measure_is_copied_with_its_marks() {
        let mut s = score();
        s.set_dynamic(0, 0, 0, 0, Dynamic::from_name("p")).unwrap();
        s.set_lyric(0, 0, 0, 0, 0, "la", Syllabic::Single).unwrap();
        s.set_lyric_extend(0, 0, 0, 0, 0, Some(pos(0, PPQ * 2))).unwrap();
        s.add_spanner(0, Spanner { kind: SpannerKind::Slur, voice: 0, start: pos(0, 0), end: pos(0, PPQ * 3), endings: 0, adjust: Default::default(), part_adjust: Default::default() }).unwrap();
        s.add_spanner(0, Spanner { kind: SpannerKind::Crescendo, voice: 0, start: pos(0, 0), end: pos(0, PPQ * 4), endings: 0, adjust: Default::default(), part_adjust: Default::default() }).unwrap();
        s.chords.push(ChordMark { measure: 0, tick: PPQ, root: 0, quality: crate::chords::Quality::Major, bass: 0, manual: true, spelling: None });
        let clip = s.copy(&quarters()).unwrap();
        let done = s.paste(&clip, 0, 0, pos(2, 0)).unwrap();
        assert_eq!((done.first, done.last), (r(0, 0, 2, 0), r(0, 0, 2, PPQ * 3)));
        assert_eq!(voice(&s, 0, 0, 2), voice(&s, 0, 0, 0));
        let e = &s.parts[0].measures[2].events[0];
        assert_eq!((e.dynamic, e.lyrics[0].extend_to), (Dynamic::from_name("p"), Some(pos(2, PPQ * 2))));
        let spans: Vec<_> = s.parts[0].spanners.iter().map(|x| (x.kind, x.start, x.end)).collect();
        assert_eq!(spans[2..], [(SpannerKind::Slur, pos(2, 0), pos(2, PPQ * 3)), (SpannerKind::Crescendo, pos(2, 0), pos(2, PPQ * 4))]);
        assert_eq!(s.chords.iter().map(|c| (c.measure, c.tick)).collect::<Vec<_>>(), vec![(0, PPQ), (2, PPQ)]);
        // pasting over the same place does not duplicate anything
        let once = s.clone();
        s.paste(&clip, 0, 0, pos(2, 0)).unwrap();
        assert_eq!(s, once);
        filled(&s);
    }

    #[test]
    fn pasting_across_a_barline_splits_and_ties() {
        let mut s = score();
        let clip = s.copy(&[r(0, 0, 1, 0)]).unwrap();
        // a whole note pasted on the third beat
        s.paste(&clip, 0, 0, pos(2, PPQ * 2)).unwrap();
        assert_eq!(voice(&s, 0, 0, 2), vec![(0, 960, None, false), (960, 960, Some(4), true)]);
        assert_eq!(voice(&s, 0, 0, 3)[0], (0, 960, Some(4), false));
        filled(&s);
    }

    #[test]
    fn overwriting_shortens_what_it_cuts_and_breaks_ties() {
        let mut s = score();
        s.toggle_tie(0, 0, 0, PPQ * 3).unwrap();
        let clip = s.copy(&[r(0, 0, 0, 0)]).unwrap();
        // inside the whole note: its head stays, the rest of it goes
        s.paste(&clip, 0, 0, pos(1, PPQ * 2)).unwrap();
        assert_eq!(voice(&s, 0, 0, 1), vec![(0, 960, Some(4), false), (960, 480, Some(0), false), (1440, 480, None, false)]);
        // on the note the tie of measure 0 led to
        assert_eq!(voice(&s, 0, 0, 0)[3], (1440, 480, Some(3), false));
        filled(&s);
    }

    #[test]
    fn pasting_past_the_end_adds_measures() {
        let mut s = score();
        let clip = s.copy(&[quarters(), vec![r(0, 0, 1, 0)]].concat()).unwrap();
        s.paste(&clip, 0, 0, pos(3, 0)).unwrap();
        assert_eq!(s.measures_total(), 5);
        assert_eq!(voice(&s, 0, 0, 4), vec![(0, 1920, Some(4), false)]);
        filled(&s);
    }

    #[test]
    fn repeat_pastes_right_after() {
        let mut s = score();
        let done = s.repeat(&[r(0, 0, 0, 0), r(0, 0, 0, PPQ)]).unwrap();
        assert_eq!(voice(&s, 0, 0, 0).iter().map(|e| e.2).collect::<Vec<_>>(), vec![Some(0), Some(1), Some(0), Some(1)]);
        s.repeat(&[done.first, done.last]).unwrap();
        assert_eq!(voice(&s, 0, 0, 1)[0].2, Some(0));
        filled(&s);
    }

    #[test]
    fn several_voices_and_staves_keep_their_places() {
        let mut s = score();
        s.add_part("Bajo", Clef::Bass, 32, false);
        s.put_note(0, 1, 0, 0, PPQ * 2, pitch(5)).unwrap();
        s.put_note(1, 0, 0, 0, PPQ * 4, pitch(6)).unwrap();
        let refs = [quarters(), vec![r(0, 1, 0, 0), r(0, 1, 0, PPQ * 2), r(1, 0, 0, 0)]].concat();
        let clip = s.copy(&refs).unwrap();
        // the cursor voice does not matter for a clip of several voices
        s.paste(&clip, 0, 2, pos(2, 0)).unwrap();
        for (p, v) in [(0, 0), (0, 1), (1, 0)] {
            assert_eq!(voice(&s, p, v, 2), voice(&s, p, v, 0), "pentagrama {p} voz {v}");
        }
        assert!(s.parts[0].measures[2].voice(2).is_none());
        // from the last staff, what does not fit is left out
        s.paste(&clip, 1, 0, pos(3, 0)).unwrap();
        assert_eq!(voice(&s, 1, 0, 3), voice(&s, 0, 0, 0));
        // one voice goes into the voice chosen
        let one = s.copy(&quarters()).unwrap();
        s.paste(&one, 1, 1, pos(1, 0)).unwrap();
        assert_eq!(voice(&s, 1, 1, 1), voice(&s, 0, 0, 0));
        filled(&s);
    }

    #[test]
    fn tuplets_travel_whole_and_do_not_cross_barlines() {
        let mut s = score();
        s.make_tuplet(0, 0, 0, 0, 3, 2).unwrap();
        s.put_note(0, 0, 0, 160, 240, pitch(1)).unwrap();
        // one note of the triplet selects the whole group
        let clip = s.copy(&[r(0, 0, 0, 160)]).unwrap();
        s.paste(&clip, 0, 0, pos(2, PPQ)).unwrap();
        let t = s.parts[0].measures[2].events.iter().filter_map(|e| e.tuplet.map(|t| (e.start, t.start))).collect::<Vec<_>>();
        assert_eq!(t, vec![(480, 480), (640, 480), (800, 480)]);
        filled(&s);
        // run through `Document::edit`, a paste that fails half way leaves the score as it was
        let mut doc = crate::Document::new(s.clone());
        assert_eq!(doc.edit(|d| d.paste(&clip, 0, 0, pos(2, PPQ * 4 - 160))), Err(EditError::BadDuration));
        assert_eq!(doc.score, s);
    }

    #[test]
    fn cutting_leaves_rests_and_takes_the_marks_inside() {
        let mut s = score();
        s.set_dynamic(0, 0, 0, 0, Dynamic::from_name("f")).unwrap();
        s.add_spanner(0, Spanner { kind: SpannerKind::Slur, voice: 0, start: pos(0, 0), end: pos(0, PPQ), endings: 0, adjust: Default::default(), part_adjust: Default::default() }).unwrap();
        s.erase(&quarters()).unwrap();
        assert_eq!(voice(&s, 0, 0, 0), vec![(0, 1920, None, false)]);
        assert!(s.parts[0].spanners.is_empty() && s.parts[0].measures[0].events[0].dynamic.is_none());
        assert!(s.erase(&[]).is_err() && s.copy(&[r(0, 0, 9, 0)]).is_none());
    }
}
