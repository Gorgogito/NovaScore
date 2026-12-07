//! MuseScore reader: `.mscz` (zip) and `.mscx` (XML), formats 2.x, 3.x and 4.x.
//!
//! What is imported: title and composer, instruments (one part per staff), clefs, key and
//! time signature, tempo, notes, chords, rests, ties, up to four voices per staff and tuplets.
//! Everything else (dynamics, slurs, articulations, lyrics, repeats...) is reported in the
//! import warnings instead of being silently dropped.

use crate::page::{LayoutBreak, PageSetup};
use crate::engraving::{BeamMode, Numbering, StemDir};
use crate::holds::{Breath, Fermata};
use crate::grace::{Grace, MAX_GRACES};
use crate::effects::{Arpeggio, Gliss, Tremolo};
use crate::io::{build_measures, ImportReport, Raw};
use crate::adjust::{slur_below, Adjusted, Target};
use crate::style::{text_styles_from, Frame, HeaderFooter};
use crate::groups::{Group, GroupKind};
use crate::*;
use roxmltree::{Document, Node};
use std::collections::{BTreeSet, HashMap};
use std::io::Read;

/// Import a `.mscz` archive or a plain `.mscx` file from its bytes.
pub fn import_mscz(bytes: &[u8]) -> Result<ImportReport, String> {
    if !bytes.starts_with(b"PK") {
        let text = std::str::from_utf8(bytes).map_err(|_| "El archivo no es un .mscz ni un .mscx válido".to_string())?;
        return import_mscx(text);
    }
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| format!("Archivo .mscz inválido: {e}"))?;
    let names: Vec<String> = zip.file_names().filter_map(|n| n.ok().map(|c| c.into_owned())).collect();

    // The root score is named in META-INF/container.xml; otherwise take the first .mscx.
    let mut root: Option<String> = None;
    if let Ok(mut f) = zip.by_name("META-INF/container.xml") {
        let mut s = String::new();
        if f.read_to_string(&mut s).is_ok() {
            if let Ok(doc) = Document::parse(&s) {
                // MuseScore 4 lists several files (style, thumbnail...); the score is the .mscx one.
                root = doc
                    .descendants()
                    .filter(|n| n.has_tag_name("rootfile"))
                    .filter_map(|n| n.attribute("full-path"))
                    .find(|p| p.to_lowercase().ends_with(".mscx"))
                    .map(str::to_string);
            }
        }
    }
    let name = root
        .filter(|r| names.contains(r))
        .or_else(|| names.iter().find(|n| n.to_lowercase().ends_with(".mscx") && !n.contains('/')).cloned())
        .or_else(|| names.iter().find(|n| n.to_lowercase().ends_with(".mscx")).cloned())
        .ok_or("El .mscz no contiene ninguna partitura (.mscx)")?;
    let mut text = String::new();
    zip.by_name(&name)
        .map_err(|e| e.to_string())?
        .read_to_string(&mut text)
        .map_err(|e| format!("No se pudo leer la partitura del .mscz: {e}"))?;
    let mut file = |n: &str| {
        let mut s = String::new();
        zip.by_name(n).ok()?.read_to_string(&mut s).ok()?;
        Some(s)
    };
    // the style of the score, not that of one of its parts
    let style = names.iter().find(|n| n.to_lowercase().ends_with(".mss") && !n.starts_with("Excerpts/")).and_then(|n| file(n));
    let mut folders: Vec<&String> = names.iter().filter(|n| n.starts_with("Excerpts/") && n.to_lowercase().ends_with(".mscx")).collect();
    folders.sort();
    let parts: Vec<(String, Option<String>)> = folders
        .into_iter()
        .filter_map(|n| {
            let mss = format!("{}.mss", &n[..n.len() - ".mscx".len()]);
            Some((file(n)?, file(&mss)))
        })
        .collect();
    let mut report = import_mscx_styled(&text, style)?;
    let lost = crate::excerpts::read(&mut report.score, &text, &parts, |t, s| import_mscx_styled(t, s).ok().map(|r| r.score));
    if lost > 0 {
        report.warnings.push(format!("{lost} parte(s) del archivo no se pueden representar (con varios instrumentos, repetidas o distintas de la partitura) y no se guardarán."));
    }
    Ok(report)
}

// ------------------------------------------------------------------ helpers

fn child<'a, 'i>(n: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    n.children().find(|c| c.is_element() && c.has_tag_name(name))
}

fn text_of(n: Node, name: &str) -> Option<String> {
    child(n, name).map(|c| c.text().unwrap_or("").trim().to_string())
}

/// A MuseScore `<Marker>`: segno, coda (label `codab`), "To Coda" (label `coda`) or fine. Others are not understood.
fn marker_of(n: Node) -> Option<Marker> {
    if !n.has_tag_name("Marker") {
        return None;
    }
    let label = text_of(n, "label").filter(|l| !l.is_empty()).or_else(|| text_of(n, "subtype"))?;
    match label.as_str() {
        "segno" => Some(Marker::Segno),
        "codab" => Some(Marker::Coda),
        "coda" => Some(Marker::ToCoda),
        "fine" => Some(Marker::Fine),
        _ => None,
    }
}

/// A MuseScore `<Jump>`, told apart by where it goes (`jumpTo`) and where it stops (`playUntil`).
fn jump_of(n: Node) -> Option<Jump> {
    if !n.has_tag_name("Jump") {
        return None;
    }
    let to = text_of(n, "jumpTo")?;
    let until = text_of(n, "playUntil").unwrap_or_default();
    let cont = text_of(n, "continueAt").unwrap_or_default();
    // "play repeats" after the jump is not supported: the jump would sound different.
    if text_of(n, "playRepeats").map_or(false, |v| v.trim() == "1") {
        return None;
    }
    match (to.as_str(), until.as_str(), cont.as_str()) {
        ("start", "end", "") => Some(Jump::Dc),
        ("start", "fine", "") => Some(Jump::DcAlFine),
        ("start", "coda", "codab") => Some(Jump::DcAlCoda),
        ("segno", "end", "") => Some(Jump::Ds),
        ("segno", "fine", "") => Some(Jump::DsAlFine),
        ("segno", "coda", "codab") => Some(Jump::DsAlCoda),
        _ => None,
    }
}

/// The family brackets of the file: for each staff, its outermost-but-nearest one that covers more than an instrument
/// brace does. `staff_of_part` tells which staff of the file each part came from.
fn apply_brackets(score: &mut Score, staves: &[StaffInfo], staff_of_part: &[usize]) {
    let mut taken = 0;
    for pi in 0..score.parts.len() {
        if pi < taken || score.parts[pi].joined {
            continue;
        }
        let Some(info) = staff_of_part.get(pi).and_then(|&si| staves.get(si)) else { continue };
        let si = staff_of_part[pi];
        let mut found: Vec<(u8, usize, u8)> = info.brackets.clone();
        found.sort_by_key(|&(_, _, col)| col);
        for (kind, span, _) in found {
            let Some(kind) = GroupKind::from_mscx(kind) else { continue };
            // the parts whose staves fall under the bracket, whole instruments
            let Some(last) = staff_of_part.iter().rposition(|&s| s < si + span) else { continue };
            if last <= pi {
                continue;
            }
            let end = score.instrument_staves(last).end;
            // the brace of one instrument is drawn anyway
            if kind == GroupKind::Brace && score.instrument_staves(pi) == (pi..end) {
                continue;
            }
            let barlines = (pi..end - 1).all(|i| staves.get(staff_of_part[i]).is_some_and(|s| s.barline_down));
            score.parts[pi].group = Some(Group { kind, barlines });
            for p in &mut score.parts[pi + 1..end] {
                p.in_group = true;
            }
            taken = end;
            break;
        }
    }
    score.unify_groups();
}

/// Vertical frames between the measures of the first staff, keyed by the measure they come before.
fn frames_of(score: Node) -> std::collections::BTreeMap<usize, Frame> {
    let mut out = std::collections::BTreeMap::new();
    let Some(staff) = score.children().find(|c| c.has_tag_name("Staff")) else { return out };
    let mut measures = 0;
    for el in staff.children().filter(|c| c.is_element()) {
        match el.tag_name().name() {
            "Measure" => measures += 1,
            "VBox" if measures > 0 => {
                let height = child(el, "height").and_then(|h| h.text()).and_then(|t| t.trim().parse::<f64>().ok()).unwrap_or(10.0);
                let text = el.children().filter(|c| c.has_tag_name("Text")).filter_map(|t| child(t, "text").map(plain_text)).filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" ");
                out.insert(measures, Frame { height: (height * 10.0).round().clamp(20.0, 1000.0) as u16, text });
            }
            _ => {}
        }
    }
    // one after the last measure has nowhere to go
    out.retain(|&m, _| m < measures);
    out
}

fn int_of(n: Node, name: &str) -> Option<i64> {
    text_of(n, name).and_then(|t| t.parse::<f64>().ok()).map(|f| f.round() as i64)
}

/// "3/8" -> ticks (whole note = 1920).
fn frac_ticks(s: &str) -> Option<i64> {
    let (a, b) = s.trim().split_once('/')?;
    let (a, b): (i64, i64) = (a.trim().parse().ok()?, b.trim().parse().ok()?);
    if b == 0 {
        return None;
    }
    Some(a * 1920 / b)
}

/// Whole-note length of a `<duration>` element in either notation (`4/4` or `z="4" n="4"`).
fn duration_ticks(n: Node) -> Option<i64> {
    let d = child(n, "duration")?;
    if let (Some(z), Some(nn)) = (d.attribute("z"), d.attribute("n")) {
        return Some(z.parse::<i64>().ok()? * 1920 / nn.parse::<i64>().ok()?.max(1));
    }
    frac_ticks(d.text()?)
}

fn base_ticks(duration_type: &str) -> Option<i64> {
    Some(match duration_type {
        "long" => 7680,
        "breve" => 3840,
        "whole" => 1920,
        "half" => 960,
        "quarter" => 480,
        "eighth" => 240,
        "16th" => 120,
        "32nd" => 60,
        "64th" => 30,
        "128th" => 15,
        "256th" => 8,
        _ => return None,
    })
}

/// Pitch spelling from MuseScore's "tonal pitch class" (14 = C, +1 per fifth up).
fn spell(midi: i32, tpc: Option<i32>) -> Pitch {
    if let Some(t) = tpc.filter(|t| (-1..=33).contains(t)) {
        const STEPS: [u8; 7] = [3, 0, 4, 1, 5, 2, 6]; // F C G D A E B
        const NATURAL: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];
        let f = t - 14;
        let step = STEPS[(f + 1).rem_euclid(7) as usize];
        let alter = (f + 1).div_euclid(7);
        let o = midi - alter - NATURAL[step as usize];
        if o.rem_euclid(12) == 0 && alter.abs() <= 2 {
            return Pitch { step, alter: alter as i8, octave: (o.div_euclid(12) - 1) as i8 };
        }
    }
    Pitch::from_midi(midi, true)
}

/// A `<Bend>` of a note whose curve is one of those NovaScore draws: how far (semitones) and its shape.
fn bend_of(n: Node) -> Option<(u8, crate::guitar::BendShape)> {
    use crate::guitar::BendShape;
    let points: Vec<(u32, u32)> = n
        .children()
        .filter(|c| c.has_tag_name("point"))
        .map(|p| Some((p.attribute("time")?.parse().ok()?, p.attribute("pitch")?.parse().ok()?)))
        .collect::<Option<_>>()?;
    let top = points.iter().map(|p| p.1).max()?;
    let semitones = u8::try_from(top / 50).ok().filter(|s| (1..=4).contains(s) && top % 50 == 0)?;
    [BendShape::Bend, BendShape::Release, BendShape::PreBend, BendShape::PreBendRelease]
        .into_iter()
        .find(|s| s.curve().len() == points.len() && s.curve().iter().zip(&points).all(|(a, b)| a.0 == b.0 && a.1 * top == b.1))
        .map(|s| (semitones, s))
}

/// The lines of a guitarist over some notes: palm mute, let ring and the guitar's vibrato.
fn guitar_line(n: Node) -> Option<usize> {
    if !n.has_tag_name("Spanner") {
        return None;
    }
    match n.attribute("type") {
        Some("PalmMute") => Some(0),
        Some("LetRing") => Some(1),
        // other kinds of vibrato are kept as they are
        Some("Vibrato") if child(n, "Vibrato").is_none_or(|v| text_of(v, "subtype").is_none_or(|s| s == "guitarVibrato")) => Some(2),
        _ => None,
    }
}

/// (measures, ticks) of a MuseScore 4 `<location>`, relative to the element it belongs to.
fn location_of(n: Node) -> (i32, i64) {
    let loc = child(n, "location");
    let measures = loc.and_then(|l| int_of(l, "measures")).unwrap_or(0) as i32;
    let ticks = loc.and_then(|l| text_of(l, "fractions")).and_then(|s| frac_ticks(&s)).unwrap_or(0);
    (measures, ticks)
}

