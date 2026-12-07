//! MuseScore writer: produces `.mscx` / `.mscz` files in the MuseScore 4 format.
//!
//! The score model is written in full. Markup that was kept verbatim by the importer
//! (`Event::extras`, `Measure::extras`, `Part::ms`, `Score::ms_style`) is copied back so that
//! dynamics, articulations, lyrics, repeats, instruments and style survive a round trip.

use crate::adjust::{slur_below, Target};
use crate::effects::{Gliss, Tremolo};
use crate::*;
use std::fmt::Write as _;
use std::io::Write as _;

/// Drum kit instrument definition (MuseScore's own, from its Big Band template).
const DRUMSET: &str = include_str!("drumset.xml");

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn gcd(a: i64, b: i64) -> i64 {
    if b == 0 { a.abs() } else { gcd(b, a % b) }
}

/// Fraction of a whole note, reduced ("1/4", "-3/8").
fn frac(ticks: i64) -> String {
    if ticks == 0 {
        return "0/1".into();
    }
    let g = gcd(ticks.abs(), 1920);
    format!("{}/{}", ticks / g, 1920 / g)
}

fn duration_type(ticks: u32) -> Option<(&'static str, u32)> {
    const TYPES: [(&str, u32); 8] = [("breve", 3840), ("whole", 1920), ("half", 960), ("quarter", 480), ("eighth", 240), ("16th", 120), ("32nd", 60), ("64th", 30)];
    for (name, v) in TYPES {
        if ticks == v {
            return Some((name, 0));
        }
        if v >= 60 && ticks == v + v / 2 {
            return Some((name, 1));
        }
        if v >= 120 && ticks == v + v / 2 + v / 4 {
            return Some((name, 2));
        }
    }
    None
}

/// Tonal pitch class (14 = C, one more per fifth up).
fn tpc(p: &Pitch) -> i32 {
    const BASE: [i32; 7] = [0, 2, 4, -1, 1, 3, 5]; // C D E F G A B on the line of fifths
    14 + BASE[p.step as usize % 7] + 7 * p.alter as i32
}

fn instrument_id(program: u8) -> &'static str {
    match program {
        0..=7 => "piano",
        16..=20 => "organ",
        24 => "guitar-nylon",
        25 => "guitar-steel",
        32..=39 => "bass-guitar",
        40 => "violin",
        41 => "viola",
        42 => "violoncello",
        43 => "contrabass",
        46 => "harp",
        48..=51 => "strings-group",
        52..=54 => "voice",
        56 => "trumpet",
        57 => "trombone",
        58 => "tuba",
        60 => "horn",
        65 | 66 => "alto-saxophone",
        68 => "oboe",
        70 => "bassoon",
        71 => "clarinet",
        73 => "flute",
        _ => "piano",
    }
}

fn artic_subtype(a: Artic) -> &'static str {
    match a {
        Artic::Staccato => "articStaccatoAbove",
        Artic::Staccatissimo => "articStaccatissimoAbove",
        Artic::Tenuto => "articTenutoAbove",
        Artic::Accent => "articAccentAbove",
        Artic::Marcato => "articMarcatoAbove",
        Artic::Portato => "articTenutoStaccatoAbove",
        Artic::Mordent => "ornamentMordent",
        Artic::ShortTrill => "ornamentShortTrill",
        Artic::Turn => "ornamentTurn",
        Artic::InvertedTurn => "ornamentTurnInverted",
    }
}

fn short_name(name: &str) -> String {
    let base = name.split(" (").next().unwrap_or(name);
    let s: String = base.chars().take(4).collect();
    format!("{s}.")
}

/// The controllers of a channel NovaScore edits: number, value and the value that need not be written.
fn mixer(p: &Part) -> [(u8, u8, u8); 4] {
    [(7, p.volume, 100), (10, p.pan, crate::PAN_CENTRE), (91, p.reverb, 0), (93, p.chorus, 0)]
}