/// Dynamic marking of a MuseScore `<Dynamic>` element, when it is one NovaScore knows.
fn dynamic_of(n: Node) -> Option<Dynamic> {
    text_of(n, "subtype").and_then(|s| Dynamic::from_name(&s))
}

/// Articulation of a MuseScore `<Articulation>` element ("articStaccatoAbove", "staccato"...).
/// A plain lyric syllable (`<Lyrics>` with only `<text>`, `<no>`, `<syllabic>`, melisma length and `<eid>`),
/// with the length of its melisma line in ticks (0 = none); anything fancier (styles, rich text) stays in
/// the literal extras. MuseScore 4.4+ writes the length as `<ticks_f>` (fraction of a whole note), older
/// versions as `<ticks>` (480 per quarter).
fn lyric_of(n: Node) -> Option<(Lyric, u32)> {
    if !n.has_tag_name("Lyrics") {
        return None;
    }
    let mut text = None;
    let mut verse = 0u8;
    let mut syllabic = Syllabic::Single;
    let mut ext = 0u32;
    for c in n.children().filter(|c| c.is_element()) {
        match c.tag_name().name() {
            "text" if c.children().all(|k| k.is_text()) => text = c.text().map(|t| t.trim().to_string()).filter(|t| !t.is_empty()),
            "no" => verse = c.text()?.trim().parse::<u8>().ok()?,
            "eid" => {}
            "ticks" => ext = c.text()?.trim().parse::<u32>().ok()?,
            "ticks_f" => {
                let (a, b) = c.text()?.trim().split_once('/')?;
                let (a, b) = (a.trim().parse::<i64>().ok()?, b.trim().parse::<i64>().ok()?);
                if b == 0 || a < 0 {
                    return None;
                }
                ext = (a * 4 * PPQ as i64 / b) as u32;
            }
            "syllabic" => {
                syllabic = match c.text()?.trim() {
                    "begin" => Syllabic::Begin,
                    "middle" => Syllabic::Middle,
                    "end" => Syllabic::End,
                    _ => return None,
                }
            }
            _ => return None,
        }
    }
    Some((Lyric { verse, text: text?, syllabic, extend_to: None }, ext))
}

/// Plain staff text: `<StaffText>` holding only a `<text>` without markup. Styled text stays literal.
fn staff_text_of(n: Node) -> Option<String> {
    if !n.has_tag_name("StaffText") {
        return None;
    }
    let mut text = None;
    for c in n.children().filter(|c| c.is_element()) {
        if c.has_tag_name("eid") || ADJUSTABLE.contains(&c.tag_name().name()) {
            continue; // MuseScore 4.4+ gives every element an id: it says nothing about the text
        }
        if c.has_tag_name("text") && c.children().all(|k| k.is_text()) {
            text = c.text().map(|t| t.trim().to_string()).filter(|t| !t.is_empty());
        } else {
            return None;
        }
    }
    text
}

/// `<visible>`, `<color>` and `<offset>` written on an element (offsets in staff spaces).
fn adjust_of(n: Node) -> Adjust {
    let attr = |c: Node, name: &str| c.attribute(name).and_then(|v| v.parse::<f64>().ok());
    let tenths = |v: Option<f64>| v.map_or(0, |v| (v * 10.0).round().clamp(-1000.0, 1000.0) as i32);
    let mut a = Adjust { hidden: text_of(n, "visible").is_some_and(|v| v.trim() == "0"), ..Adjust::default() };
    if let Some(c) = child(n, "color") {
        let byte = |name: &str| attr(c, name).map(|v| v.clamp(0.0, 255.0) as u8);
        // black is what everything is anyway
        a.color = byte("r").zip(byte("g")).zip(byte("b")).map(|((r, g), b)| [r, g, b]).filter(|&c| c != [0, 0, 0]);
    }
    if let Some(o) = child(n, "offset") {
        (a.x, a.y) = (tenths(attr(o, "x")), tenths(attr(o, "y")));
    }
    // only texts carry these
    if matches!(n.tag_name().name(), "StaffText" | "SystemText" | "Expression" | "RehearsalMark") {
        a.size = int_of(n, "size").map_or(0, |v| v.clamp(4, 96) as u16);
        a.bold = int_of(n, "bold").map(|v| v != 0);
        a.italic = int_of(n, "italic").map(|v| v != 0);
    }
    a
}

/// The same for a line or slur element (`<HairPin>`, `<Slur>`...), with how its ends and curve were moved.
fn spanner_adjust_of(n: Node, below: bool) -> Adjust {
    let attr = |c: Node, name: &str| c.attribute(name).and_then(|v| v.parse::<f64>().ok()).map_or(0, |v| (v * 10.0).round().clamp(-1000.0, 1000.0) as i32);
    let mut a = adjust_of(n);
    if let Some(s) = child(n, "SlurSegment") {
        let point = |name: &str| child(s, name).map(|c| (attr(c, "x"), attr(c, "y")));
        if let Some((x, y)) = point("o1") {
            (a.x, a.y) = (x, y);
        }
        if let Some((x, y)) = point("o4") {
            (a.x2, a.y2) = (x - a.x, y - a.y);
        }
        if let Some((_, y)) = point("o2") {
            a.bulge = if below { y } else { -y };
        }
    }
    if let Some(s) = child(n, "Segment") {
        if let Some(o) = child(s, "offset") {
            (a.x, a.y) = (attr(o, "x"), attr(o, "y"));
        }
        if let Some(o) = child(s, "off2") {
            (a.x2, a.y2) = (attr(o, "x"), attr(o, "y"));
        }
    }
    a
}

/// The settings of an element that `adjust_of` reads.
const ADJUSTABLE: [&str; 6] = ["visible", "color", "offset", "size", "bold", "italic"];

/// A line or page break of a measure.
fn break_of(n: Node) -> Option<LayoutBreak> {
    if !n.has_tag_name("LayoutBreak") {
        return None;
    }
    LayoutBreak::from_mscx(text_of(n, "subtype")?.trim())
}

/// MuseScore's gradual tempo changes: the ones that speed up and, all the rest, that slow down.
fn gradual_kind(name: Option<String>) -> SpannerKind {
    match name.as_deref().map(str::trim) {
        Some("accelerando" | "allargando_accel" | "stringendo") => SpannerKind::Accelerando,
        _ => SpannerKind::Ritardando,
    }
}

/// Text of a `<RehearsalMark>`, `<SystemText>` or `<Expression>` without settings of its own (bold, italics and the
/// side it was placed on are dropped).
fn plain_text_of(n: Node) -> Option<String> {
    if !matches!(n.tag_name().name(), "RehearsalMark" | "SystemText" | "Expression") {
        return None;
    }
    let mut text = None;
    for c in n.children().filter(|c| c.is_element()) {
        match c.tag_name().name() {
            "eid" | "direction" | "placement" | "visible" | "color" | "offset" | "size" | "bold" | "italic" => {}
            "swing" if n.has_tag_name("SystemText") => {}
            "text" if c.descendants().filter(|k| k.is_element() && *k != c).all(|k| matches!(k.tag_name().name(), "b" | "i" | "u")) => {
                let all: String = c.descendants().filter(|k| k.is_text()).filter_map(|k| k.text()).collect();
                text = Some(all.trim().to_string()).filter(|t| !t.is_empty());
            }
            _ => return None,
        }
    }
    text
}

/// An arpeggio or tremolo element NovaScore draws itself.
#[derive(Clone, Copy)]
enum Native {
    Arpeggio(Arpeggio),
    Tremolo(Tremolo),
}

fn native_effect(n: Node) -> Option<Native> {
    if !matches!(n.tag_name().name(), "Arpeggio" | "TremoloSingleChord" | "TremoloTwoChord" | "Tremolo") {
        return None;
    }
    let subtype = text_of(n, "subtype")?;
    if n.has_tag_name("Arpeggio") {
        return Arpeggio::from_mscx(&subtype).map(Native::Arpeggio);
    }
    let strokes = |s: &str| match s {
        "8" => Some(1u8),
        "16" => Some(2),
        "32" => Some(3),
        _ => None,
    };
    match subtype.split_at_checked(1)? {
        ("r", rest) => strokes(rest).map(|k| Native::Tremolo(Tremolo::Single(k))),
        ("c", rest) => strokes(rest).map(|k| Native::Tremolo(Tremolo::Pair(k))),
        _ => None,
    }
}

fn artic_of(n: Node) -> Option<Artic> {
    let s = text_of(n, "subtype")?.to_lowercase();
    let s = s.strip_prefix("artic").unwrap_or(&s);
    let s = s.strip_suffix("above").or_else(|| s.strip_suffix("below")).unwrap_or(s);
    match s {
        "staccato" => Some(Artic::Staccato),
        "staccatissimo" => Some(Artic::Staccatissimo),
        "tenuto" => Some(Artic::Tenuto),
        "accent" | "sforzato" => Some(Artic::Accent),
        "marcato" => Some(Artic::Marcato),
        "tenutostaccato" | "portato" => Some(Artic::Portato),
        "ornamentmordent" => Some(Artic::Mordent),
        "ornamentshorttrill" | "ornamentprall" => Some(Artic::ShortTrill),
        "ornamentturn" => Some(Artic::Turn),
        "ornamentturninverted" => Some(Artic::InvertedTurn),
        _ => None,
    }
}

/// Bit mask of the endings of a volta ("1", "1,2" -> bits 0 and 1).
fn endings_mask(s: Option<String>) -> u8 {
    s.unwrap_or_default().split(',').filter_map(|n| n.trim().parse::<u32>().ok()).filter(|n| (1..=8).contains(n)).fold(0u8, |m, n| m | 1 << (n - 1))
}

/// Octave line from `<subtype>`: "8va", "8vb", "15ma", "15mb" (older files use 0-3).
fn ottava_kind(subtype: Option<String>) -> SpannerKind {
    match subtype.as_deref().map(str::trim) {
        Some("8vb") | Some("1") => SpannerKind::Ottava8vb,
        Some("15ma") | Some("2") => SpannerKind::Ottava15ma,
        Some("15mb") | Some("3") => SpannerKind::Ottava15mb,
        _ => SpannerKind::Ottava8va,
    }
}

fn hairpin_kind(subtype: Option<i64>) -> SpannerKind {
    // 0 and 2 grow (hairpin / "cresc." line), 1 and 3 fade
    if matches!(subtype, Some(1) | Some(3)) { SpannerKind::Decrescendo } else { SpannerKind::Crescendo }
}

fn clef_of(s: &str) -> (Clef, bool) {
    let s = s.trim();
    if s.starts_with("PERC") {
        (Clef::Treble, true)
    } else {
        (Clef::from_mscx(s), false)
    }
}

/// A clef that sounds an octave (or two) away from its notation (`G8vb` on the guitar) is shown as a transposition,
/// so the notes are stored at sounding pitch and drawn where the player reads them.
fn octave_clef(s: &str) -> Option<Transpose> {
    let s = s.trim();
    if !(s.starts_with('G') || s.starts_with('F') || s.starts_with('C')) {
        return None;
    }
    let (d, c): (i8, i8) = if s.contains("15mb") {
        (-14, -24)
    } else if s.contains("15ma") {
        (14, 24)
    } else if s.contains("8vb") {
        (-7, -12)
    } else if s.contains("8va") {
        (7, 12)
    } else {
        return None;
    };
    Some(Transpose { diatonic: d, chromatic: c })
}

/// Text over a note of a tablature staff that means a bend: its size in half tones (the way guitar notation writes it).
/// The fret of a `<Capo>` that holds every string.
fn capo_of(n: Node) -> Option<u8> {
    if !n.has_tag_name("Capo") || n.children().any(|c| c.has_tag_name("string")) || child(n, "active").and_then(|c| c.text()).is_some_and(|t| t.trim() == "0") {
        return None;
    }
    let fret = child(n, "fretPosition").and_then(|c| c.text()?.trim().parse::<u8>().ok()).unwrap_or(1);
    (fret >= 1 && fret <= crate::guitar::MAX_CAPO).then_some(fret)
}

/// NovaScore used to list the strings of a transposing guitar as they sound. Such a file shows it in the frets of at
/// least one of its staves (MuseScore, saving it again, only recalculates those of the tablature).
fn lists_sounding_strings(score: Node, staves: &[String], strings: &[u8]) -> bool {
    score.children().filter(|c| c.has_tag_name("Staff") && c.attribute("id").is_some_and(|id| staves.iter().any(|s| s == id))).any(|staff| {
        let (mut seen, mut sounding) = (0, 0);
        for note in staff.descendants().filter(|n| n.has_tag_name("Note")) {
            let (Some(pitch), Some(fret), Some(string)) = (int_of(note, "pitch"), int_of(note, "fret"), int_of(note, "string")) else { continue };
            // strings are counted from the highest, which is listed last
            let Some(&open) = usize::try_from(string).ok().and_then(|s| strings.len().checked_sub(s + 1)).and_then(|i| strings.get(i)) else { continue };
            seen += 1;
            sounding += usize::from(pitch as i64 - open as i64 == fret as i64);
        }
        seen > 0 && sounding * 2 > seen
    })
}

fn bend_of_text(t: &str) -> Option<u8> {
    match t.trim().to_lowercase().as_str() {
        "1/2" | "½" => Some(1),
        "full" => Some(2),
        "1 1/2" | "1½" => Some(3),
        "2" => Some(4),
        _ => None,
    }
}

fn key_fifths(n: Node) -> Option<i8> {
    int_of(n, "concertKey").or_else(|| int_of(n, "accidental")).or_else(|| int_of(n, "key")).map(|v| v.clamp(-7, 7) as i8)
}

fn plain_text(n: Node) -> String {
    n.descendants().filter(|d| d.is_text()).map(|d| d.text().unwrap_or("")).collect::<String>().trim().to_string()
}

struct StaffInfo {
    id: String,
    name: String,
    program: u8,
    volume: u8,
    /// Pan, reverb and chorus.
    mix: [u8; 3],
    clef: Clef,
    percussion: bool,
    clef_set: bool,
    group: u32,
    transpose: Option<Transpose>,
    /// Open strings of the instrument (`<StringData>`), lowest first.
    tuning: Option<Vec<u8>>,
    /// Tablature staff (its notes repeat those of the staff above and carry the strings).
    tab: bool,
    instrument_xml: Option<String>,
    staff_xml: Option<String>,
    /// `(type, staves, column)` of the brackets that start here, and whether barlines go on to the next staff.
    brackets: Vec<(u8, usize, u8)>,
    barline_down: bool,
}

/// Elements that are read but not represented yet, with the label used in the warning.
/// Returns (kept, lost): features that are not shown by NovaScore but are copied back when the
/// score is saved as MuseScore, and features that would be dropped on saving.
fn ignored_features(score: Node, preserve: bool, first_staff: &str) -> (Vec<&'static str>, Vec<&'static str>) {
    let mut kept: BTreeSet<&'static str> = BTreeSet::new();
    let mut lost: BTreeSet<&'static str> = BTreeSet::new();
    for n in score.descendants().filter(|n| n.is_element()) {
        if n.has_tag_name("Harmony") && is_native_harmony(n, first_staff) {
            continue;
        }
        // Dynamics and articulations NovaScore understands are imported, not ignored; the
        // <Articulation> entries of instrument definitions have no subtype.
        if marker_of(n).is_some() || jump_of(n).is_some() || lyric_of(n).is_some() || staff_text_of(n).is_some() {
            continue;
        }
        if (n.has_tag_name("Dynamic") && dynamic_of(n).is_some()) || (n.has_tag_name("Articulation") && (text_of(n, "subtype").is_none() || artic_of(n).is_some())) || (n.has_tag_name("Ornament") && artic_of(n).is_some()) {
            continue;
        }
        // (a fermata with no chord or rest after it sits on the barline: not shown yet)
        if (n.has_tag_name("Fermata") && text_of(n, "subtype").is_some_and(|s| Fermata::from_mscx(&s).is_some()) && n.next_siblings().any(|s| s.has_tag_name("Chord") || s.has_tag_name("Rest"))) || (n.has_tag_name("Breath") && text_of(n, "symbol").is_some_and(|s| Breath::from_mscx(&s).is_some())) {
            continue;
        }
        if native_effect(n).is_some() || plain_text_of(n).is_some() {
            continue;
        }
        if matches!(n.tag_name().name(), "grace8after" | "grace16after" | "grace32after") {
            lost.insert("notas de adorno posteriores");
            continue;
        }
        let label = match n.tag_name().name() {
            "Dynamic" => "dinámicas",
            "Spanner" => match n.attribute("type") {
                _ => continue,
            },
            "Articulation" | "Artic" => "otras articulaciones",
            "Lyrics" => "letra",
            "StaffText" | "SystemText" | "TempoText" => "textos de pentagrama",
            "Harmony" => "cifrado de acordes",
            "Fermata" => "calderones",
            "Arpeggio" => "arpegios",
            "Ornament" => "ornamentos",
            "Fingering" => "digitaciones",
            "Jump" | "Marker" => "saltos y marcas poco habituales (no se ejecutan)",
            "Image" => "imágenes",
            _ => continue,
        };
        // Spanners (slurs, hairpins...) point at other notes, so they cannot be copied safely.
        let spanner = matches!(n.tag_name().name(), "Slur" | "HairPin" | "Ottava" | "Pedal" | "Trill" | "Volta" | "Spanner");
        if preserve && !spanner {
            kept.insert(label);
        } else {
            lost.insert(label);
        }
    }
    (kept.into_iter().collect(), lost.into_iter().collect())
}

// -------------------------------------------------------------------- import

pub fn import_mscx(text: &str) -> Result<ImportReport, String> {
    import_mscx_styled(text, None)
}

/// Elements that stay local to a place in the score and can be copied back verbatim.
/// El acorde de un `<Harmony>` de MuseScore: (fundamental, calidad, bajo). `None` si no es un cifrado
/// que NovaScore entienda (sin raíz, o con una calidad fuera de su modelo).
fn harmony_of(el: Node) -> Option<(u8, crate::chords::Quality, u8, [i8; 2])> {
    // MuseScore 4.6 en adelante mete el acorde en `<harmonyInfo>`; antes iba suelto. Con más de uno es un
    // poliacorde, que no cabe en el modelo.
    let mut inner = el.children().filter(|c| c.has_tag_name("harmonyInfo"));
    let el = match (inner.next(), inner.next()) {
        (Some(_), Some(_)) => return None,
        (one, _) => one.unwrap_or(el),
    };
    let root = int_of(el, "root")? as i32;
    // La calidad va como texto (`<name>`) o, en archivos anteriores, como identificador de la lista estándar
    // (`<extension>`); sin ninguno, el acorde es mayor.
    let quality = match (text_of(el, "name"), int_of(el, "extension")) {
        (Some(name), _) => crate::chords::ChordMark::parse(&format!("C{name}"))?.1,
        (None, Some(id)) => crate::chords::quality_of_mscx_chord_id(id)?,
        (None, None) => crate::chords::Quality::Major,
    };
    let root = root.clamp(-1, 33);
    let bass = int_of(el, "bass").or_else(|| int_of(el, "base")).map_or(root, |b| (b as i32).clamp(-1, 33));
    Some((crate::chords::tpc_to_pc(root), quality, crate::chords::tpc_to_pc(bass), [root as i8, bass as i8]))
}

/// ¿Es un cifrado que NovaScore importa de forma nativa? Solo el de la primera voz del primer pentagrama.
fn is_native_harmony(n: Node, first_staff: &str) -> bool {
    if harmony_of(n).is_none() {
        return false;
    }
    let Some(parent) = n.parent_element() else { return false };
    let Some(measure) = (if parent.has_tag_name("voice") { parent.parent_element() } else { Some(parent) }) else { return false };
    let first_voice = !parent.has_tag_name("voice") || measure.children().find(|c| c.has_tag_name("voice")) == Some(parent);
    first_voice && measure.parent_element().and_then(|s| s.attribute("id")) == Some(first_staff)
}

/// A `<BarLine>` this program draws itself (double, final, dashed or dotted).
fn barline_of(n: Node) -> Option<Barline> {
    if !n.has_tag_name("BarLine") {
        return None;
    }
    Barline::from_mscx_subtype(text_of(n, "subtype")?.trim())
}

const VOICE_SKIP: [&str; 10] = ["Chord", "Rest", "Tuplet", "endTuplet", "location", "TimeSig", "KeySig", "Clef", "Tempo", "Spanner"];
const CHORD_SKIP: [&str; 12] = ["move", "staffMove", "durationType", "dots", "Note", "Tuplet", "Spanner", "duration", "BeamMode", "StemDirection", "visible", "color"];
/// The text of a `<Fingering>` that has nothing else in it (no offset or style of its own), which NovaScore draws itself.
fn simple_fingering(c: Node) -> Option<String> {
    if !c.has_tag_name("Fingering") {
        return None;
    }
    let mut text = None;
    for x in c.children().filter(|x| x.is_element()) {
        match x.tag_name().name() {
            "text" if x.children().all(|y| y.is_text()) => text = x.text().map(|s| s.trim().to_string()),
            "eid" | "linkedMain" => {}
            _ => return None,
        }
    }
    text.filter(|s| !s.is_empty() && s.chars().count() <= 4)
}

const NOTE_SKIP: [&str; 8] = ["pitch", "tpc", "tpc2", "Tie", "Spanner", "play", "visible", "color"];