fn generated_instrument(p: &Part, name: &str) -> String {
    if p.percussion {
        return DRUMSET.replace("<longName>Drum Kit</longName>", &format!("<longName>{}</longName>", esc(name)))
            .replace("<trackName>Drum Kit</trackName>", &format!("<trackName>{}</trackName>", esc(name)));
    }
    // MuseScore wants the strings as they are written (see the reader)
    let chromatic = p.transpose.map_or(0, |t| t.chromatic as i32);
    let strings = p.tuning.as_ref().map_or(String::new(), |t| {
        let list: String = t.iter().map(|&m| format!("
          <string>{}</string>", (m as i32 - chromatic).clamp(0, 127))).collect();
        format!("
        <StringData>
          <frets>25</frets>{list}
          </StringData>")
    });
    let vol: String = mixer(p).iter().filter(|(_, v, usual)| v != usual).map(|(ctrl, v, _)| format!("\n          <controller ctrl=\"{ctrl}\" value=\"{v}\"/>")).collect();
    format!(
        "<Instrument id=\"{id}\">\n        <longName>{n}</longName>\n        <shortName>{s}</shortName>\n        <trackName>{n}</trackName>\n        <minPitchP>0</minPitchP>\n        <maxPitchP>127</maxPitchP>\n        <minPitchA>0</minPitchA>\n        <maxPitchA>127</maxPitchA>{tr}{strings}\n        <Channel>\n          <program value=\"{prog}\"/>{vol}\n          <synti>Fluid</synti>\n          </Channel>\n        </Instrument>",
        strings = strings,
        tr = p.transpose.map_or(String::new(), |t| format!("
        <transposeDiatonic>{}</transposeDiatonic>
        <transposeChromatic>{}</transposeChromatic>", t.diatonic, t.chromatic)),
        id = instrument_id(p.program),
        n = esc(name),
        s = esc(&short_name(name)),
        prog = p.program,
        vol = vol
    )
}

fn generated_staff(p: &Part) -> String {
    if p.tab_staff {
        let lines = p.tuning.as_ref().map_or(6, |t| t.len());
        return format!("<StaffType group=\"tablature\">
          <name>tab{lines}StrCommon</name>
          <lines>{lines}</lines>
          <lineDistance>1.5</lineDistance>
          <durations>0</durations>
          <durationFontName>MuseScore Tab Modern</durationFontName>
          <durationFontSize>15</durationFontSize>
          <durationFontY>0</durationFontY>
          <fretUseTextStyle>1</fretUseTextStyle>
          <fretTextStyle>tab_fret_number</fretTextStyle>
          <linesThrough>0</linesThrough>
          <minimStyle>1</minimStyle>
          <onLines>1</onLines>
          <showRests>1</showRests>
          <stemsDown>1</stemsDown>
          <stemsThrough>0</stemsThrough>
          <upsideDown>0</upsideDown>
          <showTabFingering>1</showTabFingering>
          <useNumbers>1</useNumbers>
          </StaffType>
        <defaultClef>TAB</defaultClef>");
    }
    if p.percussion {
        "<StaffType group=\"percussion\">\n          <name>perc5Line</name>\n          <keysig>0</keysig>\n          </StaffType>\n        <defaultClef>PERC</defaultClef>".into()
    } else {
        let clef = if p.clef == Clef::Treble { String::new() } else { format!("\n        <defaultClef>{}</defaultClef>", p.clef.mscx()) };
        format!("<StaffType group=\"pitched\">\n          <name>stdNormal</name>\n          </StaffType>{clef}")
    }
}

/// True when the part still matches the MuseScore data it was imported with.
fn origin_valid(p: &Part) -> Option<&MsOrigin> {
    p.ms.as_ref().filter(|o| o.name == p.name && o.program == p.program && o.clef == p.clef && o.percussion == p.percussion && o.transpose == p.transpose && o.tuning == p.tuning)
}

/// Groups of consecutive parts that share one MuseScore `<Part>`: the staves of an instrument.
fn part_groups(score: &Score) -> Vec<Vec<usize>> {
    score.instruments().into_iter().map(|r| r.collect()).collect()
}

/// Slur and hairpin markers attached to one event (locations are relative to that event).
#[derive(Default, Clone)]
struct Marks {
    slur_start: Vec<(i32, i64, String)>,
    slur_end: Vec<(i32, i64)>,
    /// (kind, volta endings, volta closed by a repeat, location of the end)
    hp_start: Vec<(SpannerKind, u8, bool, i32, i64, String)>,
    hp_end: Vec<(SpannerKind, i32, i64)>,
    /// Octaves between sounding and written pitch of this event (octave lines).
    oct: i32,
    /// Melisma lengths in ticks past the end of this event, per verse.
    lyric_ext: Vec<(u8, u32)>,
    /// Staves up or down the chord is written on.
    cross: i8,
    /// Transposition of the part: notes also carry the written spelling (`tpc2`).
    transpose: Option<Transpose>,
    /// Tablature position of each pitch (ascending): string (MuseScore counts from 0 at the highest) and fret.
    tab: Vec<Option<(u8, u8)>>,
    /// This staff is a tablature staff (guitar techniques are written there only).
    tab_staff: bool,
    /// The staff belongs to a fretted instrument.
    fretted: bool,
    /// The swing changes here: `(unit, ratio)`.
    swing: Option<(u32, u8)>,
}

/// Move a spanner's ends onto real event boundaries of its voice. Slurs need notes at both
/// ends; a hairpin may end on the closing barline. Returns None when it cannot be placed.
pub(crate) fn snap_spanner(score: &Score, part: &Part, sp: &Spanner) -> Option<(SpPos, SpPos)> {
    let voice = sp.voice as usize;
    let event_at = |m: usize, tick: u32, use_end: bool| -> Option<(u32, &Event)> {
        let evs = part.measures.get(m)?.voice(voice)?;
        let e = evs.iter().find(|e| e.start <= tick && tick < e.start + e.ticks)?;
        Some((if use_end && tick > e.start { e.start + e.ticks } else { e.start }, e))
    };
    let is_note = |e: &Event| matches!(e.content, Content::Note { .. });
    match sp.kind {
        SpannerKind::Slur => {
            let (a, ea) = event_at(sp.start.measure, sp.start.tick, false)?;
            let (b, eb) = event_at(sp.end.measure, sp.end.tick, false)?;
            if !is_note(ea) || !is_note(eb) {
                return None;
            }
            let (a, b) = (SpPos { measure: sp.start.measure, tick: a }, SpPos { measure: sp.end.measure, tick: b });
            (a < b).then_some((a, b))
        }
        _ => {
            let (a, _) = event_at(sp.start.measure, sp.start.tick, false)?;
            let mut end = sp.end;
            if end.tick == 0 && end.measure > 0 {
                end = SpPos { measure: end.measure - 1, tick: score.measure_len(end.measure - 1) };
            }
            let len = score.measure_len(end.measure);
            let b = if end.tick >= len { len } else { event_at(end.measure, end.tick, true)?.0 };
            let (a, b) = (SpPos { measure: sp.start.measure, tick: a }, SpPos { measure: end.measure, tick: b });
            (a < b).then_some((a, b))
        }
    }
}

/// Markers for the events of one voice in one measure, plus end markers on the closing barline.
fn compute_marks(score: &Score, part: &Part, voice: usize, mi: usize, evs: &[Event]) -> (Vec<Marks>, Vec<(SpannerKind, i32, i64)>) {
    let mut marks = vec![Marks::default(); evs.len()];
    for m in &mut marks {
        m.transpose = part.transpose_at(mi);
        m.tab_staff = part.tab_staff;
        m.fretted = part.tuning.is_some() && !part.percussion;
    }
    if let Some(pi) = score.parts.iter().position(|q| std::ptr::eq(q, part)) {
        for (i, e) in evs.iter().enumerate() {
            marks[i].cross = score.cross_target(pi, e.cross).map_or(0, |_| e.cross);
        }
    }
    if part.tuning.is_some() {
        if let Some(pi) = score.parts.iter().position(|q| std::ptr::eq(q, part)) {
            let positions = score.tab_positions(pi, voice);
            for (i, e) in evs.iter().enumerate() {
                if let Some(v) = positions.get(&(mi, e.start)) {
                    marks[i].tab = v.iter().map(|f| f.map(|f| (f.string - 1, f.fret))).collect();
                }
            }
        }
    }
    // Octave lines act on the whole staff, whatever voice they were written in.
    for sp in part.spanners.iter().filter(|s| s.kind.octaves() != 0) {
        for (i, e) in evs.iter().enumerate() {
            let pos = SpPos { measure: mi, tick: e.start };
            if pos >= sp.start && pos < sp.end {
                marks[i].oct += sp.kind.octaves();
            }
        }
    }
    for (i, e) in evs.iter().enumerate() {
        for l in &e.lyrics {
            if let Some(end) = l.extend_to {
                let starts = score.measure_starts(end.measure.max(mi) + 1);
                let (from, to) = (starts[mi] + e.start + e.ticks, starts[end.measure] + end.tick);
                if to > from {
                    marks[i].lyric_ext.push((l.verse, to - from));
                }
            }
        }
    }
    let mut tail = Vec::new();
    let mlen = score.measure_len(mi);
    for sp in part.spanners.iter().filter(|s| s.voice as usize == voice) {
        let Some((a, b)) = snap_spanner(score, part, sp) else { continue };
        let (dm, dt) = (b.measure as i32 - a.measure as i32, b.tick as i64 - a.tick as i64);
        if a.measure == mi {
            if let Some(i) = evs.iter().position(|e| e.start == a.tick) {
                match sp.kind {
                    SpannerKind::Slur => {
                        let voices = part.measures.get(mi).is_some_and(|m| !m.voices.iter().all(Vec::is_empty));
                        let below = slur_below(evs.get(i), part.clef, voices, voice);
                        marks[i].slur_start.push((dm, dt, spanner_adjust_xml(sp.adjust, true, below, "                ")));
                    }
                    k => marks[i].hp_start.push((k, sp.endings, part.measures.get(b.measure).map_or(false, |m| m.end_repeat > 0), dm, dt, spanner_adjust_xml(sp.adjust, false, false, "              "))),
                }
            }
        }
        if b.measure == mi {
            match sp.kind {
                SpannerKind::Slur => {
                    if let Some(i) = evs.iter().position(|e| e.start == b.tick) {
                        marks[i].slur_end.push((-dm, -dt));
                    }
                }
                k if b.tick >= mlen => tail.push((k, -dm, -dt)),
                _ => {
                    if let Some(i) = evs.iter().position(|e| e.start == b.tick) {
                        marks[i].hp_end.push((sp.kind, -dm, -dt));
                    }
                }
            }
        }
    }
    (marks, tail)
}

/// `<visible>`, `<color>` and `<offset>` of an element, in staff spaces.
fn adjust_xml(a: Adjust, indent: &str, offset: bool) -> String {
    let mut s = String::new();
    if a.hidden {
        let _ = writeln!(s, "{indent}<visible>0</visible>");
    }
    if let Some([r, g, b]) = a.color {
        let _ = writeln!(s, "{indent}<color r=\"{r}\" g=\"{g}\" b=\"{b}\" a=\"255\"/>");
    }
    if a.size != 0 {
        let _ = writeln!(s, "{indent}<size>{}</size>", a.size);
    }
    if let Some(b) = a.bold {
        let _ = writeln!(s, "{indent}<bold>{}</bold>", u8::from(b));
    }
    if let Some(i) = a.italic {
        let _ = writeln!(s, "{indent}<italic>{}</italic>", u8::from(i));
    }
    if offset && (a.x != 0 || a.y != 0) {
        let _ = writeln!(s, "{indent}<offset x=\"{}\" y=\"{}\"/>", f64::from(a.x) / 10.0, f64::from(a.y) / 10.0);
    }
    s
}

/// The settings inside a line or slur element. `below`: which side a slur is on, for its curvature.
fn spanner_adjust_xml(a: Adjust, slur: bool, below: bool, indent: &str) -> String {
    let mut s = adjust_xml(a, indent, false);
    let sp = |v: i32| f64::from(v) / 10.0;
    if slur {
        if a.x != 0 || a.y != 0 || a.x2 != 0 || a.y2 != 0 || a.bulge != 0 {
            let bend = if below { a.bulge } else { -a.bulge };
            let _ = write!(
                s,
                "{indent}<SlurSegment>\n{indent}  <no>0</no>\n{indent}  <o1 x=\"{}\" y=\"{}\"/>\n{indent}  <o2 x=\"0\" y=\"{}\"/>\n{indent}  <o3 x=\"0\" y=\"{}\"/>\n{indent}  <o4 x=\"{}\" y=\"{}\"/>\n{indent}  </SlurSegment>\n",
                sp(a.x), sp(a.y), sp(bend), sp(bend), sp(a.x + a.x2), sp(a.y + a.y2)
            );
        }
    } else if a.x != 0 || a.y != 0 || a.x2 != 0 || a.y2 != 0 {
        // without it MuseScore keeps a line level
        if a.y2 != 0 {
            let _ = writeln!(s, "{indent}<diagonal>1</diagonal>");
        }
        let _ = write!(
            s,
            "{indent}<Segment>\n{indent}  <subtype>0</subtype>\n{indent}  <offset x=\"{}\" y=\"{}\"/>\n{indent}  <off2 x=\"{}\" y=\"{}\"/>\n{indent}  </Segment>\n",
            sp(a.x), sp(a.y), sp(a.x2), sp(a.y2)
        );
    }
    s
}

fn write_slur_marker(out: &mut String, indent: &str, start: bool, loc: (i32, i64), how: &str) {
    let _ = writeln!(out, "{indent}<Spanner type=\"Slur\">");
    if start {
        let _ = write!(out, "{indent}  <Slur>\n{how}{indent}    </Slur>\n{indent}  <next>\n{indent}    ");
        write_location(out, loc.0, loc.1);
        let _ = writeln!(out, "\n{indent}    </next>");
    } else {
        let _ = write!(out, "{indent}  <prev>\n{indent}    ");
        write_location(out, loc.0, loc.1);
        let _ = writeln!(out, "\n{indent}    </prev>");
    }
    let _ = writeln!(out, "{indent}  </Spanner>");
}

/// MuseScore element name and body of a line spanner.
fn line_markup(k: SpannerKind, endings: u8, closed: bool) -> (&'static str, String) {
    match k {
        SpannerKind::Trill => ("Trill", "<subtype>trill</subtype>".into()),
        SpannerKind::Volta => {
            let nums: Vec<String> = (1..=8).filter(|n| endings & (1 << (n - 1)) != 0).map(|n| n.to_string()).collect();
            ("Volta", format!("<endHookType>{}</endHookType>\n<beginText>{}</beginText>\n<endings>{}</endings>", u8::from(closed), nums.join(", "), nums.join(",")))
        }
        SpannerKind::Crescendo => ("HairPin", "<subtype>0</subtype>".into()),
        SpannerKind::Decrescendo => ("HairPin", "<subtype>1</subtype>".into()),
        SpannerKind::Ottava8va => ("Ottava", "<subtype>8va</subtype>".into()),
        SpannerKind::Ottava8vb => ("Ottava", "<subtype>8vb</subtype>".into()),
        SpannerKind::Ottava15ma => ("Ottava", "<subtype>15ma</subtype>".into()),
        SpannerKind::Ottava15mb => ("Ottava", "<subtype>15mb</subtype>".into()),
        SpannerKind::Ritardando => ("GradualTempoChange", "<tempoChangeType>ritardando</tempoChangeType>\n<beginText>rit.</beginText>".into()),
        SpannerKind::Accelerando => ("GradualTempoChange", "<tempoChangeType>accelerando</tempoChangeType>\n<beginText>accel.</beginText>".into()),
        _ => ("Pedal", String::new()),
    }
}

fn write_hairpin_marker(out: &mut String, indent: &str, k: SpannerKind, ex: (u8, bool), start: bool, loc: (i32, i64), how: &str) {
    let (name, body) = line_markup(k, ex.0, ex.1);
    let _ = writeln!(out, "{indent}<Spanner type=\"{name}\">");
    if start {
        let _ = write!(out, "{indent}  <{name}>\n{indent}    {body}\n{how}{indent}    </{name}>\n{indent}  <next>\n{indent}    ");
        write_location(out, loc.0, loc.1);
        let _ = writeln!(out, "\n{indent}    </next>");
    } else {
        let _ = write!(out, "{indent}  <prev>\n{indent}    ");
        write_location(out, loc.0, loc.1);
        let _ = writeln!(out, "\n{indent}    </prev>");
    }
    let _ = writeln!(out, "{indent}  </Spanner>");
}

fn write_location(out: &mut String, measures: i32, ticks: i64) {
    out.push_str("<location>");
    if measures != 0 {
        let _ = write!(out, "<measures>{measures}</measures>");
    }
    if ticks != 0 {
        let _ = write!(out, "<fractions>{}</fractions>", frac(ticks));
    }
    out.push_str("</location>");
}

fn has_pitch(e: Option<&Event>, midi: i32) -> bool {
    matches!(e.map(|x| &x.content), Some(Content::Note { pitches, .. }) if pitches.iter().any(|q| q.midi() == midi))
}

/// A tempo mark ("quarter = bpm"); the value is in quarter notes per second.
fn mscx_tempo(bpm: u32, hidden: bool) -> String {
    let visible = if hidden { "\n            <visible>0</visible>" } else { "" };
    format!("<Tempo>\n            <tempo>{:.5}</tempo>\n            <followText>1</followText>{visible}\n            <text><sym>metNoteQuarterUp</sym> = {bpm}</text>\n            </Tempo>", bpm as f64 / 60.0)
}

fn mscx_clef(c: Clef) -> String {
    let t = c.mscx();
    format!("<Clef>\n            <concertClefType>{t}</concertClefType>\n            <transposingClefType>{t}</transposingClefType>\n            </Clef>")
}

/// One voice of one measure.
#[allow(clippy::too_many_arguments)]
fn write_voice(out: &mut String, evs: &[Event], voice: usize, mlen: u32, prev_last: Option<&Event>, next_first: Option<&Event>, indent: &str, marks: &[Marks], tail: &[(SpannerKind, i32, i64)]) {
    let mut i = 0;
    while i < evs.len() {
        let e = &evs[i];
        // Tuplet group starting here?
        let mut group_end = i;
        let mut opened = false;
        if let Some(t) = e.tuplet {
            if i == 0 || evs[i - 1].tuplet != Some(t) {
                group_end = i;
                while group_end + 1 < evs.len() && evs[group_end + 1].tuplet == Some(t) {
                    group_end += 1;
                }
                let span: u32 = evs[i..=group_end].iter().map(|x| x.ticks).sum();
                if let Some((base, 0)) = duration_type(span / t.normal as u32).filter(|_| span % t.normal as u32 == 0) {
                    let _ = writeln!(
                        out,
                        "{indent}<Tuplet>\n{indent}  <normalNotes>{}</normalNotes>\n{indent}  <actualNotes>{}</actualNotes>\n{indent}  <baseNote>{base}</baseNote>\n{indent}  <Number>\n{indent}    <style>Tuplet</style>\n{indent}    <text>{}</text>\n{indent}    </Number>\n{indent}  </Tuplet>",
                        t.normal, t.actual, t.actual
                    );
                    opened = true;
                }
            }
        }
        write_event(out, evs, i, voice, mlen, prev_last, next_first, indent, &marks[i]);
        if opened {
            // find the group end again (events of this group are consecutive)
            let t = e.tuplet.unwrap();
            let mut j = i;
            while j + 1 < evs.len() && evs[j + 1].tuplet == Some(t) {
                j += 1;
            }
            for k in i + 1..=j {
                write_event(out, evs, k, voice, mlen, prev_last, next_first, indent, &marks[k]);
            }
            let _ = writeln!(out, "{indent}<endTuplet/>");
            i = j + 1;
        } else {
            i += 1;
        }
        let _ = group_end;
    }
    for &(k, m, t) in tail {
        write_hairpin_marker(out, indent, k, (0, false), false, (m, t), "");
    }
    // Markup after the last chord
    if let Some(last) = evs.last() {
        for x in last.extras.iter().filter(|x| x.place == ExtraPlace::After) {
            let _ = writeln!(out, "{indent}{}", x.xml.trim());
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn write_event(out: &mut String, evs: &[Event], i: usize, voice: usize, mlen: u32, prev_last: Option<&Event>, next_first: Option<&Event>, indent: &str, mk: &Marks) {
    let e = &evs[i];
    for &(k, m, t) in &mk.hp_end {
        write_hairpin_marker(out, indent, k, (0, false), false, (m, t), "");
    }
    for (k, endings, closed, m, t, how) in &mk.hp_start {
        write_hairpin_marker(out, indent, *k, (*endings, *closed), true, (*m, *t), how);
    }
    if let Some(d) = e.dynamic {
        let how = adjust_xml(e.adjust_of(Target::Dynamic), &format!("{indent}  "), true);
        let _ = writeln!(out, "{indent}<Dynamic>\n{how}{indent}  <subtype>{}</subtype>\n{indent}  </Dynamic>", d.name());
    }
    let swing = mk.swing.map(|(unit, ratio)| format!("{indent}  <swing unit=\"{}\" ratio=\"{ratio}\"/>\n", crate::swing::unit_name(unit)));
    // a change of swing nobody gave words to is kept in a hidden text
    if let (Some(s), None) = (&swing, &e.system_text) {
        let _ = writeln!(out, "{indent}<SystemText>\n{s}{indent}  <visible>0</visible>\n{indent}  <text>Swing</text>\n{indent}  </SystemText>");
    }
    for (tag, text, of) in [("SystemText", &e.system_text, Target::System), ("Expression", &e.expression, Target::Expression)] {
        if let Some(t) = text {
            let mut how = adjust_xml(e.adjust_of(of), &format!("{indent}  "), true);
            if of == Target::System {
                how.insert_str(0, swing.as_deref().unwrap_or(""));
            }
            let _ = writeln!(out, "{indent}<{tag}>\n{how}{indent}  <text>{}</text>\n{indent}  </{tag}>", t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;"));
        }
    }
    if let Some(t) = &e.text {
        let how = adjust_xml(e.adjust_of(Target::Text), &format!("{indent}  "), true);
        let _ = writeln!(out, "{indent}<StaffText>
{how}{indent}  <text>{}</text>
{indent}  </StaffText>", t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;"));
    }
    for x in e.extras.iter().filter(|x| x.place == ExtraPlace::Before) {
        let _ = writeln!(out, "{indent}{}", x.xml.trim());
    }
    if let (Some(f), false) = (e.fermata, e.extras.iter().any(|x| x.xml.starts_with("<Fermata"))) {
        let _ = writeln!(out, "{indent}<Fermata>\n{indent}  <subtype>{}</subtype>\n{indent}  </Fermata>", f.mscx_name(voice % 2 == 1));
    }
    // the two notes of a tremolo are written with twice their length, and say how long they really are
    let starts_pair = evs.get(i + 1).and_then(|n| crate::effects::pair(e, n));
    let in_pair = starts_pair.is_some() || (i > 0 && crate::effects::pair(&evs[i - 1], e).is_some());
    let (dtype, dots) = duration_type(if in_pair { 2 * e.ticks } else { e.notated_ticks() }).unwrap_or(("quarter", 0));
    let dots_xml = if dots > 0 { format!("{indent}  <dots>{dots}</dots>\n") } else { String::new() };
    let own = e.adjust_of(Target::Note);
    match &e.content {
        Content::Rest => {
            if voice == 0 && e.start == 0 && e.ticks == mlen && e.tuplet.is_none() {
                let how = adjust_xml(own, &format!("{indent}  "), false);
                let _ = writeln!(out, "{indent}<Rest>\n{how}{indent}  <durationType>measure</durationType>\n{indent}  <duration>{}</duration>\n{indent}  </Rest>", frac(mlen as i64));
            } else {
                let _ = writeln!(out, "{indent}<Rest>");
                out.push_str(&adjust_xml(own, &format!("{indent}  "), false));
                for x in e.extras.iter().filter(|x| x.place == ExtraPlace::Inside) {
                    let _ = writeln!(out, "{indent}  {}", x.xml.trim());
                }
                let _ = write!(out, "{dots_xml}{indent}  <durationType>{dtype}</durationType>\n{indent}  </Rest>\n");
            }
        }
        Content::Note { pitches, tie } => {
            let prev = if i > 0 { Some(&evs[i - 1]) } else { prev_last };
            let next = evs.get(i + 1).or(next_first);
            let next_in_measure = i + 1 < evs.len();
            for g in &e.grace {
                let _ = writeln!(out, "{indent}<Chord>");
                let _ = writeln!(out, "{indent}  <durationType>{}</durationType>", duration_type(g.ticks).map_or("eighth", |d| d.0));
                if g.slur {
                    let _ = writeln!(out, "{indent}  <Spanner type=\"Slur\">\n{indent}    <Slur>\n{indent}      </Slur>\n{indent}    <next>\n{indent}      <location>\n{indent}        </location>\n{indent}      </next>\n{indent}    </Spanner>");
                }
                let _ = writeln!(out, "{indent}  <{}/>", g.mscx_tag());
                for p in &g.pitches {
                    let tpc2 = mk.transpose.map_or(String::new(), |t| format!("\n{indent}    <tpc2>{}</tpc2>", tpc(&t.to_written(*p))));
                    let _ = writeln!(out, "{indent}  <Note>\n{indent}    <pitch>{}</pitch>\n{indent}    <tpc>{}</tpc>{tpc2}\n{indent}    </Note>", p.midi() - 12 * mk.oct, tpc(p));
                }
                let _ = writeln!(out, "{indent}  </Chord>");
            }
            let _ = writeln!(out, "{indent}<Chord>");
            if let Some(b) = e.beam {
                let _ = writeln!(out, "{indent}  <BeamMode>{}</BeamMode>", b.mscx());
            }
            if mk.cross != 0 {
                let _ = writeln!(out, "{indent}  <staffMove>{}</staffMove>", mk.cross);
            }
            let _ = write!(out, "{dots_xml}{indent}  <durationType>{dtype}</durationType>\n");
            if let Some(d) = e.stem {
                let _ = writeln!(out, "{indent}  <StemDirection>{}</StemDirection>", d.name());
            }
            if in_pair {
                let _ = writeln!(out, "{indent}  <duration>{}</duration>", frac(e.ticks as i64));
            }
            for a in &e.articulations {
                let tag = if a.is_ornament() { "Ornament" } else { "Articulation" };
                let _ = writeln!(out, "{indent}  <{tag}>\n{indent}    <subtype>{}</subtype>\n{indent}    </{tag}>", artic_subtype(*a));
            }
            for l in &e.lyrics {
                let _ = write!(out, "{indent}  <Lyrics>
");
                if l.verse > 0 {
                    let _ = writeln!(out, "{indent}    <no>{}</no>", l.verse);
                }
                match l.syllabic {
                    Syllabic::Single => {}
                    Syllabic::Begin => {
                        let _ = writeln!(out, "{indent}    <syllabic>begin</syllabic>");
                    }
                    Syllabic::Middle => {
                        let _ = writeln!(out, "{indent}    <syllabic>middle</syllabic>");
                    }
                    Syllabic::End => {
                        let _ = writeln!(out, "{indent}    <syllabic>end</syllabic>");
                    }
                }
                if let Some(&(_, t)) = mk.lyric_ext.iter().find(|x| x.0 == l.verse) {
                    let g = {
                        fn gcd(a: u32, b: u32) -> u32 {
                            if b == 0 { a } else { gcd(b, a % b) }
                        }
                        gcd(t, PPQ * 4)
                    };
                    let _ = writeln!(out, "{indent}    <ticks_f>{}/{}</ticks_f>", t / g, PPQ * 4 / g);
                }
                let _ = writeln!(out, "{indent}    <text>{}</text>
{indent}    </Lyrics>", l.text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;"));
            }
            // Hammer-on / pull-off: a spanner between the chords, written like a slur (tablature staff only)
            if mk.tab_staff {
                let next_note = matches!(next.map(|x| &x.content), Some(Content::Note { .. }));
                let prev_hammer = prev.map_or(false, |pv| pv.tech == Some(Tech::Hammer) && matches!(pv.content, Content::Note { .. }));
                if prev_hammer {
                    let pstart = prev.map_or(0, |x| x.start as i64);
                    let (m, t) = if i > 0 { (0, pstart - e.start as i64) } else { (-1, pstart - e.start as i64) };
                    let _ = write!(out, "{indent}  <Spanner type=\"HammerOnPullOff\">\n{indent}    <prev>\n{indent}      ");
                    write_location(out, m, t);
                    let _ = writeln!(out, "\n{indent}      </prev>\n{indent}    </Spanner>");
                }
                if e.tech == Some(Tech::Hammer) && next_note {
                    let (m, t) = if next_in_measure { (0, next.unwrap().start as i64 - e.start as i64) } else { (1, -(e.start as i64)) };
                    let _ = write!(out, "{indent}  <Spanner type=\"HammerOnPullOff\">\n{indent}    <HammerOnPullOff/>\n{indent}    <next>\n{indent}      ");
                    write_location(out, m, t);
                    let _ = writeln!(out, "\n{indent}      </next>\n{indent}    </Spanner>");
                }
            }
            if let Some(at) = e.grace.iter().position(|g| g.slur) {
                let _ = writeln!(out, "{indent}  <Spanner type=\"Slur\">\n{indent}    <prev>\n{indent}      <location>\n{indent}        <grace>{at}</grace>\n{indent}        </location>\n{indent}      </prev>\n{indent}    </Spanner>");
            }
            for &loc in &mk.slur_end {
                write_slur_marker(out, &format!("{indent}  "), false, loc, "");
            }
            for (m, t, how) in &mk.slur_start {
                write_slur_marker(out, &format!("{indent}  "), true, (*m, *t), how);
            }
            for x in e.extras.iter().filter(|x| x.place == ExtraPlace::Inside) {
                let _ = writeln!(out, "{indent}  {}", x.xml.trim());
            }
            if (own.hidden || own.color.is_some()) && !e.extras.iter().any(|x| x.xml.starts_with("<Stem>")) {
                let how = adjust_xml(own, &format!("{indent}    "), false);
                let _ = writeln!(out, "{indent}  <Stem>\n{how}{indent}    </Stem>");
            }
            for (pk, p) in pitches.iter().enumerate() {
                let midi = p.midi();
                // Under an octave line MuseScore stores the written pitch.
                let written = midi - 12 * mk.oct;
                let _ = writeln!(out, "{indent}  <Note>");
                out.push_str(&adjust_xml(own, &format!("{indent}    "), false));
                for x in e.extras.iter().filter(|x| x.place == ExtraPlace::Note(written)) {
                    let _ = writeln!(out, "{indent}    {}", x.xml.trim());
                }
                // Tie to the next event (same pitch), and from the previous one.
                let tie_next = *tie && has_pitch(next, midi);
                let tie_prev = matches!(prev.map(|x| &x.content), Some(Content::Note { tie: true, .. })) && has_pitch(prev, midi);
                if tie_next || tie_prev {
                    let _ = writeln!(out, "{indent}    <Spanner type=\"Tie\">");
                    if tie_next {
                        let (m, t) = if next_in_measure { (0, next.unwrap().start as i64 - e.start as i64) } else { (1, -(e.start as i64)) };
                        let _ = write!(out, "{indent}      <Tie>\n{indent}        </Tie>\n{indent}      <next>\n{indent}        ");
                        write_location(out, m, t);
                        let _ = writeln!(out, "\n{indent}        </next>");
                    }
                    if tie_prev {
                        // previous event is in this measure unless this is the first one
                        let pstart = prev.map_or(0, |x| x.start as i64);
                        let (m, t) = if i > 0 { (0, pstart - e.start as i64) } else { (-1, pstart - e.start as i64) };
                        let _ = write!(out, "{indent}      <prev>\n{indent}        ");
                        write_location(out, m, t);
                        let _ = writeln!(out, "\n{indent}        </prev>");
                    }
                    let _ = writeln!(out, "{indent}      </Spanner>");
                }
                // Glissando to the next note, a spanner of the highest note like the slide below
                if pk + 1 == pitches.len() && !mk.tab_staff {
                    let is_note = |x: Option<&Event>| matches!(x.map(|x| &x.content), Some(Content::Note { .. }));
                    if let Some(g) = e.gliss.filter(|_| is_note(next)) {
                        let subtype = if g == Gliss::Wavy { "<subtype>1</subtype>" } else { "" };
                        let (m, t) = if next_in_measure { (0, next.map_or(0, |x| x.start as i64) - e.start as i64) } else { (1, -(e.start as i64)) };
                        let _ = write!(out, "{indent}    <Spanner type=\"Glissando\">\n{indent}      <Glissando>{subtype}</Glissando>\n{indent}      <next>\n{indent}        ");
                        write_location(out, m, t);
                        let _ = writeln!(out, "\n{indent}        </next>\n{indent}      </Spanner>");
                    }
                    if prev.and_then(|p| p.gliss).is_some() && is_note(prev) {
                        let pstart = prev.map_or(0, |x| x.start as i64);
                        let (m, t) = if i > 0 { (0, pstart - e.start as i64) } else { (-1, pstart - e.start as i64) };
                        let _ = write!(out, "{indent}    <Spanner type=\"Glissando\">\n{indent}      <prev>\n{indent}        ");
                        write_location(out, m, t);
                        let _ = writeln!(out, "\n{indent}        </prev>\n{indent}      </Spanner>");
                    }
                }
                // Slide: a glissando from the highest note of this chord to the highest of the next (tablature staff only),
                // written like a tie (a note-level spanner).
                if pk + 1 == pitches.len() && mk.tab_staff {
                    let kind = |t: Option<Tech>| match t {
                        Some(Tech::Slide) => Some(("Glissando", "<Glissando/>")),
                        _ => None,
                    };
                    let next_note = matches!(next.map(|x| &x.content), Some(Content::Note { .. }));
                    let prev_note = matches!(prev.map(|x| &x.content), Some(Content::Note { .. }));
                    let start = kind(e.tech).filter(|_| next_note);
                    let end = prev.and_then(|pv| kind(pv.tech)).filter(|_| prev_note);
                    if let Some((name, el)) = start {
                        let (m, t) = if next_in_measure { (0, next.unwrap().start as i64 - e.start as i64) } else { (1, -(e.start as i64)) };
                        let _ = write!(out, "{indent}    <Spanner type=\"{name}\">\n{indent}      {el}\n{indent}      <next>\n{indent}        ");
                        write_location(out, m, t);
                        let _ = writeln!(out, "\n{indent}        </next>\n{indent}      </Spanner>");
                    }
                    if let Some((name, _)) = end {
                        let pstart = prev.map_or(0, |x| x.start as i64);
                        let (m, t) = if i > 0 { (0, pstart - e.start as i64) } else { (-1, pstart - e.start as i64) };
                        let _ = write!(out, "{indent}    <Spanner type=\"{name}\">\n{indent}      <prev>\n{indent}        ");
                        write_location(out, m, t);
                        let _ = writeln!(out, "\n{indent}        </prev>\n{indent}      </Spanner>");
                    }
                }
                if mk.fretted {
                    let kept = |tag: &str| e.extras.iter().any(|x| x.place == ExtraPlace::Note(written) && x.xml.starts_with(tag));
                    // a bend of MuseScore's own curve kind, on the highest note of the chord: it needs no arrival note
                    if let (Some(Tech::Bend(n)), true) = (e.tech, pk + 1 == pitches.len() && !kept("<Bend")) {
                        let _ = writeln!(out, "{indent}    <Bend>");
                        for &(time, share) in e.guitar.bend.curve() {
                            let _ = writeln!(out, "{indent}      <point time=\"{time}\" pitch=\"{}\" vibrato=\"0\"/>", share * n as u32 * 50);
                        }
                        let _ = writeln!(out, "{indent}      </Bend>");
                    }
                    if (e.guitar.dead || e.guitar.harmonic) && !kept("<head>") {
                        let _ = writeln!(out, "{indent}    <head>{}</head>", if e.guitar.dead { "cross" } else { "diamond" });
                    }
                    if e.guitar.dead && !kept("<dead>") {
                        let _ = writeln!(out, "{indent}    <dead>1</dead>");
                    }
                }
                let tpc2 = mk.transpose.map_or(String::new(), |t| format!("\n{indent}    <tpc2>{}</tpc2>", tpc(&t.to_written(*p))));
                let fret = mk.tab.get(pk).copied().flatten().map_or(String::new(), |(string, fret)| format!("\n{indent}    <fret>{fret}</fret>\n{indent}    <string>{string}</string>"));
                if let Some(f) = e.fingers.get(pk).filter(|f| !f.is_empty()).filter(|_| !mk.tab_staff) {
                    let _ = writeln!(out, "{indent}    <Fingering>\n{indent}      <text>{}</text>\n{indent}      </Fingering>", esc(f));
                }
                let _ = writeln!(out, "{indent}    <pitch>{written}</pitch>\n{indent}    <tpc>{}</tpc>{tpc2}{fret}\n{indent}    </Note>", tpc(p));
            }
            // an arpeggio or tremolo MuseScore had with settings of its own is written as it was
            let kept = |tag: &str| e.extras.iter().any(|x| x.xml.starts_with(tag));
            if let Some(a) = e.arpeggio.filter(|_| !kept("<Arpeggio")) {
                let _ = writeln!(out, "{indent}  <Arpeggio>\n{indent}    <subtype>{}</subtype>\n{indent}    </Arpeggio>", a.mscx());
            }
            let tremolo = match (starts_pair, e.tremolo) {
                (Some(n), _) => Some(("TremoloTwoChord", 'c', n)),
                (None, Some(Tremolo::Single(n))) => Some(("TremoloSingleChord", 'r', n)),
                _ => None,
            };
            if let Some((tag, letter, n)) = tremolo.filter(|_| !kept("<Tremolo")) {
                let _ = writeln!(out, "{indent}  <{tag}>\n{indent}    <subtype>{letter}{}</subtype>\n{indent}    </{tag}>", 4u32 << n);
            }
            let _ = writeln!(out, "{indent}  </Chord>");
        }
    }
    // kept markup of a breath with settings of its own is written instead of ours
    let kept = |x: &Extra, place: ExtraPlace| x.place == place && x.xml.starts_with("<Breath");
    if let Some(br) = e.breath {
        if !e.extras.iter().any(|x| kept(x, ExtraPlace::After)) && !evs.get(i + 1).map(|n| &n.extras).or(next_first.map(|n| &n.extras)).is_some_and(|xs| xs.iter().any(|x| kept(x, ExtraPlace::Before))) {
            let _ = writeln!(out, "{indent}<Breath>\n{indent}  <symbol>{}</symbol>\n{indent}  </Breath>", br.mscx_name());
        }
    }
}

/// Write the score as a MuseScore 4 `.mscx` document.
/// MuseScore shows a tablature as a second staff of the part: a copy of the notes with a tablature staff type.
/// Returns the score with that twin after every part that has a tuning.
fn with_tab_twins(score: &Score) -> Score {
    let mut out = score.clone();
    out.parts.clear();
    for p in &score.parts {
        out.parts.push(p.clone());
        if p.tuning.is_some() && p.tab_only && !p.percussion {
            // tablature only: the part itself becomes the tablature staff
            let last = out.parts.last_mut().expect("just pushed");
            last.ms = None;
            last.tab_staff = true;
        } else if p.tuning.is_some() && !p.percussion {
            let mut twin = p.clone();
            twin.name = format!("{} (2)", p.name);
            twin.ms = None;
            twin.tab_staff = true;
            twin.joined = true;
            (twin.group, twin.in_group) = (None, p.group.is_some() || p.in_group);
            twin.spanners.clear();
            for m in &mut twin.measures {
                m.extras.clear();
                for e in m.events.iter_mut().chain(m.voices.iter_mut().flatten()) {
                    e.extras.clear();
                    e.dynamic = None;
                    e.articulations.clear();
                    e.fermata = None;
                    e.breath = None;
                    e.arpeggio = None;
                    e.gliss = None;
                    e.system_text = None;
                    e.expression = None;
                    e.lyrics.clear();
                    e.text = None;
                }
            }
            out.parts.push(twin);
        }
    }
    out
}

pub fn export_mscx(score: &Score) -> String {
    crate::excerpts::linked_tabs(write_mscx(score))
}

/// Palm mute, let ring and vibrato are lines over the notes that have them, one after another: written as MuseScore
/// writes its lines, with the start on the first note and the other end where the last one stops.
fn with_guitar_lines(score: &Score) -> Score {
    let mut out = score.clone();
    let n_measures = score.parts.iter().map(|p| p.measures.len()).max().unwrap_or(0);
    for (pi, part) in score.parts.iter().enumerate() {
        if part.tuning.is_none() || part.percussion {
            continue;
        }
        let kinds: [(&str, &str, fn(&Event) -> bool); 3] = [
            ("PalmMute", "<PalmMute/>", |e| e.guitar.palm_mute),
            ("LetRing", "<LetRing/>", |e| e.guitar.let_ring),
            ("Vibrato", "<Vibrato><subtype>guitarVibrato</subtype></Vibrato>", |e| e.guitar.vibrato),
        ];
        for (name, element, has) in kinds {
            for voice in 0..crate::MAX_VOICES {
                let events: Vec<(usize, &Event)> = part.measures.iter().enumerate().flat_map(|(mi, m)| m.voice(voice).into_iter().flatten().map(move |e| (mi, e))).collect();
                let mut i = 0;
                while i < events.len() {
                    if !has(events[i].1) {
                        i += 1;
                        continue;
                    }
                    let mut j = i;
                    // the next one goes on the line when it follows without a gap
                    while j + 1 < events.len() && has(events[j + 1].1) {
                        let ((m, a), (n, b)) = (events[j], events[j + 1]);
                        let follows = (m == n && a.start + a.ticks == b.start) || (n == m + 1 && b.start == 0 && a.start + a.ticks >= score.measure_len(m));
                        if !follows {
                            break;
                        }
                        j += 1;
                    }
                    let (from_m, from) = (events[i].0, events[i].1.start);
                    let (mut to_m, last) = events[j];
                    let mut to = last.start + last.ticks;
                    // where the end mark goes: before the event that starts there, or after the last one of the measure
                    let next = events.get(j + 1).copied();
                    let (at, place) = match next {
                        Some((n, e)) if n == to_m && e.start == to => ((n, e.start), ExtraPlace::Before),
                        Some((n, e)) if n == to_m + 1 && e.start == 0 && to >= score.measure_len(to_m) && n < n_measures => {
                            (to_m, to) = (n, 0);
                            ((n, 0), ExtraPlace::Before)
                        }
                        _ => ((events[j].0, last.start), ExtraPlace::After),
                    };
                    let mut start_xml = format!("<Spanner type=\"{name}\">{element}<next>");
                    write_location(&mut start_xml, to_m as i32 - from_m as i32, to as i64 - from as i64);
                    start_xml.push_str("</next></Spanner>");
                    let mut end_xml = format!("<Spanner type=\"{name}\"><prev>");
                    write_location(&mut end_xml, from_m as i32 - to_m as i32, from as i64 - to as i64);
                    end_xml.push_str("</prev></Spanner>");
                    for (spot, place, xml) in [((from_m, from), ExtraPlace::Before, start_xml), (at, place, end_xml)] {
                        let list = out.parts[pi].measures[spot.0].voice_mut(voice);
                        if let Some(e) = list.and_then(|v| v.iter_mut().find(|e| e.start == spot.1)) {
                            e.extras.push(Extra { place, xml });
                        }
                    }
                    i = j + 1;
                }
            }
        }
    }
    out
}

/// The document before its tablature staves are linked and without parts.
fn write_mscx(score: &Score) -> String {
    let twins;
    let score = if score.parts.iter().any(|p| p.tuning.is_some() && !p.percussion) {
        twins = with_guitar_lines(&with_tab_twins(score));
        &twins
    } else {
        score
    };
    let n_measures = score.parts.iter().map(|p| p.measures.len()).max().unwrap_or(0);
    let mut x = String::new();
    x.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<museScore version=\"4.60\">\n  <Score>\n");
    x.push_str("    <LayerTag id=\"0\" tag=\"default\"></LayerTag>\n    <currentLayer>0</currentLayer>\n    <Division>480</Division>\n");
    x.push_str("    <showInvisible>1</showInvisible>\n    <showUnprintable>1</showUnprintable>\n    <showFrames>1</showFrames>\n    <showMargins>0</showMargins>\n");
    if let Some(s) = score.global_swing() {
        let _ = writeln!(x, "    <Style>\n      <swingRatio>{}</swingRatio>\n      <swingUnit>{}</swingUnit>\n      </Style>", s.ratio, crate::swing::unit_name(s.unit));
    }
    for (name, value) in [
        ("arranger", ""),
        ("composer", score.composer.as_str()),
        ("copyright", score.copyright.as_str()),
        ("lyricist", score.lyricist.as_str()),
        ("movementNumber", ""),
        ("movementTitle", ""),
        ("source", ""),
        ("subtitle", score.subtitle.as_str()),
        ("translator", ""),
        ("workNumber", ""),
        ("workTitle", score.title.as_str()),
    ] {
        let _ = writeln!(x, "    <metaTag name=\"{name}\">{}</metaTag>", esc(value));
    }

    // ---- parts
    let groups = part_groups(score);
    // brackets read from a file are written back as they came; once the arrangement changes they are made again
    let own = score.parts.iter().filter_map(origin_valid).any(|o| o.staff_xml.contains("<bracket ") || o.staff_xml.contains("<barLineSpan"));
    let families = score.groups();
    for g in &groups {
        x.push_str("    <Part>\n");
        for (k, &pi) in g.iter().enumerate() {
            let p = &score.parts[pi];
            let mut inner = origin_valid(p).map_or_else(|| generated_staff(p), |o| o.staff_xml.clone());
            if !own {
                let family = families.iter().find(|(r, _)| r.contains(&pi));
                if let Some((r, f)) = family.filter(|(r, _)| r.start == pi) {
                    let _ = write!(inner, "\n        <bracket type=\"{}\" span=\"{}\" col=\"0\" visible=\"1\"/>", f.kind.mscx(), r.len());
                }
                // a brace over the staves of one instrument, inside the bracket of its family
                let tab = g.iter().any(|&i| score.parts[i].tab_staff);
                if g.len() > 1 && !tab && k == 0 && !family.is_some_and(|(r, f)| f.kind == crate::groups::GroupKind::Brace && r.len() == g.len()) {
                    let _ = write!(inner, "\n        <bracket type=\"1\" span=\"{}\" col=\"{}\" visible=\"1\"/>", g.len(), u8::from(family.is_some()));
                }
                // barlines run through the staves of one instrument and, when asked, of a family
                let within = k + 1 < g.len() && !tab;
                let across = family.is_some_and(|(r, f)| f.barlines && pi + 1 < r.end);
                if within || across {
                    inner.push_str("\n        <barLineSpan>1</barLineSpan>");
                }
            }
            let _ = writeln!(x, "      <Staff id=\"{}\">{}</Staff>", pi + 1, inner);
        }
        let first = &score.parts[g[0]];
        let name = first.name.clone();
        let _ = writeln!(x, "      <trackName>{}</trackName>", esc(&name));
        let inst = origin_valid(first).map(|o| o.instrument_xml.clone()).unwrap_or_else(|| generated_instrument(first, &name));
        let _ = writeln!(x, "      {}", inst.trim());
        x.push_str("      </Part>\n");
    }

    // ---- staves
    let starts_of = |mi: usize| score.time_changes.iter().find(|c| c.measure == mi).map(|c| c.time);
    for (pi, part) in score.parts.iter().enumerate() {
        let _ = writeln!(x, "    <Staff id=\"{}\">", pi + 1);
        if pi == 0 {
            let _ = write!(x, "      <VBox>\n        <height>10</height>\n        <Text>\n          <style>title</style>\n          <text>{}</text>\n          </Text>\n", esc(&score.title));
            for (style, value) in [("subtitle", &score.subtitle), ("composer", &score.composer), ("lyricist", &score.lyricist)] {
                if !value.is_empty() {
                    let _ = write!(x, "        <Text>\n          <style>{style}</style>\n          <text>{}</text>\n          </Text>\n", esc(value));
                }
            }
            x.push_str("        </VBox>\n");
        }
        for mi in 0..n_measures {
            let Some(m) = part.measures.get(mi) else { break };
            let mlen = score.measure_len(mi);
            let nominal = score.time_at(mi).measure_ticks();
            if let Some(f) = m.frame.as_ref().filter(|_| pi == 0 && mi > 0) {
                let _ = writeln!(x, "      <VBox>\n        <height>{}</height>", f.height as f64 / 10.0);
                if !f.text.is_empty() {
                    let _ = write!(x, "        <Text>\n          <style>frame</style>\n          <text>{}</text>\n          </Text>\n", esc(&f.text));
                }
                x.push_str("        </VBox>\n");
            }
            if mlen == nominal {
                x.push_str("      <Measure>\n");
            } else {
                let _ = writeln!(x, "      <Measure len=\"{}\">", frac(mlen as i64));
                // a pick-up bar does not count in the numbering
                if mi == 0 && mlen < nominal && !m.extras.iter().any(|e| e.contains("<irregular>")) {
                    x.push_str("        <irregular>1</irregular>\n");
                }
            }
            if let Some(b) = m.layout_break.filter(|_| pi == 0) {
                let _ = writeln!(x, "        <LayoutBreak>\n          <subtype>{}</subtype>\n          </LayoutBreak>", b.mscx());
            }
            if m.start_repeat {
                x.push_str("        <startRepeat/>\n");
            }
            if m.end_repeat > 0 {
                let _ = writeln!(x, "        <endRepeat>{}</endRepeat>", m.end_repeat);
            }
            for frag in &m.extras {
                let _ = writeln!(x, "        {}", frag.trim());
            }
            if pi == 0 {
                for mk in &m.markers {
                    let (style, subtype, text) = match mk {
                        Marker::Segno => ("repeat_left", "segno", "<sym>segno</sym>"),
                        Marker::Coda => ("repeat_left", "codab", "<sym>coda</sym>"),
                        Marker::ToCoda => ("repeat_right", "coda", "To Coda"),
                        Marker::Fine => ("repeat_right", "fine", "Fine"),
                    };
                    let _ = writeln!(x, "        <Marker>
          <style>{style}</style>
          <subtype>{subtype}</subtype>
          <text>{text}</text>
          <label>{subtype}</label>
          </Marker>");
                }
                if let Some(j) = m.jump {
                    let to = if j.to_segno() { "segno" } else { "start" };
                    let until = if j.al_fine() { "fine" } else if j.al_coda() { "coda" } else { "end" };
                    let cont = if j.al_coda() { "codab" } else { "" };
                    let _ = writeln!(x, "        <Jump>
          <style>repeat_right</style>
          <text>{}</text>
          <jumpTo>{to}</jumpTo>
          <playUntil>{until}</playUntil>
          <continueAt>{cont}</continueAt>
          </Jump>", j.text());
                }
            }
            for v in 0..m.voice_count() {
                let Some(evs) = m.voice(v) else { continue };
                // The capo: a mark on the first note or rest of the staff. The tablature twin carries it unseen.
                let with_capo: Vec<Event>;
                let evs: &[Event] = if part.capo > 0 && mi == 0 && v == 0 && !evs.is_empty() {
                    let mut owned = evs.to_vec();
                    let hide = if part.tab_staff && !part.tab_only { "<visible>0</visible>" } else { "" };
                    let xml = format!("<Capo>
            <fretPosition>{}</fretPosition>
            {hide}<style>staff</style>
            <text>Cejilla {}</text>
            </Capo>", part.capo, part.capo);
                    owned[0].extras.insert(0, Extra { place: ExtraPlace::Before, xml });
                    with_capo = owned;
                    &with_capo
                } else {
                    evs
                };
                // Cifrado: un <Harmony> antes del evento que suena en el tick del acorde (el primer pentagrama, primera voz).
                let with_chords: Vec<Event>;
                let evs: &[Event] = if pi == 0 && v == 0 && (score.chords.iter().any(|c| c.measure == mi) || score.diagrams.iter().any(|d| d.measure == mi)) {
                    let mut owned = evs.to_vec();
                    // MuseScore ancla el cifrado a una nota: un acorde a mitad de nota larga se adelanta al inicio de la
                    // nota y, si caen varios en la misma, se queda el primero.
                    // the file holds the symbol as it is read: written, unless the score shows concert pitch
                    let (semitones, steps) = if score.concert_pitch { (0, 0) } else { score.chord_shift(0, mi) };
                    let concert = score.key_at(mi);
                    let fifths = score.parts[0].transpose_at(mi).filter(|_| !score.concert_pitch).map_or(concert, |t| t.written_fifths(concert));
                    for c in score.chords.iter().filter(|c| c.measure == mi) {
                        if let Some(e) = owned.iter_mut().find(|e| e.start <= c.tick && c.tick < e.start + e.ticks) {
                            if e.extras.iter().any(|x| x.xml.starts_with("<Harmony>") && x.place == ExtraPlace::Before) {
                                continue;
                            }
                            e.extras.insert(0, Extra { place: ExtraPlace::Before, xml: c.moved(-semitones, -steps).mscx_harmony(fifths) });
                        }
                    }
                    // fret diagrams go in the same place, before the symbol
                    for d in score.diagrams.iter().filter(|d| d.measure == mi) {
                        if let Some(e) = owned.iter_mut().find(|e| e.start <= d.tick && d.tick < e.start + e.ticks) {
                            if !e.extras.iter().any(|x| x.xml.starts_with("<FretDiagram>") && x.place == ExtraPlace::Before) {
                                e.extras.insert(0, Extra { place: ExtraPlace::Before, xml: d.mscx() });
                            }
                        }
                    }
                    with_chords = owned;
                    &with_chords
                } else {
                    evs
                };
                // Bajo cifrado: un <FiguredBass> antes de la nota, con su duración.
                let with_figures: Vec<Event>;
                let evs: &[Event] = if evs.iter().any(|e| e.figures.is_some()) {
                    let mut owned = evs.to_vec();
                    for e in owned.iter_mut() {
                        let Some(levels) = e.figures.as_deref().and_then(crate::figured::parse) else { continue };
                        if !e.extras.iter().any(|x| x.xml.starts_with("<FiguredBass>") && x.place == ExtraPlace::Before) {
                            e.extras.insert(0, Extra { place: ExtraPlace::Before, xml: crate::figured::mscx(&levels, &frac(e.ticks as i64)) });
                        }
                    }
                    with_figures = owned;
                    &with_figures
                } else {
                    evs
                };
                // Tempo changes go before the event that starts there (in any voice; else the one sounding in voice 1).
                let with_tempo: Vec<Event>;
                let mut evs = evs;
                if pi == 0 {
                    let starts_in = |v: usize, tick: u32| m.voice(v).map_or(false, |e| e.iter().any(|e| e.start == tick));
                    let here: Vec<(u32, String)> = score
                        .tempo_changes
                        .iter()
                        .filter(|c| c.measure == mi && (0..m.voice_count()).find(|&w| starts_in(w, c.tick)).unwrap_or(0) == v)
                        .map(|c| (c.tick, mscx_tempo(c.bpm, c.hidden)))
                        .collect();
                    if !here.is_empty() {
                        let mut owned = evs.to_vec();
                        for (tick, xml) in here {
                            if let Some(e) = owned.iter_mut().find(|e| e.start <= tick && tick < e.start + e.ticks) {
                                e.extras.insert(0, Extra { place: ExtraPlace::Before, xml });
                            }
                        }
                        with_tempo = owned;
                        evs = &with_tempo;
                    }
                }
                // Clef changes inside the measure, like the tempo ones.
                let with_clefs: Vec<Event>;
                {
                    let starts_in = |v: usize, tick: u32| m.voice(v).map_or(false, |e| e.iter().any(|e| e.start == tick));
                    let here: Vec<_> = part
                        .clef_changes
                        .iter()
                        .filter(|c| !part.percussion && c.measure == mi && c.tick > 0 && (0..m.voice_count()).find(|&w| starts_in(w, c.tick)).unwrap_or(0) == v)
                        .collect();
                    if !here.is_empty() {
                        let mut owned = evs.to_vec();
                        for c in here {
                            if let Some(e) = owned.iter_mut().find(|e| e.start <= c.tick && c.tick < e.start + e.ticks) {
                                e.extras.insert(0, Extra { place: ExtraPlace::Before, xml: mscx_clef(c.clef) });
                            }
                        }
                        with_clefs = owned;
                        evs = &with_clefs;
                    }
                }
                x.push_str("        <voice>\n");
                if v == 0 {
                    if mi == 0 || starts_of(mi).is_some() {
                        let t = score.time_at(mi);
                        let _ = writeln!(x, "          <TimeSig>\n            <sigN>{}</sigN>\n            <sigD>{}</sigD>\n            </TimeSig>", t.num, t.den);
                    }
                    if let Some(c) = part.instrument_changes.iter().find(|c| c.measure == mi && !part.joined) {
                        let mut other = part.clone();
                        (other.name, other.program, other.transpose, other.tuning) = (c.name.clone(), c.program, c.transpose, None);
                        let _ = writeln!(x, "          <InstrumentChange>\n            {}\n            <init>1</init>\n            <text>{}</text>\n            </InstrumentChange>", generated_instrument(&other, &c.name), esc(&c.name));
                    }
                    if mi > 0 && !part.percussion {
                        let written = |m: usize| part.transpose_at(m).map_or(score.part_key_at(pi, m), |t| t.written_fifths(score.part_key_at(pi, m)));
                        if score.part_key_at(pi, mi) != score.part_key_at(pi, mi - 1) || written(mi) != written(mi - 1) {
                            let c = KeyChange { measure: mi, fifths: score.part_key_at(pi, mi) };
                            let actual = part.transpose_at(mi).map_or(String::new(), |t| format!("\n            <actualKey>{}</actualKey>", t.written_fifths(c.fifths)));
                            let _ = writeln!(x, "          <KeySig>\n            <concertKey>{}</concertKey>{actual}\n            </KeySig>", c.fifths);
                        }
                    }
                    if mi == 0 {
                        if !part.percussion {
                            let actual = part.transpose.map_or(String::new(), |t| format!("\n            <actualKey>{}</actualKey>", t.written_fifths(score.part_key_at(pi, 0))));
                            let _ = writeln!(x, "          <KeySig>\n            <concertKey>{}</concertKey>{actual}\n            </KeySig>", score.part_key_at(pi, 0));
                        }
                        if pi == 0 {
                            let _ = writeln!(x, "          {}", mscx_tempo(score.tempo, false));
                        }
                    }
                }
                let prev_last = if mi > 0 { part.measures[mi - 1].voice(v).and_then(|e| e.last()) } else { None };
                let next_first = part.measures.get(mi + 1).and_then(|n| n.voice(v)).and_then(|e| e.first());
                if let Some(r) = part.measures[mi].rehearsal.as_ref().filter(|_| pi == 0 && v == 0) {
                    let _ = writeln!(x, "          <RehearsalMark>
{}            <text>{}</text>
            </RehearsalMark>", adjust_xml(part.measures[mi].rehearsal_adjust, "            ", true), esc(r));
                }
                let (mut marks, tail) = compute_marks(score, part, v, mi, evs);
                // swing after the start goes with a system text; the one of the whole piece is a style setting
                for c in score.swing.iter().filter(|c| pi == 0 && v == 0 && c.measure == mi && (c.measure, c.tick) != (0, 0)) {
                    if let Some(k) = evs.iter().position(|e| e.start == c.tick) {
                        marks[k].swing = Some((c.unit, c.ratio));
                    }
                }
                write_voice(&mut x, evs, v, mlen, prev_last, next_first, "          ", &marks, &tail);
                // A clef change at the start of the next measure goes before the barline.
                if let Some(c) = part.clef_changes.iter().find(|c| v == 0 && !part.percussion && c.measure == mi + 1 && c.tick == 0) {
                    let _ = writeln!(x, "          {}", mscx_clef(c.clef));
                }
                if let Some(k) = score.barline_at(mi).filter(|_| v == 0) {
                    let _ = writeln!(x, "          <BarLine>\n            <subtype>{}</subtype>\n            </BarLine>", k.mscx_subtype());
                }
                x.push_str("          </voice>\n");
            }
            x.push_str("        </Measure>\n");
        }
        x.push_str("      </Staff>\n");
    }
    x.push_str("    </Score>\n  </museScore>\n");
    x
}

/// Write the score as a `.mscz` archive (a zip with the `.mscx`, its style and a container file).
pub fn export_mscz(score: &Score, stem: &str) -> Result<Vec<u8>, String> {
    let stem: String = stem.chars().map(|c| if c.is_alphanumeric() || matches!(c, ' ' | '-' | '_') { c } else { '_' }).collect();
    let stem = if stem.trim().is_empty() { "score".to_string() } else { stem };
    let mut buf = Vec::new();
    {
        let mut z = zip::ZipWriter::new(std::io::Cursor::new(&mut buf));
        let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        let io_err = |e: std::io::Error| e.to_string();
        let zip_err = |e: zip::result::ZipError| e.to_string();
        let mut container = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<container>\n  <rootfiles>\n");
        let style = score.style_xml();
        if style.is_some() {
            container.push_str("    <rootfile full-path=\"score_style.mss\"/>\n");
        }
        let _ = writeln!(container, "    <rootfile full-path=\"{}.mscx\"/>", esc(&stem));
        let (main, parts) = crate::excerpts::write(score, write_mscx);
        for p in &parts {
            let at = format!("Excerpts/{0}/{0}", p.stem);
            let _ = writeln!(container, "    <rootfile full-path=\"{0}.mss\"/>\n    <rootfile full-path=\"{0}.mscx\"/>", esc(&at));
        }
        container.push_str("    </rootfiles>\n  </container>\n");
        z.start_file("META-INF/container.xml", opts).map_err(zip_err)?;
        z.write_all(container.as_bytes()).map_err(io_err)?;
        if let Some(style) = &style {
            z.start_file("score_style.mss", opts).map_err(zip_err)?;
            z.write_all(style.as_bytes()).map_err(io_err)?;
        }
        z.start_file(format!("{stem}.mscx"), opts).map_err(zip_err)?;
        z.write_all(main.as_bytes()).map_err(io_err)?;
        for p in &parts {
            for (ext, text) in [("mss", &p.style), ("mscx", &p.mscx)] {
                z.start_file(format!("Excerpts/{0}/{0}.{ext}", p.stem), opts).map_err(zip_err)?;
                z.write_all(text.as_bytes()).map_err(io_err)?;
            }
        }
        z.finish().map_err(zip_err)?;
    }
    Ok(buf)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mscx::{import_mscx, import_mscz};

    fn p(step: u8, octave: i8) -> Pitch {
        Pitch { step, alter: 0, octave }
    }

    #[test]
    fn helper_formats() {
        assert_eq!(frac(480), "1/4");
        assert_eq!(frac(-720), "-3/8");
        assert_eq!(frac(1440), "3/4");
        assert_eq!(tpc(&p(0, 4)), 14); // C
        assert_eq!(tpc(&Pitch { step: 3, alter: 1, octave: 4 }), 20); // F#
        assert_eq!(tpc(&Pitch { step: 6, alter: -1, octave: 4 }), 12); // Bb
        assert_eq!(duration_type(720), Some(("quarter", 1)));
        assert_eq!(duration_type(1920), Some(("whole", 0)));
    }

    fn sample() -> Score {
        let mut s = Score::new("Mi obra & más", TimeSig { num: 4, den: 4 }, 2, 4);
        s.composer = "Yo".into();
        s.tempo = 90;
        s.add_part("Violonchelo", Clef::Bass, 42, false);
        s.put_note(0, 0, 0, 0, 480, vec![p(2, 5), p(4, 5)]).unwrap();
        s.put_note(0, 0, 0, 480, 960, vec![p(0, 5)]).unwrap();
        s.put_note(0, 0, 0, 1440, 960, vec![p(1, 5)]).unwrap(); // tied across the barline
        s.put_note(0, 1, 1, 0, 960, vec![p(0, 4)]).unwrap(); // second voice
        s.put_note(0, 0, 2, 0, 480, vec![p(2, 5)]).unwrap();
        s.make_tuplet(0, 0, 2, 0, 3, 2).unwrap();
        s.put_note(0, 0, 2, 160, 240, vec![p(3, 5)]).unwrap();
        s.put_note(0, 0, 2, 320, 240, vec![p(4, 5)]).unwrap();
        s.put_note(1, 0, 0, 0, 1920, vec![p(0, 3)]).unwrap();
        s.set_time_at(3, TimeSig { num: 3, den: 4 });
        s.put_note(0, 0, 3, 0, 1440, vec![p(5, 5)]).unwrap();
        s
    }

    #[test]
    fn writes_valid_xml_that_our_reader_understands() {
        let s = sample();
        let xml = export_mscx(&s);
        assert!(xml.contains("<museScore version=\"4.60\">") && xml.contains("Mi obra &amp; más"));
        assert!(xml.contains("<Spanner type=\"Tie\">") && xml.contains("<endTuplet/>"));
        let r = import_mscx(&xml).unwrap();
        let b = &r.score;
        assert_eq!((b.title.as_str(), b.composer.as_str(), b.fifths, b.tempo), ("Mi obra & más", "Yo", 2, 90));
        assert_eq!(b.time_changes, s.time_changes);
        assert_eq!(b.parts.len(), 2);
        assert_eq!((b.parts[1].name.as_str(), b.parts[1].clef, b.parts[1].program), ("Violonchelo", Clef::Bass, 42));
        assert_eq!(crate::io::sounds(b), crate::io::sounds(&s));
        // structure: same events (ignoring the origin bookkeeping)
        for (pa, pb) in s.parts.iter().zip(&b.parts) {
            assert_eq!(pa.measures, pb.measures);
        }
    }

    #[test]
    fn key_changes_round_trip_through_musescore() {
        let mut s = sample();
        s.set_key_at(2, -1);
        s.set_key_at(3, 4);
        let xml = export_mscx(&s);
        assert_eq!(xml.matches("<KeySig>").count(), s.parts.len() * 3, "initial key plus two changes in every staff");
        let b = import_mscx(&xml).unwrap().score;
        assert_eq!(b.key_changes, s.key_changes);
        assert!(!import_mscx(&xml).unwrap().warnings.iter().any(|w| w.contains("armadura")));
    }

    #[test]
    fn guitar_techniques_round_trip_through_musescore() {
        let p = |m: i32| Pitch::from_midi(m, true);
        for tab_only in [true, false] {
            let mut s = Score::new("t", TimeSig { num: 4, den: 4 }, 0, 2);
            s.parts[0].tuning = Some(crate::tab::GUITAR.to_vec());
            s.parts[0].tab_only = tab_only;
            // hammer-on, pull-off, slide, bend of a tone and a plain note; the last pair crosses the barline
            for (i, m) in [52, 54, 52, 57, 59, 55, 57].iter().enumerate() {
                let (measure, start) = if i < 4 { (0, i as u32 * 480) } else { (1, (i as u32 - 4) * 480) };
                s.put_note(0, 0, measure, start, 480, vec![p(*m)]).unwrap();
            }
            s.set_tech(0, 0, 0, 0, Some(Tech::Hammer)).unwrap();
            s.set_tech(0, 0, 0, 480, Some(Tech::Hammer)).unwrap();
            s.set_tech(0, 0, 0, 960, Some(Tech::Slide)).unwrap();
            s.set_tech(0, 0, 0, 1440, Some(Tech::Bend(2))).unwrap();
            s.set_tech(0, 0, 1, 480, Some(Tech::Slide)).unwrap();
            let xml = export_mscx(&s);
            assert!(xml.contains("<Spanner type=\"HammerOnPullOff\">") && xml.contains("<Spanner type=\"Glissando\">") && xml.contains("<Bend>"), "tab_only {tab_only}");
            let back = import_mscx(&xml).unwrap().score;
            let techs = |sc: &Score| sc.parts[0].measures.iter().flat_map(|m| m.events.iter().map(|e| (e.start, e.tech))).collect::<Vec<_>>();
            assert_eq!(techs(&back), techs(&s), "tab_only {tab_only}");
            // the bend text is not left behind as a text of the note
            assert!(back.parts[0].measures.iter().flat_map(|m| m.events.iter()).all(|e| e.text.is_none()), "tab_only {tab_only}: {:?}", back.parts[0].measures.iter().flat_map(|m| m.events.iter().map(|e| (e.start, e.text.clone()))).collect::<Vec<_>>());
        }
        // without tablature nothing is written
        let mut plain = Score::new("t", TimeSig { num: 4, den: 4 }, 0, 1);
        plain.put_note(0, 0, 0, 0, 480, vec![p(52)]).unwrap();
        plain.put_note(0, 0, 0, 480, 480, vec![p(54)]).unwrap();
        plain.set_tech(0, 0, 0, 0, Some(Tech::Hammer)).unwrap();
        assert!(!export_mscx(&plain).contains("HammerOnPullOff"));
    }

    #[test]
    fn a_part_with_its_own_key_round_trips_through_musescore() {
        let mut s = sample();
        s.parts[1].key = Some(PartKey { fifths: -2, changes: vec![KeyChange { measure: 2, fifths: 3 }] });
        let b = import_mscx(&export_mscx(&s)).unwrap().score;
        assert_eq!(b.fifths, s.fifths);
        assert!(b.key_changes.is_empty(), "the part's own change is not the score's: {:?}", b.key_changes);
        assert_eq!(b.parts[1].key, s.parts[1].key);
        assert!(b.parts[0].key.is_none());
    }

    #[test]
    fn chord_symbols_round_trip_through_musescore() {
        for fifths in [-2i8, 0, 3] {
            let mut s = Score::new("Cifrado", TimeSig { num: 4, den: 4 }, fifths, 2);
            for m in 0..2 {
                for k in 0..4 {
                    s.put_note(0, 0, m, k * 480, 480, vec![p(0, 5)]).unwrap();
                }
            }
            s.set_chord(0, 0, "C").unwrap();
            s.set_chord(0, 960, "Bb/D").unwrap();
            s.set_chord(1, 0, "F#m7").unwrap();
            s.set_chord(1, 1440, "Edim7").unwrap();
            let xml = export_mscx(&s);
            assert_eq!(xml.matches("<Harmony>").count(), 4);
            let r = import_mscx(&xml).unwrap();
            assert_eq!(r.score.chords, s.chords, "tonalidad {fifths}");
            assert!(!r.warnings.iter().any(|w| w.contains("cifrado")), "{:?}", r.warnings);
        }
    }

    #[test]
    fn chord_symbols_over_a_transposing_staff_go_to_files_as_written() {
        let mut s = Score::new("x", TimeSig { num: 4, den: 4 }, 0, 1);
        s.parts[0].transpose = Some(crate::Transpose { diatonic: -1, chromatic: -2 });
        s.put_note(0, 0, 0, 0, 1920, vec![p(0, 5)]).unwrap();
        s.set_chord(0, 0, "C").unwrap();
        assert_eq!(s.chords[0].root, 10); // it sounds B flat
        // C is 14 in MuseScore's circle of fifths
        let written = export_mscx(&s);
        assert!(written.contains("<root>14</root>"));
        assert_eq!(import_mscx(&written).unwrap().score.chords, s.chords);
        let xml = crate::io::export_musicxml(&s);
        assert!(xml.contains("<root-step>C</root-step>"));
        assert_eq!(crate::io::import_musicxml(&xml).unwrap().score.chords, s.chords);
        // showing concert pitch, MuseScore holds what is on screen; the name typed there is the sounding one
        s.concert_pitch = true;
        s.set_chord(0, 0, "Bb").unwrap();
        assert_eq!(s.chords[0].root, 10);
        let concert = export_mscz(&s, "x").unwrap();
        assert_eq!(import_mscz(&concert).unwrap().score.chords, s.chords);
        assert!(!export_mscx(&s).contains("<root>14</root>"));
        // typed in the part, which never shows concert pitch
        s.set_chord_in(Some(0), 0, 0, "C").unwrap();
        assert_eq!(s.chords[0].root, 10);
    }

    #[test]
    fn chord_symbols_keep_their_spelling() {
        let mut s = Score::new("x", TimeSig { num: 4, den: 4 }, 0, 2);
        for m in 0..2 {
            for k in 0..2 {
                s.put_note(0, 0, m, k * 960, 960, vec![p(0, 5)]).unwrap();
            }
        }
        // in C major the key alone would say A sharp and G flat
        s.set_chord(0, 0, "Bb/D").unwrap();
        s.set_chord(1, 0, "F#m7").unwrap();
        s.set_chord(1, 960, "Db").unwrap();
        let names = |s: &Score| s.chords.iter().map(|c| c.name(s.fifths)).collect::<Vec<_>>();
        assert_eq!(names(&s), ["B♭/D", "F♯m7", "D♭"]);
        let xml = export_mscx(&s);
        assert!(xml.contains("<root>12</root>") && xml.contains("<root>9</root>"));
        assert_eq!(import_mscx(&xml).unwrap().score.chords, s.chords);
        let music = crate::io::export_musicxml(&s);
        assert!(music.contains("<root-step>B</root-step><root-alter>-1</root-alter>"));
        assert_eq!(crate::io::import_musicxml(&music).unwrap().score.chords, s.chords);
        // transposing keeps the letters apart by the interval
        s.transpose_range(0, 1, 2).unwrap();
        assert_eq!(names(&s), ["C/E", "G♯m7", "E♭"]);
        // over a clarinet what is typed is what is read
        let mut t = Score::new("x", TimeSig { num: 4, den: 4 }, 0, 1);
        t.parts[0].transpose = Some(crate::Transpose { diatonic: -1, chromatic: -2 });
        t.put_note(0, 0, 0, 0, 1920, vec![p(0, 5)]).unwrap();
        t.set_chord(0, 0, "Db").unwrap();
        assert_eq!(t.chords[0].name(0), "C♭");
        assert!(export_mscx(&t).contains("<root>9</root>"));
    }

    #[test]
    fn unsupported_harmony_is_kept_literally_not_imported() {
        let mut s = Score::new("x", TimeSig { num: 4, den: 4 }, 0, 1);
        s.put_note(0, 0, 0, 0, 1920, vec![p(0, 5)]).unwrap();
        s.set_chord(0, 0, "G7").unwrap();
        let xml = export_mscx(&s).replace("<name>7</name>", "<name>7sus4</name>");
        let r = import_mscx(&xml).unwrap();
        assert!(r.score.chords.is_empty());
        assert!(r.warnings.iter().any(|w| w.contains("cifrado")));
        assert!(export_mscx(&r.score).contains("<name>7sus4</name>"));
    }

    #[test]
    fn chord_symbols_of_older_files_are_still_read() {
        let mut s = Score::new("x", TimeSig { num: 4, den: 4 }, 0, 1);
        s.put_note(0, 0, 0, 0, 1920, vec![p(0, 5)]).unwrap();
        s.set_chord(0, 0, "G7/B").unwrap();
        let new = export_mscx(&s);
        let (a, b) = (new.find("<harmonyInfo>").unwrap(), new.find("</Harmony>").unwrap());
        // how MuseScore wrote it before 4.6: loose, numbered quality and `base`
        let old = format!("{}<root>15</root><extension>64</extension><base>19</base>{}", &new[..a], &new[b..]);
        assert_eq!(import_mscx(&old).unwrap().score.chords, s.chords);
    }

    #[test]
    fn mscz_archive_roundtrip_and_piano_staves_share_a_part() {
        let mut s = Score::new("Piano", TimeSig { num: 4, den: 4 }, 0, 1);
        s.add_part("Piano", Clef::Bass, 0, false);
        s.set_joined(1, true).unwrap();
        s.put_note(0, 0, 0, 0, 1920, vec![p(0, 5)]).unwrap();
        let bytes = export_mscz(&s, "Piano / demo").unwrap();
        assert!(bytes.starts_with(b"PK"));
        let xml = export_mscx(&s);
        assert_eq!(xml.matches("<Part>").count(), 1); // one MuseScore part with two staves
        assert_eq!(xml.matches("<Staff id=").count(), 4);
        let r = import_mscz(&bytes).unwrap();
        assert_eq!(r.score.parts.len(), 2);
        assert_eq!((r.score.parts[1].name.as_str(), r.score.parts[1].joined), ("Piano", true));
    }

    fn expressive_v4() -> String {
        r#"<?xml version="1.0" encoding="UTF-8"?>
<museScore version="4.60"><Score>
<Part><Staff id="1"><StaffType group="pitched"><name>stdNormal</name></StaffType><bracket type="1" span="1"/></Staff><trackName>Oboe</trackName>
<Instrument id="oboe"><longName>Oboe</longName><shortName>Ob.</shortName><trackName>Oboe</trackName><Channel><program value="68"/></Channel></Instrument></Part>
<Staff id="1"><Measure><startRepeat/><voice><TimeSig><sigN>4</sigN><sigD>4</sigD></TimeSig>
<Dynamic><subtype>mf</subtype></Dynamic>
<Chord><durationType>half</durationType><Spanner type="Slur"><Slur/><next><location><fractions>1/2</fractions></location></next></Spanner><Articulation><subtype>articStaccatoAbove</subtype></Articulation><Lyrics><text>la</text></Lyrics>
<Note><Fingering><text>2</text></Fingering><pitch>72</pitch><tpc>14</tpc></Note></Chord>
<Chord><durationType>half</durationType><Spanner type="Slur"><prev><location><fractions>-1/2</fractions></location></prev></Spanner><Note><pitch>74</pitch><tpc>16</tpc></Note></Chord>
<Fermata><subtype>fermataAbove</subtype></Fermata>
</voice></Measure></Staff></Score></museScore>"#
            .to_string()
    }

    #[test]
    fn local_markup_and_slurs_survive_a_round_trip() {
        let r = import_mscx(&expressive_v4()).unwrap();
        let s = &r.score;
        let ev = &s.parts[0].measures[0].events;
        assert_eq!(ev[0].dynamic, Some(Dynamic::Mf));
        assert_eq!(ev[0].articulations, vec![Artic::Staccato]);
        assert_eq!(ev[0].lyrics, vec![Lyric { verse: 0, text: "la".into(), syllabic: Syllabic::Single, extend_to: None }]);
        assert_eq!(ev[0].fingers, vec!["2".to_string()]);
        assert!(ev[0].extras.iter().all(|x| !x.xml.contains("Fingering")), "a plain fingering is native now");
        assert!(ev[1].extras.iter().all(|x| !x.xml.contains("Slur")), "slurs become real spanners, not copied markup");
        assert_eq!(s.parts[0].spanners, vec![Spanner { kind: SpannerKind::Slur, voice: 0, start: SpPos { measure: 0, tick: 0 }, end: SpPos { measure: 0, tick: 960 }, endings: 0, adjust: Default::default(), part_adjust: Default::default() }]);
        assert!(ev[1].extras.iter().any(|x| x.place == ExtraPlace::After && x.xml.contains("Fermata")));
        assert!(s.parts[0].measures[0].start_repeat && s.parts[0].measures[0].extras.is_empty()); // <startRepeat/> is native now
        assert!(r.warnings.iter().any(|w| w.contains("Se conservan") && w.contains("calderones")), "{:?}", r.warnings);
        assert!(!r.warnings.iter().any(|w| w.contains("dinámicas") || w.contains("articulaciones")), "{:?}", r.warnings);
        assert!(!r.warnings.iter().any(|w| w.contains("ligaduras de expresión")), "{:?}", r.warnings);

        // written back: everything local is there, the original instrument and bracket too
        let out = export_mscx(s);
        for needle in ["<subtype>mf</subtype>", "articStaccatoAbove", "<Lyrics>", "<Fingering>", "<startRepeat/>", "<Fermata>", "<bracket type=\"1\" span=\"1\"/>", "<program value=\"68\"/>"] {
            assert!(out.contains(needle), "missing {needle}");
        }
        assert_eq!(out.matches("type=\"Slur\"").count(), 2); // start and end markers
        // and it reads back with the same markup
        let again = import_mscx(&out).unwrap().score;
        assert_eq!(again.parts[0].measures[0].events[0].extras, ev[0].extras);
        assert_eq!(again.parts[0].measures[0].events[0].dynamic, Some(Dynamic::Mf));
        assert_eq!(again.parts[0].spanners, s.parts[0].spanners);

        // editing drops what no longer applies: pitch-bound extras when transposing, chord markup on delete
        let mut e = s.clone();
        e.transpose_event(0, 0, 0, 0, 2).unwrap();
        assert!(e.parts[0].measures[0].events[0].extras.iter().all(|x| !matches!(x.place, ExtraPlace::Note(_))));
        e.delete_event(0, 0, 0, 0).unwrap();
        let ex = &e.parts[0].measures[0].events[0].extras;
        assert!(ex.iter().all(|x| matches!(x.place, ExtraPlace::Before | ExtraPlace::After)));
        // changing the instrument stops reusing the stored definition
        e.parts[0].program = 40;
        assert!(export_mscx(&e).contains("<program value=\"40\"/>") && !export_mscx(&e).contains("<program value=\"68\"/>"));
    }

    #[test]
    fn ornaments_roundtrip_through_mscx() {
        let mut s = Score::new("orn", TimeSig { num: 4, den: 4 }, 0, 1);
        for (i, a) in [Artic::Mordent, Artic::ShortTrill, Artic::Turn, Artic::InvertedTurn].into_iter().enumerate() {
            let t = i as u32 * 480;
            s.put_note(0, 0, 0, t, 480, vec![p(2, 5)]).unwrap();
            s.toggle_articulation(0, 0, SpPos { measure: 0, tick: t }, SpPos { measure: 0, tick: t }, a).unwrap();
        }
        let xml = export_mscx(&s);
        assert!(xml.contains("<subtype>ornamentMordent</subtype>") && xml.contains("<subtype>ornamentTurnInverted</subtype>"));
        let back = import_mscx(&xml).unwrap().score;
        assert_eq!(back.parts[0].measures[0].events.iter().map(|e| e.articulations.clone()).collect::<Vec<_>>(), s.parts[0].measures[0].events.iter().map(|e| e.articulations.clone()).collect::<Vec<_>>());
    }

    #[test]
    fn septuplets_roundtrip_through_mscx() {
        let mut s = Score::new("sept", TimeSig { num: 4, den: 4 }, 0, 2);
        s.put_note(0, 0, 0, 0, 960, vec![p(0, 5)]).unwrap();
        s.make_tuplet(0, 0, 0, 0, 7, 4).unwrap();
        for i in 0..7u32 {
            let start = s.parts[0].measures[0].events[i as usize].start;
            s.put_note(0, 0, 0, start, 240, vec![p((i % 7) as u8, 5)]).unwrap();
        }
        let xml = export_mscx(&s);
        assert!(xml.contains("<normalNotes>4</normalNotes>") && xml.contains("<actualNotes>7</actualNotes>"));
        let back = import_mscx(&xml).unwrap().score;
        assert_eq!(back.parts[0].measures[0].events, s.parts[0].measures[0].events);
    }

    #[test]
    fn octave_lines_shift_written_pitch_and_pedal_is_kept() {
        let mut s = Score::new("8va", TimeSig { num: 4, den: 4 }, 0, 2);
        s.put_note(0, 0, 0, 0, 960, vec![p(0, 6)]).unwrap(); // C6 sounding
        s.put_note(0, 0, 0, 960, 960, vec![p(1, 6)]).unwrap();
        s.put_note(0, 0, 1, 0, 1920, vec![p(0, 2)]).unwrap();
        let sp = |kind, a: (usize, u32), b: (usize, u32)| Spanner { kind, voice: 0, start: SpPos { measure: a.0, tick: a.1 }, end: SpPos { measure: b.0, tick: b.1 }, endings: 0, adjust: Default::default(), part_adjust: Default::default() };
        s.add_spanner(0, sp(SpannerKind::Ottava8va, (0, 0), (0, 1920))).unwrap();
        s.add_spanner(0, sp(SpannerKind::Ottava15mb, (1, 0), (1, 1920))).unwrap();
        s.add_spanner(0, sp(SpannerKind::Pedal, (0, 0), (1, 1920))).unwrap();
        let xml = export_mscx(&s);
        // written pitches: C6 (84) is written as C5 (72); C2 (36) under 15mb is written two octaves higher (60)
        assert!(xml.contains("<pitch>72</pitch>") && xml.contains("<pitch>74</pitch>") && xml.contains("<pitch>60</pitch>"));
        assert!(!xml.contains("<pitch>84</pitch>") && !xml.contains("<pitch>36</pitch>"));
        assert!(xml.contains("<subtype>8va</subtype>") && xml.contains("<subtype>15mb</subtype>") && xml.contains("type=\"Pedal\""));
        // and reading it back restores the sounding pitches and the lines
        let back = import_mscx(&xml).unwrap().score;
        assert_eq!(back.parts[0].measures, s.parts[0].measures);
        let mut a = back.parts[0].spanners.clone();
        let mut b = s.parts[0].spanners.clone();
        a.sort_by_key(|x| (x.start, x.end));
        b.sort_by_key(|x| (x.start, x.end));
        assert_eq!(a, b);
        // pedal events for playback and MIDI
        let ped = crate::io::pedals(&s);
        assert_eq!(ped.iter().map(|e| (e.at, e.down)).collect::<Vec<_>>(), vec![(0, true), (3840, false)]);
        let midi = crate::io::export_midi(&s);
        assert!(midi.windows(3).any(|w| w == [0xb0, 64, 127]) && midi.windows(3).any(|w| w == [0xb0, 64, 0]));
    }

    #[test]
    fn repeats_voltas_and_trills_roundtrip_through_mscx() {
        let mut s = Score::new("rep", TimeSig { num: 4, den: 4 }, 0, 5);
        for m in 0..5 {
            s.put_note(0, 0, m, 0, 1920, vec![p(m as u8 % 7, 5)]).unwrap();
        }
        s.toggle_repeat(0, true).unwrap();
        s.toggle_repeat(2, false).unwrap();
        let sp = |kind, a: (usize, u32), b: (usize, u32), endings| Spanner { kind, voice: 0, start: SpPos { measure: a.0, tick: a.1 }, end: SpPos { measure: b.0, tick: b.1 }, endings, adjust: Default::default(), part_adjust: Default::default() };
        for x in [
            sp(SpannerKind::Volta, (2, 0), (2, 1920), 0b01),
            sp(SpannerKind::Volta, (3, 0), (3, 1920), 0b11), // "1, 2"
            sp(SpannerKind::Trill, (0, 0), (1, 1920), 0),
        ] {
            s.add_spanner(0, x).unwrap();
        }
        let xml = export_mscx(&s);
        assert!(xml.contains("<startRepeat/>") && xml.contains("<endRepeat>2</endRepeat>") && xml.contains("<endings>1,2</endings>") && xml.contains("type=\"Trill\""));
        let back = import_mscx(&xml).unwrap().score;
        let mut a = back.parts[0].spanners.clone();
        let mut b = s.parts[0].spanners.clone();
        a.sort_by_key(|x| (x.start, x.end));
        b.sort_by_key(|x| (x.start, x.end));
        assert_eq!(a, b);
        assert_eq!(back.parts[0].measures.iter().map(|m| (m.start_repeat, m.end_repeat)).collect::<Vec<_>>(), s.parts[0].measures.iter().map(|m| (m.start_repeat, m.end_repeat)).collect::<Vec<_>>());
        assert_eq!(back.playback_order(), s.playback_order());
    }

    #[test]
    fn markers_and_jumps_roundtrip_through_mscx() {
        let mut s = Score::new("nav", TimeSig { num: 4, den: 4 }, 0, 6);
        s.add_part("Bajo", Clef::Bass, 0, false);
        for m in 0..6 {
            s.put_note(0, 0, m, 0, 1920, vec![p(m as u8 % 7, 5)]).unwrap();
        }
        s.toggle_marker(1, Marker::Segno).unwrap();
        s.toggle_marker(2, Marker::ToCoda).unwrap();
        s.toggle_marker(2, Marker::Fine).unwrap();
        s.toggle_marker(5, Marker::Coda).unwrap();
        s.set_jump(4, Some(Jump::DsAlCoda)).unwrap();
        let xml = export_mscx(&s);
        assert!(xml.contains("<jumpTo>segno</jumpTo>") && xml.contains("<playUntil>coda</playUntil>") && xml.contains("<continueAt>codab</continueAt>"));
        assert_eq!(xml.matches("<Marker>").count(), 4, "markers are written on the first staff only");
        let back = import_mscx(&xml).unwrap().score;
        for part in &back.parts {
            assert_eq!(part.measures.iter().map(|m| (m.markers.clone(), m.jump)).collect::<Vec<_>>(), s.parts[0].measures.iter().map(|m| (m.markers.clone(), m.jump)).collect::<Vec<_>>());
        }
        assert_eq!(back.playback_order(), s.playback_order());
        assert_eq!(&s.playback_order()[..8], &[0, 1, 2, 3, 4, 1, 2, 5]);
        // every jump form survives
        for j in [Jump::Dc, Jump::DcAlFine, Jump::DcAlCoda, Jump::Ds, Jump::DsAlFine, Jump::DsAlCoda] {
            let mut t = Score::new("j", TimeSig { num: 4, den: 4 }, 0, 2);
            t.set_jump(1, Some(j)).unwrap();
            assert_eq!(import_mscx(&export_mscx(&t)).unwrap().score.parts[0].measures[1].jump, Some(j));
        }
    }

    #[test]
    fn older_formats_are_not_copied_verbatim() {
        let v2 = expressive_v4().replace("version=\"4.60\"", "version=\"2.06\"");
        let r = import_mscx(&v2).unwrap();
        assert!(r.score.parts[0].measures[0].events.iter().all(|e| e.extras.is_empty()));
        assert!(r.score.parts[0].ms.is_none() && r.score.ms_style.is_none());
        assert!(r.warnings.iter().any(|w| w.contains("Se perderán") && w.contains("calderones")), "{:?}", r.warnings);
        // dynamics and articulations are understood in every version
        assert_eq!(r.score.parts[0].measures[0].events[0].dynamic, Some(Dynamic::Mf));
        assert_eq!(r.score.parts[0].measures[0].events[0].articulations, vec![Artic::Staccato]);
    }

    #[test]
    fn percussion_part_uses_the_drum_kit() {
        let mut s = Score::new("Drums", TimeSig { num: 4, den: 4 }, 0, 1);
        s.parts.clear();
        let i = s.add_part("Batería", Clef::Treble, 0, true);
        s.put_note(i, 0, 0, 0, 480, vec![Pitch::from_midi(38, true)]).unwrap();
        let xml = export_mscx(&s);
        assert!(xml.contains("<useDrumset>1</useDrumset>") && xml.contains("<defaultClef>PERC</defaultClef>") && xml.contains("<longName>Batería</longName>"));
        let r = import_mscx(&xml).unwrap();
        assert!(r.score.parts[0].percussion);
        assert_eq!(crate::io::sounds(&r.score)[0].midi, 38);
    }

    #[test]
    fn an_instrument_change_survives_both_formats() {
        use crate::instruments::InstrumentChange;
        let mut s = Score::new("t", TimeSig { num: 4, den: 4 }, 0, 6);
        for m in &mut s.parts[0].measures {
            let t = m.events[0].ticks;
            m.events = vec![Event::new(0, t, Content::note(vec![Pitch { step: 0, alter: 0, octave: 5 }], false))];
        }
        let bb = Transpose { diatonic: -1, chromatic: -2 };
        for (measure, name, program, transpose) in [(2, "Clarinete en Si♭", 71, Some(bb)), (4, "Flauta", 73, None)] {
            s.set_instrument_change(0, measure, Some(InstrumentChange { measure, name: name.into(), program, transpose })).unwrap();
        }
        let xml = crate::io::export_musicxml(&s);
        // the clarinet reads D
        assert!(xml.contains("<instrument-change id=\"P1-I2\"/>") && xml.contains("<step>D</step>"));
        let mscz = export_mscz(&s, "t").unwrap();
        for r in [crate::io::import_musicxml(&xml).unwrap(), crate::mscx::import_mscz(&mscz).unwrap()] {
            let p = &r.score.parts[0];
            assert_eq!(p.instrument_changes, s.parts[0].instrument_changes);
            assert_eq!(p.transpose, None);
            assert!(p.measures.iter().all(|m| matches!(&m.events[0].content, Content::Note { pitches, .. } if pitches[0].midi() == 72)));
            assert!(r.score.key_changes.is_empty() && p.measures.iter().all(|m| m.events[0].text.is_none()));
        }
        assert_eq!(crate::io::programs(&s).iter().map(|e| (e.at, e.program)).collect::<Vec<_>>(), [(0, 0), (3840, 71), (7680, 73)]);
    }

    #[test]
    fn fingerings_set_and_travel_through_both_formats() {
        let mut s = Score::new("Piano", TimeSig { num: 4, den: 4 }, 0, 1);
        s.parts[0].measures[0].events.clear();
        s.parts[0].measures[0].events.push(Event::new(0, 960, Content::note(vec![Pitch::from_midi(60, false), Pitch::from_midi(64, false)], false)));
        s.parts[0].measures[0].events.push(Event::new(960, 960, Content::note(vec![Pitch::from_midi(67, false)], false)));
        s.parts[0].measures[0].events.push(Event::new(1920, 1920, Content::Rest));
        s.set_fingering(0, 0, 0, 0, "1, 5").unwrap();
        s.set_fingering(0, 0, 0, 960, "3").unwrap();
        assert_eq!(s.parts[0].measures[0].events[0].fingers, vec!["1", "5"]);
        assert!(s.set_fingering(0, 0, 0, 960, "1 2").is_err(), "more fingers than notes");
        assert!(s.set_fingering(0, 0, 0, 1920, "1").is_err(), "a rest has none");
        let via_mscx = import_mscx(&export_mscx(&s)).unwrap().score;
        assert_eq!(via_mscx.parts[0].measures[0].events[0].fingers, vec!["1", "5"]);
        assert_eq!(via_mscx.parts[0].measures[0].events[1].fingers, vec!["3"]);
        let via_xml = crate::io::import_musicxml(&crate::io::export_musicxml(&s)).unwrap().score;
        assert_eq!(via_xml.parts[0].measures[0].events[0].fingers, vec!["1", "5"]);
        assert_eq!(via_xml.parts[0].measures[0].events[1].fingers, vec!["3"]);
        // "-" leaves a note without one; empty text clears; editing the pitches drops them
        s.set_fingering(0, 0, 0, 0, "- 2").unwrap();
        assert_eq!(s.parts[0].measures[0].events[0].fingers, vec!["", "2"]);
        s.set_fingering(0, 0, 0, 0, "").unwrap();
        assert!(s.parts[0].measures[0].events[0].fingers.is_empty());
        s.add_pitch(0, 0, 0, 960, Pitch::from_midi(72, false)).unwrap();
        assert!(s.parts[0].measures[0].events[1].fingers.is_empty());
    }

    #[test]
    fn figured_bass_travels_through_both_formats() {
        let mut s = Score::new("Bajo", TimeSig { num: 4, den: 4 }, 0, 1);
        s.parts[0].measures[0].events.clear();
        for (i, d) in [48, 50, 43].into_iter().enumerate() {
            s.parts[0].measures[0].events.push(Event::new(i as u32 * 480, if i == 2 { 960 } else { 480 }, Content::note(vec![Pitch::from_midi(d, false)], false)));
        }
        s.set_figures(0, 0, 0, 0, "6 #4").unwrap();
        s.set_figures(0, 0, 0, 480, "b").unwrap();
        s.set_figures(0, 0, 0, 960, "7# 5_").unwrap();
        assert!(s.set_figures(0, 0, 0, 0, "hola").is_err());
        let want = ["6 #4", "b", "7# 5_"];
        let got = |sc: &Score| sc.parts[0].measures[0].events.iter().map(|e| e.figures.clone().unwrap_or_default()).collect::<Vec<_>>();
        assert_eq!(got(&import_mscx(&export_mscx(&s)).unwrap().score), want);
        assert_eq!(got(&crate::io::import_musicxml(&crate::io::export_musicxml(&s)).unwrap().score), want);
        s.set_figures(0, 0, 0, 480, "").unwrap();
        assert_eq!(s.parts[0].measures[0].events[1].figures, None);
    }
}