pub fn import_mscx_styled(text: &str, style: Option<String>) -> Result<ImportReport, String> {
    let text = crate::excerpts::without_multi_rests(text);
    let text: &str = &text;
    let doc = Document::parse(text).map_err(|e| format!("XML de MuseScore inválido: {e}"))?;
    let root = doc.root_element();
    if !root.has_tag_name("museScore") {
        return Err("No es un archivo de MuseScore".into());
    }
    let version = root.attribute("version").unwrap_or("?").to_string();
    // Verbatim copies are only valid inside a MuseScore 4 file.
    let preserve = version.starts_with('4');
    let src = |n: Node| text[n.range()].to_string();
    let score_el = child(root, "Score").ok_or("El archivo no contiene una partitura")?;

    let mut warnings: Vec<String> = Vec::new();
    let mut score = Score::new("Sin título", TimeSig { num: 4, den: 4 }, 0, 0);
    score.parts.clear();
    // version 4 keeps the style in its own file; older ones inside the score
    let style_text = style.clone().or_else(|| child(score_el, "Style").map(src));
    score.numbering = style_text.as_deref().and_then(Numbering::from_style);
    score.page = style_text.as_deref().and_then(PageSetup::from_style);
    score.read_view_style(style_text.as_deref());
    if preserve {
        score.ms_style = style;
    }

    // ---- metadata
    let meta = |name: &str| {
        score_el
            .children()
            .find(|c| c.has_tag_name("metaTag") && c.attribute("name") == Some(name))
            .map(|c| c.text().unwrap_or("").trim().to_string())
            .filter(|s| !s.is_empty())
    };
    let styled_text = |style: &str| {
        score_el
            .descendants()
            .filter(|n| n.has_tag_name("Text"))
            .find(|n| text_of(*n, "style").as_deref() == Some(style))
            .and_then(|n| child(n, "text").map(plain_text))
            .filter(|s| !s.is_empty())
    };
    if let Some(t) = meta("workTitle").or_else(|| styled_text("Title")) {
        score.title = t;
    }
    if let Some(c) = meta("composer").or_else(|| styled_text("Composer")) {
        score.composer = c.lines().next().unwrap_or("").trim().to_string();
    }
    score.subtitle = meta("subtitle").or_else(|| styled_text("subtitle")).or_else(|| styled_text("Subtitle")).unwrap_or_default();
    score.lyricist = meta("lyricist").or_else(|| meta("poet")).or_else(|| styled_text("lyricist")).or_else(|| styled_text("poet")).unwrap_or_default();
    score.copyright = meta("copyright").unwrap_or_default();
    score.header_footer = style_text.as_deref().and_then(HeaderFooter::from_style);
    score.text_styles = style_text.as_deref().map(text_styles_from).unwrap_or_default();

    // ---- parts and staves (one of our parts per staff)
    let mut staves: Vec<StaffInfo> = Vec::new();
    for (group, part) in score_el.children().filter(|c| c.has_tag_name("Part")).enumerate() {
        let inst = child(part, "Instrument");
        let mut name = inst.and_then(|i| text_of(i, "longName")).filter(|s| !s.is_empty()).or_else(|| text_of(part, "trackName")).filter(|s| !s.is_empty()).unwrap_or_else(|| "Instrumento".into());
        if let Some(n) = inst.and_then(|i| text_of(i, "trackName")).filter(|s| !s.is_empty() && name == "Instrumento") {
            name = n;
        }
        let channel = inst.and_then(|i| {
            let chans: Vec<Node> = i.children().filter(|c| c.has_tag_name("Channel")).collect();
            chans.iter().find(|c| c.attribute("name").is_none()).or(chans.first()).copied()
        });
        let program = channel.and_then(|c| child(c, "program")).and_then(|p| p.attribute("value")).and_then(|v| v.parse::<i32>().ok()).unwrap_or(0).clamp(0, 127) as u8;
        let volume = channel
            .and_then(|c| c.children().find(|x| x.has_tag_name("controller") && x.attribute("ctrl") == Some("7")))
            .and_then(|x| x.attribute("value"))
            .and_then(|v| v.parse::<i32>().ok())
            .unwrap_or(100)
            .clamp(0, 127) as u8;
        let controller = |number: &str, usual: u8| {
            channel
                .and_then(|c| c.children().find(|x| x.has_tag_name("controller") && x.attribute("ctrl") == Some(number)))
                .and_then(|x| x.attribute("value"))
                .and_then(|v| v.parse::<i32>().ok())
                .map_or(usual, |v| v.clamp(0, 127) as u8)
        };
        let mix = [controller("10", crate::PAN_CENTRE), controller("91", 0), controller("93", 0)];
        // sounding = written + interval, as in MuseScore's <transposeDiatonic>/<transposeChromatic>
        let transpose = inst.and_then(|i| {
            let (d, c) = (int_of(i, "transposeDiatonic").unwrap_or(0), int_of(i, "transposeChromatic").unwrap_or(0));
            (d != 0 || c != 0).then(|| Transpose { diatonic: d.clamp(-127, 127) as i8, chromatic: c.clamp(-127, 127) as i8 })
        });
        let part_staves: Vec<Node> = part.children().filter(|c| c.has_tag_name("Staff")).collect();
        // MuseScore lists the strings as they are written: a fret is the pitch minus the transposition minus the string
        let listed: Vec<u8> = inst.and_then(|i| i.descendants().find(|n| n.has_tag_name("StringData"))).map(|d| d.children().filter(|c| c.has_tag_name("string")).filter_map(|c| c.text()?.trim().parse::<u8>().ok()).collect()).unwrap_or_default();
        let chromatic = transpose.map_or(0, |t| t.chromatic as i32);
        let ids: Vec<String> = part_staves.iter().enumerate().map(|(k, st)| st.attribute("id").map_or_else(|| (staves.len() + k + 1).to_string(), str::to_string)).collect();
        let shift = if chromatic != 0 && !lists_sounding_strings(score_el, &ids, &listed) { chromatic } else { 0 };
        let tuning: Option<Vec<u8>> = (!listed.is_empty()).then(|| listed.iter().map(|&m| (m as i32 + shift).clamp(0, 127) as u8).collect());
        for st in part_staves.iter() {
            let percussion = child(*st, "StaffType").and_then(|t| t.attribute("group")) == Some("percussion");
            let clef_txt = text_of(*st, "defaultClef").or_else(|| text_of(*st, "defaultConcertClef")).or_else(|| text_of(*st, "defaultTransposingClef"));
            let (clef, perc_clef) = clef_txt.as_deref().map(clef_of).unwrap_or((Clef::Treble, false));
            staves.push(StaffInfo {
                // MuseScore 4.6 omits the id inside <Part>: staves are then numbered in order.
                id: st.attribute("id").map(str::to_string).unwrap_or_else(|| (staves.len() + 1).to_string()),
                name: name.clone(),
                program,
                volume,
                mix,
                clef,
                percussion: percussion || perc_clef,
                clef_set: clef_txt.is_some(),
                group: group as u32,
                transpose: transpose.or_else(|| clef_txt.as_deref().and_then(octave_clef)),
                tuning: tuning.clone(),
                tab: child(*st, "StaffType").and_then(|t| t.attribute("group")) == Some("tablature"),
                brackets: st
                    .children()
                    .filter(|c| c.has_tag_name("bracket"))
                    .filter_map(|c| {
                        let number = |name: &str| c.attribute(name).and_then(|v| v.parse::<usize>().ok());
                        Some((number("type")? as u8, number("span")?, number("col").unwrap_or(0).min(255) as u8))
                    })
                    .collect(),
                barline_down: child(*st, "barLineSpan").and_then(|b| b.text()).is_some_and(|t| t.trim() != "0"),
                instrument_xml: if preserve { inst.map(src) } else { None },
                staff_xml: if preserve {
                    // contents between <Staff ...> and </Staff>
                    let full = src(*st);
                    full.find('>').and_then(|a| full.rfind("</Staff>").map(|b| full[a + 1..b].to_string()))
                } else {
                    None
                },
            });
        }
    }
    if staves.is_empty() {
        return Err("La partitura no define ningún instrumento".into());
    }

    // ---- measures of every staff
    let mut time_map: std::collections::BTreeMap<usize, TimeSig> = Default::default();
    let mut got_key = false;
    let mut staff_changes: Vec<std::collections::BTreeMap<usize, crate::instruments::InstrumentChange>> = vec![Default::default(); staves.len()];
    // (measure, tick) -> (tempo, silent)
    let mut tempo_marks: std::collections::BTreeMap<(usize, u32), (u32, bool)> = Default::default();
    let mut swing_marks: std::collections::BTreeMap<(usize, u32), (u32, u8)> = Default::default();
    let mut key_map: std::collections::BTreeMap<usize, i8> = Default::default();
    // key signature of each staff (concert key) by measure
    let mut staff_keys: Vec<std::collections::BTreeMap<usize, i8>> = vec![Default::default(); staves.len()];
    // clefs of each staff by position
    let mut staff_clefs: Vec<std::collections::BTreeMap<(usize, u32), Clef>> = vec![Default::default(); staves.len()];
    let (mut irregular, mut dropped_voices) = (0usize, 0usize);
    let mut max_measures = 0usize;
    let mut length_map: std::collections::BTreeMap<usize, u32> = Default::default();
    let mut barline_map: std::collections::BTreeMap<usize, Barline> = Default::default();
    let mut rehearsals: std::collections::BTreeMap<usize, String> = Default::default();
    let mut breaks: std::collections::BTreeMap<usize, LayoutBreak> = Default::default();
    let mut rehearsal_adjusts: std::collections::BTreeMap<usize, Adjust> = Default::default();
    let frames = frames_of(score_el);
    // keyed by staff, kind, voice and start
    let mut line_adjusts: HashMap<(usize, SpannerKind, usize, usize, u32), Adjust> = Default::default();
    let mut harmony_chords: Vec<crate::chords::ChordMark> = Vec::new();
    let mut diagrams: Vec<crate::diagrams::FretDiagram> = Vec::new();
    let mut capos = vec![0u8; staves.len()];
    let mut raw_staves: Vec<Vec<Vec<Vec<Raw>>>> = (0..staves.len()).map(|_| Vec::new()).collect(); // staff -> voice -> measure -> events
    let mut measure_extras: Vec<Vec<Vec<String>>> = (0..staves.len()).map(|_| Vec::new()).collect(); // staff -> measure -> fragments
    let mut measure_nav: Vec<Vec<(Vec<Marker>, Option<Jump>)>> = (0..staves.len()).map(|_| Vec::new()).collect();
    let mut measure_repeats: Vec<Vec<(bool, u8)>> = (0..staves.len()).map(|_| Vec::new()).collect();
    let mut staff_spanners: Vec<Vec<(SpannerKind, usize, SpPos, SpPos, u8)>> = (0..staves.len()).map(|_| Vec::new()).collect();

    for st in score_el.children().filter(|c| c.has_tag_name("Staff")) {
        let Some(si) = staves.iter().position(|s| Some(s.id.as_str()) == st.attribute("id")) else { continue };
        let mut cur_len: i64 = score.time.measure_ticks() as i64;
        // MuseScore 2/3 tuplet definitions are referenced by id from the chords.
        let mut tuplet_defs: HashMap<String, (u8, u8)> = HashMap::new();
        let mut tuplet_starts: HashMap<(usize, String), i64> = HashMap::new();
        // Slurs and hairpins: start positions waiting for their end (MuseScore 2/3 ids), and
        // ones that give their end relative to the start (MuseScore 4 locations).
        let mut meas_lens: Vec<i64> = Vec::new();
        // (kind, voice, start, ..., endings of a volta)
        let mut sp_open: HashMap<String, (SpannerKind, usize, (usize, i64), u8)> = HashMap::new();
        let mut sp_abs: Vec<(SpannerKind, usize, (usize, i64), (usize, i64), u8)> = Vec::new();
        let mut sp_rel: Vec<(SpannerKind, usize, (usize, i64), i32, i64, u8)> = Vec::new();
        // (kind of guitar line, voice, start, end), positions as (measure, tick)
        let mut guitar_spans: Vec<(usize, usize, (usize, i64), (i64, i64))> = Vec::new();
        let fretted = staves[si].tuning.is_some() && !staves[si].percussion;
        let voices = &mut raw_staves[si];

        for (mi, me) in st.children().filter(|c| c.has_tag_name("Measure")).enumerate() {
            max_measures = max_measures.max(mi + 1);

            // Signatures and tempo, anywhere inside the measure.
            for el in me.descendants().filter(|n| n.is_element()) {
                match el.tag_name().name() {
                    "TimeSig" => {
                        if let (Some(n), Some(d)) = (int_of(el, "sigN"), int_of(el, "sigD")) {
                            if n > 0 && n <= 32 && matches!(d, 1 | 2 | 4 | 8 | 16) {
                                let ts = TimeSig { num: n as u32, den: d as u32 };
                                time_map.entry(mi).or_insert(ts);
                                if mi == 0 {
                                    score.time = ts;
                                }
                                cur_len = ts.measure_ticks() as i64;
                            }
                        }
                    }
                    "KeySig" => {
                        if let Some(f) = key_fifths(el) {
                            if mi == 0 && !got_key {
                                score.fifths = f;
                                got_key = true;
                            }
                            staff_keys[si].entry(mi).or_insert(f);
                        }
                    }
                    "Clef" => {
                        let txt = text_of(el, "concertClefType").or_else(|| text_of(el, "transposingClefType")).or_else(|| text_of(el, "subtype")).or_else(|| el.text().map(|t| t.trim().to_string()));
                        if let Some(t) = txt.filter(|t| !t.is_empty()) {
                            let (_, perc) = clef_of(&t);
                            // the clefs themselves are read with their position, inside the voices
                            if !staves[si].clef_set && mi == 0 {
                                staves[si].percussion |= perc;
                                staves[si].clef_set = true;
                            }
                        }
                    }
                    _ => {}
                }
            }

            if preserve {
                let frags: Vec<String> = me
                    .children()
                    .filter(|c| c.is_element() && !matches!(c.tag_name().name(), "voice" | "Spanner" | "startRepeat" | "endRepeat") && marker_of(*c).is_none() && jump_of(*c).is_none() && break_of(*c).is_none())
                    .map(src)
                    .collect();
                while measure_extras[si].len() <= mi {
                    measure_extras[si].push(Vec::new());
                }
                measure_extras[si][mi] = frags;
            }
            if let Some(kind) = me.children().find_map(break_of) {
                breaks.entry(mi).or_insert(kind);
            }
            // Navigation: segno, coda, fine and D.C./D.S. are measure children
            while measure_nav[si].len() <= mi {
                measure_nav[si].push((Vec::new(), None));
            }
            for c in me.children().filter(|c| c.is_element()) {
                if let Some(mk) = marker_of(c) {
                    if !measure_nav[si][mi].0.contains(&mk) {
                        measure_nav[si][mi].0.push(mk);
                    }
                } else if let Some(j) = jump_of(c) {
                    measure_nav[si][mi].1 = Some(j);
                }
            }
            // Repeat signs
            while measure_repeats[si].len() <= mi {
                measure_repeats[si].push((false, 0));
            }
            measure_repeats[si][mi] = (
                child(me, "startRepeat").is_some(),
                child(me, "endRepeat").map_or(0, |e| e.text().and_then(|t| t.trim().parse::<u8>().ok()).unwrap_or(2).max(2)),
            );
            let measure_len = me.attribute("len").and_then(frac_ticks).unwrap_or(cur_len);
            meas_lens.push(measure_len);
            if measure_len != cur_len {
                if measure_len > 0 && measure_len % MIN_TICKS as i64 == 0 && measure_len <= crate::measures::MAX_MEASURE_TICKS as i64 {
                    length_map.entry(mi).or_insert(measure_len as u32);
                } else {
                    irregular += 1;
                }
            }

            // Voice streams: elements directly in the measure form the first voice (MuseScore 2),
            // and every <voice> element is another one (MuseScore 3/4 wrap all voices).
            let is_content = |n: &Node| n.is_element() && matches!(n.tag_name().name(), "Chord" | "Rest" | "Tuplet" | "location");
            let direct = me.children().any(|c| is_content(&c));
            let mut streams: Vec<Node> = Vec::new();
            if direct {
                streams.push(me);
            }
            streams.extend(me.children().filter(|c| c.is_element() && c.has_tag_name("voice")));

            for (vi, container) in streams.iter().enumerate() {
                if vi >= MAX_VOICES {
                    dropped_voices += 1;
                    continue;
                }
                while voices.len() <= vi {
                    voices.push(Vec::new());
                }
                while voices[vi].len() <= mi {
                    voices[vi].push(Vec::new());
                }
                let mut pos: i64 = 0;
                let mut stack: Vec<(u8, u8, i64)> = Vec::new(); // MuseScore 4: <Tuplet> ... <endTuplet/>
                let mut grp_acc: Option<(u32, f64)> = None; // written ticks so far in the current tuplet group
                let mut raws: Vec<Raw> = Vec::new();
                let mut pending: Vec<Extra> = Vec::new(); // voice-level markup waiting for the next chord
                let mut pending_fermata: Option<(Fermata, Option<String>)> = None;
                let mut pending_figures: Option<String> = None;
                let mut pending_system: Option<String> = None;
                let mut pending_expression: Option<String> = None;
                let mut pending_stem: Option<StemDir> = None;
                let mut pending_grace: Vec<Grace> = Vec::new();
                let mut pending_adjust: Vec<(Target, Adjust)> = Vec::new();
                let mut pending_dyn: Option<Dynamic> = None;
                let mut pending_text: Option<String> = None;
                let mut pending_bend: Option<u8> = None;

                for el in container.children().filter(|c| c.is_element()) {
                    let native_dyn = el.has_tag_name("Dynamic") && dynamic_of(el).is_some();
                    let native_harmony = si == 0 && vi == 0 && el.has_tag_name("Harmony") && harmony_of(el).is_some();
                    if native_harmony {
                        if let Some((root, quality, bass, spelling)) = harmony_of(el) {
                            harmony_chords.push(crate::chords::ChordMark { measure: mi, tick: pos.max(0) as u32, root, quality, bass, manual: true, spelling: Some(spelling) });
                        }
                    }
                    let native_diagram = si == 0 && vi == 0 && el.has_tag_name("FretDiagram") && crate::diagrams::FretDiagram::from_mscx(el, mi, pos.max(0) as u32).is_some();
                    if native_diagram {
                        diagrams.extend(crate::diagrams::FretDiagram::from_mscx(el, mi, pos.max(0) as u32));
                        // MuseScore 4.6 keeps the chord symbol of a diagram inside it
                        if let Some((root, quality, bass, spelling)) = el.children().find(|c| c.has_tag_name("Harmony")).and_then(harmony_of) {
                            harmony_chords.push(crate::chords::ChordMark { measure: mi, tick: pos.max(0) as u32, root, quality, bass, manual: true, spelling: Some(spelling) });
                        }
                    }
                    // the capo the piece begins with belongs to the instrument; others stay as they came
                    if mi == 0 && pos == 0 {
                        if let Some(fret) = capo_of(el) {
                            capos[si] = fret;
                            continue;
                        }
                    }
                    let native_text = staff_text_of(el);
                    if native_dyn {
                        pending_dyn = dynamic_of(el);
                        pending_adjust.push((Target::Dynamic, adjust_of(el)));
                    }
                    if native_text.is_some() {
                        pending_adjust.push((Target::Text, adjust_of(el)));
                    }
                    if let Some(t) = &native_text {
                        // on a tablature staff a text like "full" is a bend, not a text of the note
                        match bend_of_text(t).filter(|_| staves[si].tab) {
                            Some(n) => pending_bend = Some(n),
                            None => pending_text = Some(t.clone()),
                        }
                    }
                    if el.has_tag_name("Tempo") {
                        // quarter notes per second
                        if let Some(t) = child(el, "tempo").and_then(|c| c.text()).and_then(|t| t.trim().parse::<f64>().ok()) {
                            let silent = child(el, "visible").and_then(|c| c.text()).map_or(false, |v| v.trim() == "0");
                            tempo_marks.entry((mi, pos.max(0) as u32)).or_insert(((t * 60.0).round() as u32, silent));
                        }
                    }
                    if el.has_tag_name("Clef") {
                        if let Some(t) = text_of(el, "concertClefType").or_else(|| text_of(el, "transposingClefType")).or_else(|| text_of(el, "subtype")).or_else(|| el.text().map(|t| t.trim().to_string())).filter(|t| !t.is_empty()) {
                            let (c, perc) = clef_of(&t);
                            if !perc {
                                staff_clefs[si].insert((mi, pos.max(0) as u32), c);
                            }
                        }
                    }
                    let native_barline = barline_of(el);
                    if let Some(k) = native_barline {
                        barline_map.entry(mi).or_insert(k);
                    }
                    // a fermata comes before its chord or rest, a breath mark after
                    let plain = |names: &[&str]| el.children().filter(|c| c.is_element()).all(|c| names.contains(&c.tag_name().name()));
                    let mut native_hold = false;
                    if el.has_tag_name("Fermata") {
                        if let Some(f) = text_of(el, "subtype").and_then(|s| Fermata::from_mscx(&s)) {
                            // with settings of its own the original is kept and written back as it was
                            native_hold = plain(&["subtype", "eid"]);
                            pending_fermata = Some((f, native_hold.then(|| src(el))));
                        }
                    }
                    if el.has_tag_name("Breath") {
                        if let (Some(b), Some(last)) = (text_of(el, "symbol").and_then(|s| Breath::from_mscx(&s)), raws.last_mut()) {
                            native_hold = plain(&["symbol", "eid"]);
                            last.breath = Some(b);
                        }
                    }
                    if el.has_tag_name("FiguredBass") {
                        if let Some(t) = crate::figured::from_mscx(el) {
                            pending_figures = Some(t);
                            native_hold = true;
                        }
                    }
                    // another instrument from this measure on
                    if el.has_tag_name("InstrumentChange") {
                        if let Some(inst) = child(el, "Instrument") {
                            let name = text_of(inst, "longName").or_else(|| text_of(inst, "trackName")).or_else(|| text_of(el, "text")).unwrap_or_default();
                            let program = child(inst, "Channel").and_then(|c| child(c, "program")).and_then(|p| p.attribute("value")).and_then(|v| v.parse::<i32>().ok()).unwrap_or(0).clamp(0, 127) as u8;
                            let (d, c) = (int_of(inst, "transposeDiatonic").unwrap_or(0), int_of(inst, "transposeChromatic").unwrap_or(0));
                            let transpose = (d != 0 || c != 0).then(|| Transpose { diatonic: d.clamp(-127, 127) as i8, chromatic: c.clamp(-127, 127) as i8 });
                            if mi > 0 {
                                staff_changes[si].insert(mi, crate::instruments::InstrumentChange { measure: mi, name, program, transpose });
                                native_hold = true;
                            }
                        }
                    }
                    let plain_text = plain_text_of(el);
                    if let Some(t) = &plain_text {
                        match el.tag_name().name() {
                            "RehearsalMark" => {
                                rehearsals.entry(mi).or_insert_with(|| t.clone());
                                rehearsal_adjusts.entry(mi).or_insert_with(|| adjust_of(el));
                            }
                            "SystemText" => {
                                let swing = child(el, "swing");
                                if let Some(s) = swing {
                                    let ratio = s.attribute("ratio").and_then(|v| v.parse::<u8>().ok()).unwrap_or(60).clamp(50, 75);
                                    swing_marks.insert((mi, pos.max(0) as u32), (crate::swing::unit_of(s.attribute("unit").unwrap_or("")), ratio));
                                }
                                // a hidden text that only carries the swing is not a text of the score
                                if swing.is_none() || text_of(el, "visible").as_deref() != Some("0") {
                                    pending_system = Some(t.clone());
                                    pending_adjust.push((Target::System, adjust_of(el)));
                                }
                            }
                            _ => {
                                pending_expression = Some(t.clone());
                                pending_adjust.push((Target::Expression, adjust_of(el)));
                            }
                        }
                    }
                    // the direction of a whole beam goes to its first chord
                    if el.has_tag_name("Beam") && plain(&["StemDirection", "eid"]) {
                        pending_stem = text_of(el, "StemDirection").and_then(|t| StemDir::from_name(&t));
                        native_hold = true;
                    }
                    if preserve && plain_text.is_none() && !native_hold && !native_dyn && native_text.is_none() && !native_harmony && !native_diagram && native_barline.is_none() && !VOICE_SKIP.contains(&el.tag_name().name()) && !(fretted && guitar_line(el).is_some()) && !el.has_tag_name("voice") {
                        pending.push(Extra { place: ExtraPlace::Before, xml: src(el) });
                    }
                    match el.tag_name().name() {
                        "Tuplet" if child(el, "normalNotes").is_some() => {
                            let a = int_of(el, "actualNotes").unwrap_or(3).clamp(1, 255) as u8;
                            let n = int_of(el, "normalNotes").unwrap_or(2).clamp(1, 255) as u8;
                            match el.attribute("id") {
                                Some(id) => {
                                    tuplet_defs.insert(id.to_string(), (a, n));
                                }
                                None => stack.push((a, n, pos)),
                            }
                        }
                        "endTuplet" => {
                            stack.pop();
                        }
                        "Spanner" if fretted && guitar_line(el).is_some() => {
                            if let (Some(kind), Some(next)) = (guitar_line(el), child(el, "next")) {
                                let (measures, ticks) = location_of(next);
                                guitar_spans.push((kind, vi, (mi, pos), (mi as i64 + measures as i64, pos + ticks)));
                            }
                        }
                        "Spanner" if matches!(el.attribute("type"), Some("HairPin") | Some("Ottava") | Some("Pedal") | Some("Trill") | Some("Volta") | Some("GradualTempoChange")) => {
                            if child(el, "next").is_some() {
                                let (kind, endings) = match el.attribute("type") {
                                    Some("Ottava") => (ottava_kind(child(el, "Ottava").and_then(|o| text_of(o, "subtype"))), 0),
                                    Some("Pedal") => (SpannerKind::Pedal, 0),
                                    Some("Trill") => (SpannerKind::Trill, 0),
                                    Some("GradualTempoChange") => (gradual_kind(child(el, "GradualTempoChange").and_then(|g| text_of(g, "tempoChangeType"))), 0),
                                    Some("Volta") => (SpannerKind::Volta, endings_mask(child(el, "Volta").and_then(|v| text_of(v, "endings")))),
                                    _ => (hairpin_kind(child(el, "HairPin").and_then(|h| int_of(h, "subtype"))), 0),
                                };
                                let (m, t) = location_of(child(el, "next").unwrap());
                                if let Some(how) = el.attribute("type").and_then(|tag| child(el, tag)).map(|n| spanner_adjust_of(n, false)).filter(|a| !a.is_default()) {
                                    line_adjusts.insert((si, kind, vi, mi, pos.max(0) as u32), how);
                                }
                                sp_rel.push((kind, vi, (mi, pos), m, t, endings));
                            }
                        }
                        "HairPin" | "Ottava" | "Pedal" | "Trill" | "Volta" if el.attribute("id").is_some() => {
                            let (kind, endings) = match el.tag_name().name() {
                                "Ottava" => (ottava_kind(text_of(el, "subtype")), 0),
                                "Pedal" => (SpannerKind::Pedal, 0),
                                "Trill" => (SpannerKind::Trill, 0),
                                "Volta" => (SpannerKind::Volta, endings_mask(text_of(el, "endings"))),
                                _ => (hairpin_kind(int_of(el, "subtype")), 0),
                            };
                            sp_open.insert(format!("h{}", el.attribute("id").unwrap()), (kind, vi, (mi, pos), endings));
                        }
                        "endSpanner" => {
                            if let Some((kind, v, start, endings)) = el.attribute("id").and_then(|id| sp_open.remove(&format!("h{id}"))) {
                                sp_abs.push((kind, v, start, (mi, pos), endings));
                            }
                        }
                        "location" => {
                            if let Some(f) = text_of(el, "fractions").and_then(|s| frac_ticks(&s)) {
                                pos += f;
                            }
                        }
                        "Chord" | "Rest" => {
                            let is_chord = el.has_tag_name("Chord");
                            if is_chord && el.children().any(|c| c.is_element() && (c.tag_name().name().starts_with("grace") || matches!(c.tag_name().name(), "acciaccatura" | "appoggiatura"))) {
                                // grace notes take no time: they wait for the chord they come before
                                let tag = el.children().find(|c| c.is_element() && (c.tag_name().name().starts_with("grace") || matches!(c.tag_name().name(), "acciaccatura" | "appoggiatura"))).map_or("", |c| c.tag_name().name());
                                let pitches: Vec<Pitch> = el
                                    .children()
                                    .filter(|c| c.has_tag_name("Note"))
                                    .filter_map(|note| {
                                        let midi = int_of(note, "pitch")? as i32;
                                        Some(if staves[si].percussion { Pitch::from_midi(midi, true) } else { spell(midi, int_of(note, "tpc").map(|v| v as i32)) })
                                    })
                                    .collect();
                                if !tag.ends_with("after") && !pitches.is_empty() && pending_grace.len() < MAX_GRACES {
                                    let ticks = text_of(el, "durationType").and_then(|d| base_ticks(&d)).unwrap_or(240).clamp(30, 480) as u32;
                                    let slur = el.children().any(|c| (c.has_tag_name("Spanner") && c.attribute("type") == Some("Slur") && child(c, "next").is_some()) || (c.has_tag_name("Slur") && c.attribute("type") == Some("start")));
                                    pending_grace.push(Grace { pitches, ticks, slash: tag == "acciaccatura", slur });
                                }
                                continue;
                            }
                            let dt = text_of(el, "durationType").unwrap_or_default();
                            let measure_rest = dt == "measure";
                            // (a chord with its own duration is half of a two-note tremolo)
                            let written: f64 = if measure_rest || (is_chord && child(el, "duration").is_some()) {
                                duration_ticks(el).unwrap_or(measure_len) as f64
                            } else {
                                let base = base_ticks(&dt).unwrap_or(480) as f64;
                                let dots = int_of(el, "dots").unwrap_or(0).clamp(0, 4) as i32;
                                base * (2.0 - 0.5f64.powi(dots))
                            };
                            // Tuplet ratio: MuseScore 2/3 reference (<Tuplet>id</Tuplet>) or MuseScore 4 stack.
                            let v2_ref = if is_chord || el.has_tag_name("Rest") { child(el, "Tuplet").and_then(|c| c.text()).map(|t| t.trim().to_string()) } else { None };
                            let (mut a_prod, mut n_prod) = (1.0f64, 1.0f64);
                            let mut tup: Option<(u8, u8, u32)> = None;
                            if let Some(id) = v2_ref.as_ref().filter(|s| !s.is_empty()) {
                                if let Some(&(a, n)) = tuplet_defs.get(id) {
                                    a_prod = a as f64;
                                    n_prod = n as f64;
                                    let gs = *tuplet_starts.entry((mi * 8 + vi, id.clone())).or_insert(pos);
                                    tup = Some((a, n, gs.max(0) as u32));
                                }
                            } else {
                                for &(a, n, _) in &stack {
                                    a_prod *= a as f64;
                                    n_prod *= n as f64;
                                }
                                if stack.len() == 1 {
                                    tup = Some((stack[0].0, stack[0].1, stack[0].2.max(0) as u32));
                                }
                            }
                            // Inside a group positions are rounded from its start so that a 7:4 adds up exactly.
                            let real = match tup {
                                Some((a, n, gs)) if (v2_ref.is_some() || stack.len() == 1) && !measure_rest => {
                                    let acc = match grp_acc {
                                        Some((g, x)) if g == gs => x,
                                        _ => 0.0,
                                    };
                                    grp_acc = Some((gs, acc + written));
                                    let at = |x: f64| (x * n as f64 / a as f64 + 1e-9).round();
                                    (at(acc + written) - at(acc)) as i64
                                }
                                _ => {
                                    grp_acc = None;
                                    (written * n_prod / a_prod).round() as i64
                                }
                            };
                            let mut guitar_fx = crate::guitar::GuitarFx::default();
                            let mut bend_read: Option<u8> = None;
                            if is_chord && fretted {
                                for note in el.children().filter(|c| c.has_tag_name("Note")) {
                                    if let Some((n, shape)) = child(note, "Bend").and_then(bend_of) {
                                        (bend_read, guitar_fx.bend) = (Some(n), shape);
                                    }
                                    guitar_fx.dead |= int_of(note, "dead") == Some(1);
                                    guitar_fx.harmonic |= text_of(note, "head").as_deref() == Some("diamond");
                                }
                            }
                            let mut pitches = Vec::new();
                            let mut note_strings: Vec<u8> = Vec::new();
                            let mut note_fingers: Vec<String> = Vec::new();
                            let mut tie = false;
                            if is_chord {
                                for note in el.children().filter(|c| c.is_element() && c.has_tag_name("Note")) {
                                    let Some(midi) = int_of(note, "pitch") else { continue };
                                    // string numbers: MuseScore counts from the highest string at 0, MusicXML from 1
                                    note_fingers.push(note.children().find_map(simple_fingering).unwrap_or_default());
                                    note_strings.push(int_of(note, "string").map_or(0, |v| (v + 1).clamp(0, 255) as u8));
                                    let tpc = int_of(note, "tpc").map(|v| v as i32);
                                    pitches.push(if staves[si].percussion { Pitch::from_midi(midi as i32, true) } else { spell(midi as i32, tpc) });
                                    tie |= note.children().any(|c| {
                                        c.is_element()
                                            && (c.has_tag_name("Tie") || (c.has_tag_name("Spanner") && c.attribute("type") == Some("Tie") && child(c, "next").is_some()))
                                    });
                                }
                            }
                            let rest = !is_chord || pitches.is_empty();
                            let mut extras: Vec<Extra> = std::mem::take(&mut pending);
                            if preserve {
                                for c in el.children().filter(|c| c.is_element() && !CHORD_SKIP.contains(&c.tag_name().name()) && !((c.has_tag_name("Articulation") || c.has_tag_name("Ornament")) && artic_of(*c).is_some()) && lyric_of(*c).is_none() && native_effect(*c).is_none()) {
                                    extras.push(Extra { place: ExtraPlace::Inside, xml: src(c) });
                                }
                                for note in el.children().filter(|c| c.is_element() && c.has_tag_name("Note")) {
                                    let Some(midi) = int_of(note, "pitch") else { continue };
                                    // what was read into the guitar techniques is not kept besides
                                    let read = |c: &Node| {
                                        fretted
                                            && match c.tag_name().name() {
                                                "Bend" => bend_of(*c).is_some(),
                                                "dead" => true,
                                                "head" => matches!(c.text(), Some("diamond")) || (int_of(note, "dead") == Some(1) && c.text() == Some("cross")),
                                                _ => false,
                                            }
                                    };
                                    for c in note.children().filter(|c| c.is_element() && !NOTE_SKIP.contains(&c.tag_name().name()) && !read(c) && simple_fingering(*c).is_none()) {
                                        extras.push(Extra { place: ExtraPlace::Note(midi as i32), xml: src(c) });
                                    }
                                }
                            }
                            // guitar techniques of a tablature staff: a hammer-on or pull-off is a spanner of the chord, a slide a
                            // glissando of its note, a bend the text over it
                            let mut tech_read: Option<Tech> = bend_read.or(pending_bend.take()).map(Tech::Bend);
                            if is_chord && staves[si].tab {
                                if el.children().any(|c| c.has_tag_name("Spanner") && c.attribute("type") == Some("HammerOnPullOff") && child(c, "next").is_some()) {
                                    tech_read = Some(Tech::Hammer);
                                }
                                let slide = el.children().filter(|c| c.has_tag_name("Note")).any(|note| note.children().any(|c| c.has_tag_name("Spanner") && c.attribute("type") == Some("Glissando") && child(c, "next").is_some()));
                                if slide {
                                    tech_read = Some(Tech::Slide);
                                }
                            }
                            if is_chord {
                                for c in el.children().filter(|c| c.is_element()) {
                                    match c.tag_name().name() {
                                        // MuseScore 4: <Spanner type="Slur"><next><location>..
                                        "Spanner" if c.attribute("type") == Some("Slur") => {
                                            if let Some(nx) = child(c, "next") {
                                                let (m, t) = location_of(nx);
                                                if let Some(n) = child(c, "Slur") {
                                                    // which side it is on, as the writer works it out
                                                    let mut at = crate::Event::new(0, 0, Content::note(pitches.clone(), false));
                                                    at.stem = child(el, "StemDirection").and_then(|s| s.text()).and_then(StemDir::from_name);
                                                    let voices = me.children().filter(|c| c.has_tag_name("voice")).count() > 1;
                                                    let how = spanner_adjust_of(n, slur_below(Some(&at), staves[si].clef, voices, vi));
                                                    if !how.is_default() {
                                                        line_adjusts.insert((si, SpannerKind::Slur, vi, mi, pos.max(0) as u32), how);
                                                    }
                                                }
                                                sp_rel.push((SpannerKind::Slur, vi, (mi, pos), m, t, 0));
                                            }
                                        }
                                        // MuseScore 2/3: <Slur type="start|stop" id="..."/>
                                        "Slur" if c.attribute("type").is_some() => {
                                            let key = format!("s{}", c.attribute("id").unwrap_or(""));
                                            match c.attribute("type") {
                                                Some("start") => {
                                                    sp_open.insert(key, (SpannerKind::Slur, vi, (mi, pos), 0));
                                                }
                                                Some("stop") => {
                                                    if let Some((kind, v, start, _)) = sp_open.remove(&key) {
                                                        sp_abs.push((kind, v, start, (mi, pos), 0));
                                                    }
                                                }
                                                _ => {}
                                            }
                                        }
                                        _ => {}
                                    }
                                }
                            }
                            if !measure_rest || real > 0 {
                                let mut articulations: Vec<Artic> = Vec::new();
                                for c in el.children().filter(|c| c.is_element() && (c.has_tag_name("Articulation") || c.has_tag_name("Ornament"))) {
                                    if let Some(a) = artic_of(c) {
                                        if !articulations.contains(&a) {
                                            articulations.push(a);
                                        }
                                    }
                                }
                                let mut own = adjust_of(el);
                                if let Some(note) = el.children().find(|c| c.has_tag_name("Note")) {
                                    let n = adjust_of(note);
                                    own.hidden |= n.hidden;
                                    own.color = own.color.or(n.color);
                                }
                                (own.x, own.y) = (0, 0);
                                let mut adjust: Vec<Adjusted> = pending_adjust.drain(..).filter(|(_, a)| !a.is_default()).map(|(of, how)| Adjusted { of, how }).collect();
                                if !own.is_default() {
                                    adjust.push(Adjusted { of: Target::Note, how: own });
                                }
                                raws.push(Raw { cross: int_of(el, "move").or_else(|| int_of(el, "staffMove")).unwrap_or(0).clamp(-3, 3) as i8, adjust, start: pos.max(0) as u32, ticks: real.max(0) as u32, pitches, rest, tie, tup, extras, dynamic: pending_dyn.take(), articulations, strings: if staves[si].tab { note_strings } else { Vec::new() }, fingers: note_fingers, figures: pending_figures.take(), text: pending_text.take(), tech: tech_read, guitar: guitar_fx, system_text: pending_system.take(), expression: pending_expression.take(), stem: text_of(el, "StemDirection").and_then(|t| StemDir::from_name(&t)).or(pending_stem.take()), beam: text_of(el, "BeamMode").and_then(|t| BeamMode::from_mscx(&t)), file_beam: None, fermata: pending_fermata.take().map(|f| f.0), breath: None, grace: Some(std::mem::take(&mut pending_grace)).filter(|_| !rest).unwrap_or_default(), arpeggio: el.children().find_map(|c| match native_effect(c) { Some(Native::Arpeggio(a)) => Some(a), _ => None }), tremolo: el.children().find_map(|c| match native_effect(c) { Some(Native::Tremolo(t)) => Some(t), _ => None }), gliss: el.children().filter(|c| c.has_tag_name("Note") && !staves[si].tab).flat_map(|note| note.children()).find(|c| c.has_tag_name("Spanner") && c.attribute("type") == Some("Glissando") && child(*c, "next").is_some()).map(|c| if child(c, "Glissando").and_then(|g| text_of(g, "subtype")).as_deref() == Some("1") { Gliss::Wavy } else { Gliss::Straight }), lyrics: if rest { Vec::new() } else { el.children().filter_map(|c| lyric_of(c)).map(|(mut l, ext)| { if ext > 0 { l.extend_to = Some(SpPos { measure: mi, tick: (pos + real + ext as i64).max(0) as u32 }); } l }).collect() } });
                            }
                            pos += real;
                        }
                        _ => {}
                    }
                }

                // A fermata with nothing after it belongs to the barline: kept as it was.
                if let (Some((_, Some(xml))), true) = (pending_fermata.take(), preserve) {
                    pending.push(Extra { place: ExtraPlace::Before, xml });
                }

                // Markup after the last chord of the voice.
                if let Some(last) = raws.last_mut() {
                    last.extras.extend(pending.drain(..).map(|e| Extra { place: ExtraPlace::After, xml: e.xml }));
                }

                voices[vi][mi] = raws;
            }
        }
        // Resolve relative ends (MuseScore 4) into absolute positions.
        let len_at = |m: i64| -> i64 { meas_lens.get(m.max(0) as usize).copied().or(meas_lens.last().copied()).unwrap_or(1920) };
        for (kind, vi, start, end) in guitar_spans {
            for (mi, raws) in voices.get_mut(vi).into_iter().flat_map(|v| v.iter_mut().enumerate()) {
                for r in raws.iter_mut().filter(|r| !r.rest) {
                    let at = (mi, r.start as i64);
                    if at >= start && (at.0 as i64, at.1) < end {
                        match kind {
                            0 => r.guitar.palm_mute = true,
                            1 => r.guitar.let_ring = true,
                            _ => r.guitar.vibrato = true,
                        }
                    }
                }
            }
        }
        for (kind, vi, start, measures, ticks, endings) in sp_rel {
            let (mut m, mut t) = (start.0 as i64 + measures as i64, start.1 + ticks);
            while t > len_at(m) {
                t -= len_at(m);
                m += 1;
            }
            while t < 0 && m > 0 {
                m -= 1;
                t += len_at(m);
            }
            sp_abs.push((kind, vi, start, (m.max(0) as usize, t.max(0)), endings));
        }
        for (kind, vi, a, b, endings) in sp_abs {
            let fix = |p: (usize, i64)| -> SpPos { SpPos { measure: p.0, tick: p.1.max(0) as u32 } };
            staff_spanners[si].push((kind, vi, fix(a), fix(b), endings));
        }
        // MuseScore stores the written pitch of notes under an octave line; the sounding pitch
        // (what NovaScore keeps) is the written one moved by the line.
        for &(kind, _, a, b, _) in &staff_spanners[si] {
            let k = kind.octaves();
            if k == 0 {
                continue;
            }
            for voice in voices.iter_mut() {
                for (mi, raws) in voice.iter_mut().enumerate() {
                    for r in raws.iter_mut() {
                        let pos = SpPos { measure: mi, tick: r.start };
                        if pos >= a && pos < b {
                            for p in r.pitches.iter_mut().chain(r.grace.iter_mut().flat_map(|g| g.pitches.iter_mut())) {
                                p.octave += k as i8;
                            }
                        }
                    }
                }
            }
        }
    }

    // ---- build our model
    // the key changes of the score come from the staves that start in its key; a staff in another key keeps its own
    for km in &staff_keys {
        if km.get(&0).map_or(true, |&k| k == score.fifths) {
            for (&mi, &f) in km {
                if mi > 0 {
                    key_map.entry(mi).or_insert(f);
                }
            }
        }
    }
    let mut prev_key = score.fifths;
    for (&mi, &f) in &key_map {
        if f != prev_key {
            score.key_changes.push(KeyChange { measure: mi, fifths: f });
            prev_key = f;
        }
    }
    score.time = time_map.get(&0).copied().unwrap_or(score.time);
    let mut prev = score.time;
    for (&mi, &ts) in &time_map {
        if mi > 0 && ts != prev {
            score.time_changes.push(TimeChange { measure: mi, time: ts });
            prev = ts;
        }
    }
    score.measure_lengths = length_map.into_iter().filter(|&(m, t)| t != score.time_at(m).measure_ticks()).map(|(measure, ticks)| MeasureLength { measure, ticks }).collect();
    score.set_tempo_marks(tempo_marks, max_measures);
    // the final barline of the last measure is the usual one
    score.barlines = barline_map.into_iter().filter(|&(m, k)| !(k == Barline::Final && m + 1 >= max_measures)).map(|(measure, kind)| BarlineMark { measure, kind }).collect();
    let lens: Vec<u32> = (0..max_measures.max(1)).map(|i| score.measure_len(i)).collect();
    // A tablature staff repeats the notes of the staff above it in its part: it is not a part of its own, but the
    // strings of its notes go to that staff.
    let mut tab_target: HashMap<usize, usize> = HashMap::new();
    let mut tab_maps: HashMap<usize, HashMap<(usize, u32, i32), u8>> = HashMap::new();
    let mut tech_maps: HashMap<usize, HashMap<(usize, u32), Tech>> = HashMap::new();
    let mut fx_maps: HashMap<usize, HashMap<(usize, u32), crate::guitar::GuitarFx>> = HashMap::new();
    for (si, info) in staves.iter().enumerate() {
        if !info.tab {
            continue;
        }
        if let Some(ti) = (0..si).rev().find(|&t| !staves[t].tab && staves[t].group == info.group) {
            tab_target.insert(si, ti);
            let map = tab_maps.entry(ti).or_default();
            let techs = tech_maps.entry(ti).or_default();
            for voice in &raw_staves[si] {
                for (mi, raws) in voice.iter().enumerate() {
                    for r in raws {
                        if let Some(t) = r.tech {
                            techs.insert((mi, r.start), t);
                        }
                        if !r.guitar.is_default() {
                            fx_maps.entry(ti).or_default().insert((mi, r.start), r.guitar);
                        }
                        for (p, &sn) in r.pitches.iter().zip(&r.strings) {
                            if sn > 0 {
                                map.insert((mi, r.start, p.midi()), sn);
                            }
                        }
                    }
                }
            }
        }
    }
    // the staff of the file each part came from
    let mut staff_of_part: Vec<usize> = Vec::new();
    let mut pushed_group = None;
    for (si, info) in staves.iter().enumerate() {
        if tab_target.contains_key(&si) {
            continue;
        }
        let mut raw = std::mem::take(&mut raw_staves[si]);
        if raw.is_empty() {
            raw.push(Vec::new());
        }
        // a tablature staff with no standard staff above it is a tablature-only part
        let tab_only = info.tab && !tab_maps.contains_key(&si);
        let tuning = info.tuning.clone().filter(|_| info.tab || tab_maps.contains_key(&si)).or_else(|| tab_only.then(|| crate::tab::GUITAR.to_vec()));
        if let (Some(tn), Some(map)) = (&tuning, tab_maps.get(&si)) {
            for (mi, raws) in raw.iter_mut().flat_map(|v| v.iter_mut().enumerate()) {
                for r in raws.iter_mut().filter(|r| !r.rest) {
                    let mut pairs: Vec<(Pitch, Option<u8>)> = r.pitches.iter().map(|p| (*p, map.get(&(mi, r.start, p.midi())).copied())).collect();
                    pairs.sort_by_key(|(p, _)| (p.midi(), p.step));
                    pairs.dedup_by_key(|(p, _)| p.midi());
                    if !pairs.is_empty() && pairs.iter().all(|(_, s)| s.map_or(false, |s| (s as usize) <= tn.len())) {
                        r.strings = pairs.iter().map(|(_, s)| s.unwrap()).collect();
                    }
                }
            }
        }
        if let Some(fx) = fx_maps.get(&si) {
            for (mi, raws) in raw.iter_mut().flat_map(|v| v.iter_mut().enumerate()) {
                for r in raws.iter_mut().filter(|r| !r.rest && r.guitar.is_default()) {
                    r.guitar = fx.get(&(mi, r.start)).copied().unwrap_or_default();
                }
            }
        }
        if let Some(techs) = tech_maps.get(&si) {
            for (mi, raws) in raw.iter_mut().flat_map(|v| v.iter_mut().enumerate()) {
                for r in raws.iter_mut().filter(|r| !r.rest && r.tech.is_none()) {
                    r.tech = techs.get(&(mi, r.start)).copied();
                }
            }
        }
        let mut measures = build_measures(&raw, max_measures.max(1), &lens);
        for (mi, frags) in measure_extras[si].iter().enumerate() {
            if let Some(me) = measures.get_mut(mi) {
                me.extras = frags.clone();
            }
        }
        for (mi, &(start, end)) in measure_repeats[si].iter().enumerate() {
            if let Some(me) = measures.get_mut(mi) {
                me.start_repeat = start;
                me.end_repeat = end;
            }
        }
        // Markers and jumps are written on the first staff only but apply to every part.
        for (mi, (marks, jump)) in measure_nav[0].iter().enumerate() {
            if let Some(me) = measures.get_mut(mi) {
                me.markers = marks.clone();
                me.jump = *jump;
            }
        }
        for (&mi, &kind) in &breaks {
            if let Some(me) = measures.get_mut(mi) {
                me.layout_break = Some(kind);
            }
        }
        for (&mi, frame) in &frames {
            if let Some(me) = measures.get_mut(mi) {
                me.frame = Some(frame.clone());
            }
        }
        for (&mi, text) in &rehearsals {
            if let Some(me) = measures.get_mut(mi) {
                me.rehearsal = Some(text.clone());
                me.rehearsal_adjust = rehearsal_adjusts.get(&mi).copied().unwrap_or_default();
            }
        }
        let mut part = Part::new(info.name.clone(), info.clef, info.program, measures);
        if let Some(&k0) = staff_keys[si].get(&0).filter(|&&k| k != score.fifths) {
            let mut prev = k0;
            let mut changes = Vec::new();
            for (&mi, &f) in staff_keys[si].iter().filter(|(&mi, _)| mi > 0) {
                if f != prev {
                    changes.push(KeyChange { measure: mi, fifths: f });
                    prev = f;
                }
            }
            part.key = Some(PartKey { fifths: k0, changes });
        }
        part.spanners = staff_spanners[si]
            .iter()
            .filter_map(|&(kind, vi, start, mut end, endings)| {
                // A hairpin that stops on a barline belongs to the measure it closes.
                if kind != SpannerKind::Slur && end.tick == 0 && end.measure > 0 {
                    end = SpPos { measure: end.measure - 1, tick: lens[end.measure - 1] };
                }
                let ok = vi < MAX_VOICES && start < end && end.measure < part.measures.len() && end.tick <= lens.get(end.measure).copied().unwrap_or(0);
                let adjust = line_adjusts.get(&(si, kind, vi, start.measure, start.tick)).copied().unwrap_or_default();
                ok.then_some(Spanner { kind, voice: vi as u8, start, end, endings, adjust, part_adjust: Default::default() })
            })
            .collect();
        part.volume = info.volume;
        [part.pan, part.reverb, part.chorus] = info.mix;
        part.percussion = info.percussion;
        if let (Some(ix), Some(sx)) = (&info.instrument_xml, &info.staff_xml) {
            part.ms = Some(MsOrigin {
                group: info.group,
                instrument_xml: ix.clone(),
                staff_xml: sx.clone(),
                name: info.name.clone(),
                program: info.program,
                clef: info.clef,
                percussion: info.percussion,
                transpose: info.transpose,
                tuning: info.tuning.clone(),
            });
        }
        part.transpose = info.transpose;
        part.instrument_changes = std::mem::take(&mut staff_changes[si]).into_values().collect();
        part.tab_only = tab_only && tuning.is_some();
        part.tuning = tuning;
        part.capo = capos[si];
        part.joined = pushed_group == Some(info.group);
        staff_of_part.push(si);
        pushed_group = Some(info.group);
        score.parts.push(part);
        if !score.parts[score.parts.len() - 1].percussion {
            let pi = score.parts.len() - 1;
            score.set_clef_marks(pi, std::mem::take(&mut staff_clefs[si]));
        }
    }
    score.unify_instruments();
    score.drop_lost_crosses();
    apply_brackets(&mut score, &staves, &staff_of_part);
    score.unify_repeats();

    // ---- warnings
    if irregular > 0 {
        warnings.push(format!("{irregular} compás(es) con una duración no admitida se ajustaron al compás completo."));
    }
    if dropped_voices > 0 {
        warnings.push("Se descartaron voces adicionales (máximo 4 por pentagrama).".into());
    }
    harmony_chords.sort_by_key(|c| (c.measure, c.tick));
    harmony_chords.dedup_by_key(|c| (c.measure, c.tick));
    score.chords = harmony_chords;
    diagrams.sort_by_key(|d| (d.measure, d.tick));
    diagrams.dedup_by_key(|d| (d.measure, d.tick));
    score.diagrams = diagrams;
    // the swing of the whole piece is in the style; texts change it from where they are
    if let Some(s) = style_text.as_deref().and_then(crate::swing::from_style) {
        swing_marks.entry((0, 0)).or_insert((s.unit, s.ratio));
    }
    score.swing = swing_marks.into_iter().filter(|&(at, (unit, _))| !(at == (0, 0) && unit == 0)).map(|((measure, tick), (unit, ratio))| crate::swing::Swing { measure, tick, unit, ratio }).collect();
    // written over a transposing staff, unless the file shows concert pitch
    if !score.concert_pitch {
        score.chords = score.chords.iter().map(|c| {
            let (semitones, steps) = score.chord_shift(0, c.measure);
            c.moved(semitones, steps)
        }).collect();
    }
    let (kept, lost) = ignored_features(score_el, preserve, &staves[0].id);
    if !kept.is_empty() {
        warnings.push(format!("Se conservan al guardar como MuseScore, aunque no se muestran aquí: {}.", kept.join(", ")));
    }
    if !lost.is_empty() {
        warnings.push(format!("Se perderán al guardar como MuseScore: {}.", lost.join(", ")));
    }
    warnings.insert(0, format!("Archivo de MuseScore versión {version}."));
    score.normalize_lyric_extends();
    Ok(ImportReport { score, warnings })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tpc_spelling() {
        let p = |midi, tpc| spell(midi, Some(tpc));
        assert_eq!(p(60, 14), Pitch { step: 0, alter: 0, octave: 4 }); // C4
        assert_eq!(p(78, 20), Pitch { step: 3, alter: 1, octave: 5 }); // F#5
        assert_eq!(p(70, 12), Pitch { step: 6, alter: -1, octave: 4 }); // Bb4
        assert_eq!(p(59, 7), Pitch { step: 0, alter: -1, octave: 4 }); // Cb4 sounds B3
        assert_eq!(p(61, 21), Pitch { step: 0, alter: 1, octave: 4 }); // C#4
        assert_eq!(spell(61, None), Pitch::from_midi(61, true));
    }

    fn mscx4(measures: &str) -> String {
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<museScore version="4.20"><Score>
<metaTag name="workTitle">Prueba</metaTag><metaTag name="composer">Yo</metaTag>
<Part><Staff id="1"><StaffType group="pitched"/></Staff><trackName>Violín</trackName>
<Instrument id="violin"><longName>Violín</longName><Channel><program value="40"/><controller ctrl="7" value="90"/></Channel></Instrument></Part>
<Staff id="1">{measures}</Staff></Score></museScore>"#
        )
    }

    #[test]
    fn reads_v4_notes_ties_voices_and_tuplets() {
        let m1 = r#"<Measure><voice>
<KeySig><concertKey>2</concertKey></KeySig><TimeSig><sigN>3</sigN><sigD>4</sigD></TimeSig>
<Tempo><tempo>1.5</tempo></Tempo>
<Clef><concertClefType>G</concertClefType></Clef>
<Chord><durationType>quarter</durationType><Note><Spanner type="Tie"><Tie/><next><location><fractions>1/4</fractions></location></next></Spanner><pitch>66</pitch><tpc>20</tpc></Note></Chord>
<Chord><durationType>quarter</durationType><Note><Spanner type="Tie"><prev><location><fractions>-1/4</fractions></location></prev></Spanner><pitch>66</pitch><tpc>20</tpc></Note></Chord>
<Chord><durationType>quarter</durationType><Note><pitch>71</pitch><tpc>19</tpc></Note><Note><pitch>62</pitch><tpc>16</tpc></Note></Chord>
</voice><voice><Rest><durationType>half</durationType></Rest><Chord><durationType>quarter</durationType><Note><pitch>55</pitch><tpc>15</tpc></Note></Chord></voice></Measure>"#;
        let m2 = r#"<Measure><voice>
<Tuplet><normalNotes>2</normalNotes><actualNotes>3</actualNotes><baseNote>eighth</baseNote></Tuplet>
<Chord><durationType>eighth</durationType><Note><pitch>67</pitch><tpc>15</tpc></Note></Chord>
<Chord><durationType>eighth</durationType><Note><pitch>69</pitch><tpc>17</tpc></Note></Chord>
<Chord><durationType>eighth</durationType><Note><pitch>71</pitch><tpc>19</tpc></Note></Chord>
<endTuplet/>
<Rest><durationType>half</durationType></Rest>
<Rest><durationType>quarter</durationType></Rest>
</voice></Measure>"#;
        let r = import_mscx(&mscx4(&format!("{m1}{m2}"))).unwrap();
        let s = &r.score;
        assert_eq!((s.title.as_str(), s.composer.as_str()), ("Prueba", "Yo"));
        assert_eq!((s.time, s.fifths, s.tempo), (TimeSig { num: 3, den: 4 }, 2, 90));
        let part = &s.parts[0];
        assert_eq!((part.name.as_str(), part.program, part.volume), ("Violín", 40, 90));
        assert_eq!(part.measures.len(), 2);
        // measure 1: tied F#4 pair, quarter chord B4 + D4
        let v1 = &part.measures[0].events;
        assert_eq!(v1[0].content, Content::note(vec![Pitch { step: 3, alter: 1, octave: 4 }], true));
        assert_eq!(v1[1].content, Content::note(vec![Pitch { step: 3, alter: 1, octave: 4 }], false));
        assert_eq!(v1[2].ticks, 480);
        assert!(matches!(&v1[2].content, Content::Note { pitches, .. } if pitches.len() == 2));
        // second voice: half rest then G3
        let v2 = part.measures[0].voice(1).unwrap();
        assert_eq!((v2[0].content.clone(), v2[0].ticks), (Content::Rest, 960));
        assert!(matches!(v2[1].content, Content::Note { .. }));
        // measure 2: eighth triplet
        let ev = &part.measures[1].events;
        assert!(ev[..3].iter().all(|e| e.ticks == 160 && e.notated_ticks() == 240 && e.tuplet.is_some()));
        // sounding: tied notes merge
        let snd = crate::io::sounds(s);
        assert!(snd.iter().any(|x| x.midi == 66 && x.ticks == 960));
    }

    #[test]
    fn reads_v2_layout_with_tuplet_ids_and_pickup() {
        let xml = r#"<?xml version="1.0"?><museScore version="2.06"><Score>
<Part><Staff id="1"><StaffType group="pitched"/></Staff><Staff id="2"><defaultClef>F</defaultClef></Staff><trackName>Piano</trackName>
<Instrument><longName>Piano</longName><Channel><program value="0"/></Channel></Instrument></Part>
<Staff id="1">
<Measure number="1" len="1/4"><TimeSig><sigN>4</sigN><sigD>4</sigD></TimeSig>
<Chord><durationType>quarter</durationType><Note><pitch>60</pitch><tpc>14</tpc></Note></Chord></Measure>
<Measure number="2">
<Tuplet id="1"><normalNotes>2</normalNotes><actualNotes>3</actualNotes><baseNote>eighth</baseNote></Tuplet>
<Chord><Tuplet>1</Tuplet><durationType>eighth</durationType><Note><Tie id="3"/><pitch>62</pitch><tpc>16</tpc></Note></Chord>
<Chord><Tuplet>1</Tuplet><durationType>eighth</durationType><Note><pitch>64</pitch><tpc>18</tpc></Note></Chord>
<Chord><Tuplet>1</Tuplet><durationType>eighth</durationType><Note><pitch>65</pitch><tpc>13</tpc></Note></Chord>
<Rest><durationType>half</durationType></Rest><Rest><durationType>quarter</durationType></Rest></Measure>
</Staff>
<Staff id="2"><Measure number="1" len="1/4"><Rest><durationType>quarter</durationType></Rest></Measure>
<Measure number="2"><Rest><durationType>measure</durationType><duration z="4" n="4"/></Rest></Measure></Staff>
</Score></museScore>"#;
        let r = import_mscx(xml).unwrap();
        let s = &r.score;
        assert_eq!(s.parts.len(), 2); // grand staff -> two staves
        assert_eq!(s.parts[1].clef, Clef::Bass);
        assert_eq!((s.parts[1].name.as_str(), s.parts[1].joined), ("Piano", true));
        // pick-up: the first measure keeps its own length of one beat
        assert_eq!(s.measure_lengths, vec![MeasureLength { measure: 0, ticks: 480 }]);
        let m0 = &s.parts[0].measures[0].events;
        assert_eq!((m0.len(), m0[0].start, m0[0].ticks), (1, 0, 480));
        assert!(matches!(m0[0].content, Content::Note { .. }));
        let m1 = &s.parts[0].measures[1].events;
        assert!(m1[..3].iter().all(|e| e.tuplet.map(|t| t.start) == Some(0) && e.ticks == 160));
        assert!(matches!(m1[0].content, Content::Note { tie: true, .. }));
    }

    #[test]
    fn reads_mscz_archive_with_several_rootfiles() {
        use std::io::Write;
        let mut buf = Vec::new();
        {
            let mut z = zip::ZipWriter::new(std::io::Cursor::new(&mut buf));
            let o = zip::write::SimpleFileOptions::default();
            z.start_file("META-INF/container.xml", o).unwrap();
            z.write_all(br#"<container><rootfiles><rootfile full-path="score_style.mss"/><rootfile full-path="Mi obra.mscx"/><rootfile full-path="Thumbnails/thumbnail.png"/></rootfiles></container>"#).unwrap();
            z.start_file("score_style.mss", o).unwrap();
            z.write_all(b"<museScore version=\"4.00\"><Style/></museScore>").unwrap();
            z.start_file("Mi obra.mscx", o).unwrap();
            z.write_all(mscx4(r#"<Measure><voice><Chord><durationType>whole</durationType><Note><pitch>60</pitch><tpc>14</tpc></Note></Chord></voice></Measure>"#).as_bytes()).unwrap();
            z.finish().unwrap();
        }
        let r = import_mscz(&buf).unwrap();
        assert_eq!(r.score.title, "Prueba");
        // a bare .mscx (not zipped) works too, and v4 `defaultConcertClef` is honoured
        let bare = mscx4("<Measure><voice><Rest><durationType>measure</durationType><duration>4/4</duration></Rest></voice></Measure>").replace("<StaffType group=\"pitched\"/>", "<StaffType group=\"pitched\"/><defaultConcertClef>F8vb</defaultConcertClef>");
        assert_eq!(import_mscz(bare.as_bytes()).unwrap().score.parts[0].clef, Clef::Bass);
    }

    #[test]
    fn reads_time_signature_changes() {
        let m = |ts: &str, dur: &str| format!("<Measure><voice>{ts}<Rest><durationType>measure</durationType><duration>{dur}</duration></Rest></voice></Measure>");
        let sig = |n, d| format!("<TimeSig><sigN>{n}</sigN><sigD>{d}</sigD></TimeSig>");
        let xml = mscx4(&format!("{}{}{}{}", m(&sig(4, 4), "4/4"), m("", "4/4"), m(&sig(3, 4), "3/4"), m(&sig(3, 4), "3/4")));
        let r = import_mscx(&xml).unwrap();
        let s = &r.score;
        assert_eq!(s.time, TimeSig { num: 4, den: 4 });
        assert_eq!(s.time_changes, vec![TimeChange { measure: 2, time: TimeSig { num: 3, den: 4 } }]); // repeat at 3 dropped
        assert_eq!(s.measure_len(3), 1440);
        assert!(s.parts[0].measures.iter().enumerate().all(|(i, me)| me.events.iter().map(|e| e.ticks).sum::<u32>() == s.measure_len(i)));
        assert!(!r.warnings.iter().any(|w| w.contains("compás")), "{:?}", r.warnings);
    }

    #[test]
    fn plain_lyrics_are_imported_into_the_model() {
        let m = r#"<Measure><voice><Chord><durationType>half</durationType><Lyrics><syllabic>begin</syllabic><text>la</text></Lyrics><Lyrics><no>1</no><text>do</text></Lyrics><Note><pitch>60</pitch></Note></Chord><Chord><durationType>half</durationType><Lyrics><syllabic>end</syllabic><text>la</text></Lyrics><Note><pitch>62</pitch></Note></Chord></voice></Measure>"#;
        let r = import_mscx(&mscx4(m)).unwrap();
        let ev = &r.score.parts[0].measures[0].events;
        assert_eq!(ev[0].lyrics, vec![Lyric { verse: 0, text: "la".into(), syllabic: Syllabic::Begin, extend_to: None }, Lyric { verse: 1, text: "do".into(), syllabic: Syllabic::Single, extend_to: None }]);
        assert_eq!(ev[1].lyrics[0].syllabic, Syllabic::End);
        assert!(ev.iter().all(|e| e.extras.is_empty()) && !r.warnings.join(" ").contains("letra"), "{:?}", r.warnings);
    }

    #[test]
    fn melisma_lengths_from_musescore_are_imported() {
        // MuseScore 4.7 writes <eid> and the line length as a fraction of a whole note
        let q = |l: &str| format!("<Chord><durationType>quarter</durationType>{l}<Note><pitch>60</pitch></Note></Chord>");
        let m = format!(
            "<Measure><voice>{}{}{}{}</voice></Measure><Measure><voice>{}</voice></Measure>",
            q("<Lyrics><ticks_f>2/4</ticks_f><eid>abc</eid><text>la</text></Lyrics>"),
            q(""),
            q(""),
            q("<Lyrics><ticks>960</ticks><text>si</text></Lyrics>"),
            q("")
        );
        let r = import_mscx(&mscx4(&m)).unwrap();
        let ms = &r.score.parts[0].measures;
        assert_eq!(ms[0].events[0].lyrics[0].extend_to, Some(SpPos { measure: 0, tick: 1440 }));
        // the second line starts at the last beat: 480 of its note + 960 more reach beat 3 of the next measure
        assert_eq!(ms[0].events[3].lyrics[0].extend_to, Some(SpPos { measure: 1, tick: 960 }));
        assert!(ms[0].events[0].extras.is_empty() && !r.warnings.join(" ").contains("letra"), "{:?}", r.warnings);
    }

    #[test]
    fn warns_about_unsupported_content_and_rejects_garbage() {
        let m = r#"<Measure><voice><Dynamic><subtype>p</subtype></Dynamic><Chord><durationType>whole</durationType><Lyrics><offset x="1" y="2"/><text>la</text></Lyrics><Note><pitch>60</pitch></Note></Chord></voice></Measure>"#;
        let r = import_mscx(&mscx4(m)).unwrap();
        let w = r.warnings.join(" ");
        assert!(w.contains("letra") && !w.contains("dinámicas"), "{w}");
        assert_eq!(r.score.parts[0].measures[0].events[0].dynamic, Some(Dynamic::P));
        assert!(import_mscx("hola").is_err());
        assert!(import_mscx("<otra/>").is_err());
        assert!(import_mscz(b"PK nope").is_err());
    }
}
