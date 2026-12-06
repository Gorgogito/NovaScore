//! Parts in MuseScore files. `Excerpts/<n>_<name>/` holds a copy of the staves of one instrument, with its own style,
//! whose elements point (`<linkedTo>`) to the `<eid>` of the same element in the full score.
//!
//! NovaScore keeps the music once, so a copy is made when writing (the score as the part reads it, linked element by
//! element) and, when reading, only what the copy has of its own is taken: page, name, breaks, multimeasure rests and
//! how its elements are drawn.

use std::collections::HashMap;
use std::ops::Range;

use roxmltree::{Document, Node};

use crate::page::{set_style_values, style_value, PageSetup, PartLayout};
use crate::{Score, Spanner, SpannerKind};

/// One part ready to go into the file.
pub(crate) struct Written {
    /// Name of its folder and of its files.
    pub stem: String,
    pub mscx: String,
    pub style: String,
}

/// Whether the instrument on `staves` has something of its own to save.
fn has_part(score: &Score, staves: &Range<usize>) -> bool {
    score.parts[staves.start].excerpt.is_some()
        || score.parts[staves.clone()].iter().any(|p| {
            p.spanners.iter().any(|s| !s.part_adjust.is_default())
                || p.measures.iter().any(|m| {
                    m.part_break.is_some() || !m.part_rehearsal_adjust.is_default() || m.events.iter().chain(m.voices.iter().flatten()).any(|e| !e.part_adjust.is_empty())
                })
        })
}

fn instruments(score: &Score) -> Vec<Range<usize>> {
    let mut out: Vec<Range<usize>> = Vec::new();
    for (i, p) in score.parts.iter().enumerate() {
        match out.last_mut() {
            Some(r) if p.joined => r.end = i + 1,
            _ => out.push(i..i + 1),
        }
    }
    out
}

fn name_of(score: &Score, head: usize) -> String {
    let p = &score.parts[head];
    p.excerpt.as_ref().and_then(|x| x.name.clone()).unwrap_or_else(|| p.name.clone())
}

/// The staves of one instrument as its part reads them (the same changes as `partView` in the interface).
fn part_score(score: &Score, staves: &Range<usize>) -> Score {
    let head = &score.parts[staves.start];
    let mut s = score.clone();
    s.parts = score.parts[staves.clone()].to_vec();
    // endings and system texts are for everybody, wherever they were written
    for (i, p) in score.parts.iter().enumerate() {
        if staves.contains(&i) {
            continue;
        }
        s.parts[0].spanners.extend(p.spanners.iter().filter(|x| x.kind == SpannerKind::Volta).copied());
        for (k, m) in p.measures.iter().enumerate() {
            for from in m.events.iter().chain(m.voices.iter().flatten()).filter(|e| e.system_text.is_some()) {
                let to = s.parts[0].measures.get_mut(k).and_then(|m| m.events.iter_mut().filter(|e| e.start <= from.start).last());
                if let Some(to) = to.filter(|e| e.system_text.is_none()) {
                    to.system_text = from.system_text.clone();
                }
            }
        }
    }
    for (n, p) in s.parts.iter_mut().enumerate() {
        (p.group, p.in_group) = (None, false);
        p.joined = n > 0;
        for sp in &mut p.spanners {
            sp.adjust = sp.part_adjust;
        }
        for (k, m) in p.measures.iter_mut().enumerate() {
            m.layout_break = head.measures.get(k).and_then(|h| h.part_break);
            m.rehearsal_adjust = head.measures.get(k).map(|h| h.part_rehearsal_adjust).unwrap_or_default();
            m.extras.retain(|x| !x.starts_with("<LayoutBreak"));
            for e in m.events.iter_mut().chain(m.voices.iter_mut().flatten()) {
                e.adjust = e.part_adjust.clone();
            }
        }
    }
    (s.concert_pitch, s.hide_empty) = (false, false);
    s.page = head.excerpt.as_ref().and_then(|x| x.page).or(score.page);
    s
}

// ------------------------------------------------------------------ linking

/// Elements that MuseScore keeps one of in the score and one in each part, linked.
const LINKED: [&str; 34] = [
    "VBox", "Text", "Clef", "TimeSig", "KeySig", "Tempo", "Chord", "Note", "Rest", "BarLine", "Dynamic", "StaffText", "SystemText", "RehearsalMark", "Harmony", "HairPin", "Slur", "Tie", "Ottava", "Pedal", "Trill",
    "Volta", "GradualTempoChange", "Glissando", "Tuplet", "Articulation", "Fermata", "Lyrics", "Marker", "Jump", "Arpeggio", "Breath", "Expression", "InstrumentChange",
];
/// Elements that have an identity of their own but are not linked.
const OWN: [&str; 2] = ["Measure", "LayoutBreak"];
/// What belongs to the whole score is written once, on its first staff.
const EVERYBODY: [&str; 9] = ["Tempo", "Marker", "Jump", "Harmony", "RehearsalMark", "SystemText", "Volta", "VBox", "Text"];

fn eid(n: u64) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    // least significant digit first, as MuseScore reads them: any other order overflows and repeats
    let half = |v: u64| (0..11).map(|i| ABC[((v >> (6 * i)) & 63) as usize] as char).collect::<String>();
    format!("{}_{}", half(n), half(0x4E6F_7661))
}

/// Where something goes right after the opening tag of `n` (`None` for an element without content).
fn inside(xml: &str, n: Node) -> Option<usize> {
    let tag = &xml[n.range()];
    let end = tag.find('>')?;
    (!tag[..end].ends_with('/')).then(|| n.range().start + end + 1)
}

/// The elements of a written score that carry an identity: where each one is, in terms that are the same in a copy.
fn elements<'a, 'i>(score: Node<'a, 'i>) -> Vec<(usize, String, String, Node<'a, 'i>)> {
    fn walk<'a, 'i>(n: Node<'a, 'i>, staff: usize, at: &str, path: &str, out: &mut Vec<(usize, String, String, Node<'a, 'i>)>) {
        let mut seen: HashMap<String, usize> = HashMap::new();
        for c in n.children().filter(Node::is_element) {
            let tag = c.tag_name().name();
            // lines are told apart by their kind
            let name = match c.attribute("type") {
                Some(kind) if tag == "Spanner" => format!("{tag}:{kind}"),
                _ => tag.to_string(),
            };
            let k = seen.entry(name.clone()).or_default();
            let here = format!("{path}/{name}#{k}");
            *k += 1;
            if LINKED.contains(&tag) || OWN.contains(&tag) {
                out.push((staff, at.to_string(), here.clone(), c));
            }
            walk(c, staff, at, &here, out);
        }
    }
    let mut out = Vec::new();
    for (staff, st) in score.children().filter(|c| c.has_tag_name("Staff")).enumerate() {
        let (mut measure, mut boxes) = (0usize, 0usize);
        for c in st.children().filter(Node::is_element) {
            let at = if c.has_tag_name("Measure") {
                measure += 1;
                format!("m{measure}")
            } else {
                boxes += 1;
                format!("b{boxes}")
            };
            if LINKED.contains(&c.tag_name().name()) || OWN.contains(&c.tag_name().name()) {
                out.push((staff, at.clone(), String::new(), c));
            }
            walk(c, staff, &at, "", &mut out);
        }
    }
    out
}

/// The staves listed in the `<Part>` elements, in the order of the score.
fn part_staves<'a, 'i>(score: Node<'a, 'i>) -> Vec<Node<'a, 'i>> {
    score.children().filter(|c| c.has_tag_name("Part")).flat_map(|p| p.children().filter(|c| c.has_tag_name("Staff"))).collect()
}

fn own_eid(n: Node) -> Option<String> {
    n.children().find(|c| c.has_tag_name("eid")).and_then(|c| c.text()).map(str::to_string)
}

/// Replace and insert pieces of a text, given in any order.
fn apply(xml: &str, mut edits: Vec<(Range<usize>, String)>) -> String {
    edits.sort_by_key(|e| (e.0.start, e.0.end));
    let mut out = String::with_capacity(xml.len() + edits.iter().map(|e| e.1.len()).sum::<usize>());
    let mut at = 0;
    for (range, text) in edits {
        if range.start < at {
            continue;
        }
        out.push_str(&xml[at..range.start]);
        out.push_str(&text);
        at = range.end;
    }
    out.push_str(&xml[at..]);
    out
}

struct Main {
    xml: String,
    /// (staff, measure or box, path) → identity.
    ids: HashMap<(usize, String, String), String>,
    /// Identity of each staff in the part list.
    staves: Vec<String>,
    /// Instrument of the file (`<Part>`) each staff belongs to, and its number.
    parts: Vec<(usize, String)>,
}

/// Give every element of the full score an identity.
fn identify(xml: String, next: &mut u64) -> Option<Main> {
    let doc = Document::parse(&xml).ok()?;
    let score = doc.root_element().children().find(|c| c.has_tag_name("Score"))?;
    let mut edits = Vec::new();
    let mut give = |n: Node, edits: &mut Vec<(Range<usize>, String)>| -> Option<String> {
        if let Some(have) = own_eid(n) {
            return Some(have);
        }
        let at = inside(&xml, n)?;
        *next += 1;
        let id = eid(*next);
        edits.push((at..at, format!("<eid>{id}</eid>")));
        Some(id)
    };
    let mut ids = HashMap::new();
    for (staff, at, path, n) in elements(score) {
        if let Some(id) = give(n, &mut edits) {
            ids.insert((staff, at, path), id);
        }
    }
    let staves = part_staves(score).into_iter().map(|n| give(n, &mut edits).unwrap_or_default()).collect();
    let mut parts = Vec::new();
    for (k, p) in score.children().filter(|c| c.has_tag_name("Part")).enumerate() {
        let number = p.attribute("id").map_or_else(|| (k + 1).to_string(), str::to_string);
        parts.extend(p.children().filter(|c| c.has_tag_name("Staff")).map(|_| (k, number.clone())));
    }
    drop(doc);
    Some(Main { xml: apply(&xml, edits), ids, staves, parts })
}

/// Each tablature staff of a written score with the standard staff of its instrument, the one above it.
fn tab_pairs(score: Node) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut at = 0;
    for p in score.children().filter(|c| c.has_tag_name("Part")) {
        let mut standard = None;
        for st in p.children().filter(|c| c.has_tag_name("Staff")) {
            let tab = st.children().any(|c| c.has_tag_name("StaffType") && c.attribute("group") == Some("tablature"));
            match standard.filter(|_| tab) {
                Some(above) => out.push((above, at)),
                None if !tab => standard = Some(at),
                None => {}
            }
            at += 1;
        }
    }
    out
}

/// Link every tablature staff to the standard staff above it, as MuseScore does with its own: the two show the same
/// notes, so they are played once and editing one edits the other. Elements that only one of them has stay unlinked.
fn link_tabs(main: &mut Main) {
    let Ok(doc) = Document::parse(&main.xml) else { return };
    let Some(score) = doc.root_element().children().find(|c| c.has_tag_name("Score")) else { return };
    let all = elements(score);
    let by_place: HashMap<(usize, &str, &str), Node> = all.iter().map(|(staff, at, path, n)| ((*staff, at.as_str(), path.as_str()), *n)).collect();
    let staves = part_staves(score);
    let mut edits: Vec<(Range<usize>, String)> = Vec::new();
    let link = |from: Node, to: Node, edits: &mut Vec<(Range<usize>, String)>| {
        let eid_of = |n: Node| n.children().find(|c| c.has_tag_name("eid")).map(|c| c.range().end);
        if let (Some(at), Some(id)) = (eid_of(from), own_eid(to)) {
            edits.push((at..at, format!("<linkedTo>{id}</linkedTo>")));
        }
    };
    // two texts at the same place need not be the same one (a bend is written on the tablature only)
    let words = |n: Node| n.children().find(|c| c.has_tag_name("text")).and_then(|c| c.text()).map(str::to_string);
    for (standard, tab) in tab_pairs(score) {
        if let (Some(&a), Some(&b)) = (staves.get(standard), staves.get(tab)) {
            link(b, a, &mut edits);
        }
        for (_, at, path, n) in all.iter().filter(|x| x.0 == tab) {
            let tag = n.tag_name().name();
            // slides are written as glissandos of the tablature; the standard staff has its own
            if OWN.contains(&tag) || tag == "Glissando" {
                continue;
            }
            if let Some(&to) = by_place.get(&(standard, at.as_str(), path.as_str())) {
                if words(*n) == words(to) {
                    link(*n, to, &mut edits);
                }
            }
        }
    }
    drop(by_place);
    drop(all);
    drop(staves);
    drop(doc);
    main.xml = apply(&main.xml, edits);
}

/// A written score with its tablature staves linked; one without tablature is returned as it was.
pub(crate) fn linked_tabs(xml: String) -> String {
    if !xml.contains("group=\"tablature\"") {
        return xml;
    }
    match identify(xml.clone(), &mut 0) {
        Some(mut main) => {
            link_tabs(&mut main);
            main.xml
        }
        None => xml,
    }
}

/// Link the copy of the instrument that starts on staff `base` of the written score.
fn link(copy: &str, base: usize, name: &str, main: &Main, next: &mut u64) -> Option<String> {
    let doc = Document::parse(copy).ok()?;
    let score = doc.root_element().children().find(|c| c.has_tag_name("Score"))?;
    let mut edits: Vec<(Range<usize>, String)> = Vec::new();
    let mut give = |n: Node, to: Option<&String>, edits: &mut Vec<(Range<usize>, String)>| {
        for old in n.children().filter(|c| c.has_tag_name("eid") || c.has_tag_name("linkedTo")) {
            edits.push((old.range(), String::new()));
        }
        let Some(at) = inside(copy, n) else { return };
        *next += 1;
        let linked = to.map_or_else(String::new, |t| format!("<linkedTo>{t}</linkedTo>"));
        edits.push((at..at, format!("<eid>{}</eid>{linked}", eid(*next))));
    };
    for (staff, at, path, n) in elements(score) {
        let tag = n.tag_name().name();
        let to = (!OWN.contains(&tag))
            .then(|| main.ids.get(&(base + staff, at.clone(), path.clone())).or_else(|| EVERYBODY.contains(&tag).then(|| main.ids.get(&(0, at.clone(), path.clone()))).flatten()))
            .flatten();
        give(n, to, &mut edits);
    }
    for (k, n) in part_staves(score).into_iter().enumerate() {
        give(n, main.staves.get(base + k), &mut edits);
    }
    // the instrument keeps the number it has in the score
    let number = &main.parts.get(base)?.1;
    for p in score.children().filter(|c| c.has_tag_name("Part")) {
        if let Some(a) = p.attributes().find(|a| a.name() == "id") {
            edits.push((a.range(), format!("id=\"{number}\"")));
        }
    }
    let at = inside(copy, score)?;
    *next += 1;
    edits.push((at..at, format!("\n    <eid>{}</eid>\n    <name>{name}</name>\n    <initialPartId>{number}</initialPartId>\n    <metaTag name=\"partName\">{name}</metaTag>", eid(*next))));
    // the name of the part, under the title
    let first_box = score.children().find(|c| c.has_tag_name("Staff")).and_then(|st| st.children().find(|c| c.has_tag_name("VBox")));
    if let Some(close) = first_box.and_then(|b| copy[b.range()].rfind("</VBox>").map(|i| b.range().start + i)) {
        *next += 1;
        edits.push((close..close, format!("<Text><eid>{}</eid><style>instrument_excerpt</style><text>{name}</text></Text>\n        ", eid(*next))));
    }
    drop(doc);
    Some(apply(copy, edits))
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// The parts to put in the file and the full score they are linked to. `write` makes the `.mscx` text of a score.
pub(crate) fn write(score: &Score, write: impl Fn(&Score) -> String) -> (String, Vec<Written>) {
    let main = write(score);
    let ranges = instruments(score);
    let chosen: Vec<usize> = (0..ranges.len()).filter(|&k| ranges.len() > 1 && has_part(score, &ranges[k])).collect();
    if chosen.is_empty() {
        return (linked_tabs(main), Vec::new());
    }
    let mut next = 0u64;
    let Some(mut main) = identify(main.clone(), &mut next) else { return (main, Vec::new()) };
    link_tabs(&mut main);
    let mut out = Vec::new();
    for (n, &k) in chosen.iter().enumerate() {
        let staves = &ranges[k];
        let head = staves.start;
        let copy = part_score(score, staves);
        // the file may hold more staves than the score (tablature), so the instrument is found by its place
        let Some(base) = main.parts.iter().position(|p| p.0 == k) else { continue };
        let name = name_of(score, head);
        let Some(mscx) = link(&write(&copy), base, &esc(&name), &main, &mut next) else { continue };
        let own = score.parts[head].excerpt.clone().unwrap_or_default();
        let style = own.style.clone().or_else(|| copy.style_xml());
        let style = copy.page.unwrap_or(PageSetup::A4).apply_to_style(style.as_deref());
        let style = set_style_values(Some(&style), &[("createMultiMeasureRests", u8::from(!own.no_multi_rests).to_string()), ("concertPitch", "0".into()), ("hideEmptyStaves", "0".into())]);
        let stem: String = name.chars().map(|c| if c.is_alphanumeric() || matches!(c, ' ' | '-') { c } else { '_' }).collect();
        out.push(Written { stem: format!("{n}_{}", stem.trim()), mscx, style });
    }
    (main.xml, out)
}

// ------------------------------------------------------------------ reading

/// A score without the extra measures MuseScore writes to stand for a run of rests.
pub(crate) fn without_multi_rests(xml: &str) -> std::borrow::Cow<'_, str> {
    if !xml.contains("<multiMeasureRest>") {
        return xml.into();
    }
    let Ok(doc) = Document::parse(xml) else { return xml.into() };
    let edits = doc
        .descendants()
        .filter(|n| n.has_tag_name("Measure") && n.children().any(|c| c.has_tag_name("multiMeasureRest")))
        .map(|n| (n.range(), String::new()))
        .collect();
    apply(xml, edits).into()
}

/// The instrument of the score a part is the copy of: the one its staves are linked to.
fn instrument_of(part: &str, main: &str, count: usize) -> Option<usize> {
    let (a, b) = (Document::parse(part).ok()?, Document::parse(main).ok()?);
    let score = |d: &Document| d.root_element().children().find(|c| c.has_tag_name("Score")).map(|n| n.id());
    let a_score = a.get_node(score(&a)?)?;
    let b_score = b.get_node(score(&b)?)?;
    // a part with several instruments has no place here
    if a_score.children().filter(|c| c.has_tag_name("Part")).count() != 1 {
        return None;
    }
    let linked: Vec<&str> = part_staves(a_score).iter().filter_map(|s| s.children().find(|c| c.has_tag_name("linkedTo")).and_then(|c| c.text())).collect();
    let by_link = b_score
        .children()
        .filter(|c| c.has_tag_name("Part"))
        .position(|p| p.children().filter(|c| c.has_tag_name("Staff")).filter_map(own_eid).any(|id| linked.contains(&id.as_str())));
    by_link
        .or_else(|| {
            let number = a_score.children().find(|c| c.has_tag_name("initialPartId"))?.text()?;
            b_score.children().filter(|c| c.has_tag_name("Part")).position(|p| p.attribute("id") == Some(number))
        })
        .filter(|&k| k < count)
}

fn name_in(part: &str) -> Option<String> {
    let doc = Document::parse(part).ok()?;
    let score = doc.root_element().children().find(|c| c.has_tag_name("Score"))?;
    score.children().find(|c| c.has_tag_name("name")).and_then(|c| c.text()).map(|t| t.trim().to_string()).filter(|t| !t.is_empty())
}

/// Take what a part, already read as a score of its own, has that differs.
fn take(score: &mut Score, staves: Range<usize>, copy: &Score) -> bool {
    if copy.parts.len() < staves.len() || copy.parts[0].measures.len() != score.parts[staves.start].measures.len() {
        return false;
    }
    for (k, i) in staves.clone().enumerate() {
        let from = &copy.parts[k];
        for (m, to) in score.parts[i].measures.iter_mut().enumerate() {
            let Some(src) = from.measures.get(m) else { continue };
            to.part_break = copy.parts[0].measures.get(m).and_then(|x| x.layout_break);
            to.part_rehearsal_adjust = copy.parts[0].measures.get(m).map(|x| x.rehearsal_adjust).unwrap_or_default();
            let voices = std::iter::once((&mut to.events, Some(&src.events))).chain(to.voices.iter_mut().enumerate().map(|(v, list)| (list, src.voices.get(v))));
            for (list, other) in voices {
                for e in list.iter_mut() {
                    e.part_adjust = other.and_then(|o| o.iter().find(|x| x.start == e.start)).map(|x| x.adjust.clone()).unwrap_or_default();
                }
            }
        }
        take_lines(&mut score.parts[i].spanners, &from.spanners);
    }
    // an ending lives on whichever staff of the score holds it
    let endings: Vec<Spanner> = copy.parts[0].spanners.iter().filter(|s| s.kind == SpannerKind::Volta && !s.adjust.is_default()).copied().collect();
    for p in &mut score.parts {
        take_lines(&mut p.spanners, &endings);
    }
    true
}

fn take_lines(to: &mut [Spanner], from: &[Spanner]) {
    for sp in to {
        if let Some(other) = from.iter().find(|x| x.same_line(sp)) {
            sp.part_adjust = other.adjust;
        }
    }
}

/// Bring in the parts of a file (`(mscx, style)` each). Returns how many could not be kept.
pub(crate) fn read(score: &mut Score, main: &str, parts: &[(String, Option<String>)], read: impl Fn(&str, Option<String>) -> Option<Score>) -> usize {
    let ranges = instruments(score);
    let mut done = vec![false; ranges.len()];
    let mut lost = 0;
    for (text, style) in parts {
        let text = without_multi_rests(text);
        let found = instrument_of(&text, main, ranges.len()).filter(|&k| !done[k]);
        let (Some(k), Some(copy)) = (found, read(&text, style.clone())) else {
            lost += 1;
            continue;
        };
        let staves = ranges[k].clone();
        let head = staves.start;
        if !take(score, staves, &copy) {
            lost += 1;
            continue;
        }
        done[k] = true;
        let effective = |p: Option<PageSetup>| p.unwrap_or(PageSetup::A4);
        // the file keeps the page in inches, and MuseScore rounds its own A4 to 8.27 × 11.69: under a tenth of a millimetre is the same page
        let same = |a: PageSetup, b: PageSetup| [(a.width, b.width), (a.height, b.height), (a.left, b.left), (a.right, b.right), (a.top, b.top), (a.bottom, b.bottom), (a.space, b.space)].iter().all(|(x, y)| x.abs_diff(*y) <= 10);
        let page = style.as_deref().and_then(PageSetup::from_style).filter(|&p| !same(p, effective(score.page)));
        let name = name_in(&text).filter(|n| *n != score.parts[head].name);
        let no_multi_rests = style.as_deref().and_then(|s| style_value(s, "createMultiMeasureRests")) != Some("1");
        score.parts[head].excerpt = Some(PartLayout { name, page, no_multi_rests, kept: true, style: style.clone() });
    }
    lost
}

#[cfg(test)]
mod tests {
    use std::io::Read;

    use crate::adjust::{ColorChoice, Item, Patch, Target};
    use crate::page::{LayoutBreak, PageSetup, PartLayout};
    use crate::selection::EventRef;
    use crate::{mscx, mscx_write, Dynamic, Pitch, Score, SpPos, Spanner, SpannerKind, TimeSig};

    fn files(bytes: &[u8]) -> Vec<(String, String)> {
        let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
        (0..z.len())
            .map(|i| {
                let mut f = z.by_index(i).unwrap();
                let mut text = String::new();
                f.read_to_string(&mut text).unwrap();
                (f.name().unwrap().into_owned(), text)
            })
            .collect()
    }

    #[test]
    fn parts_go_to_the_file_linked_and_come_back() {
        let mut s = Score::new("t", TimeSig { num: 4, den: 4 }, 0, 6);
        s.add_part("Oboe", crate::Clef::Treble, 68, false);
        for part in 0..2 {
            s.put_note(part, 0, 0, 0, 480, vec![Pitch { step: 0, alter: 0, octave: 5 }]).unwrap();
            s.put_note(part, 0, 1, 0, 960, vec![Pitch { step: 2, alter: 0, octave: 5 }]).unwrap();
        }
        // a score without parts of its own is written as before
        assert!(!files(&mscx_write::export_mscz(&s, "t").unwrap()).iter().any(|f| f.0.starts_with("Excerpts/")));

        s.set_dynamic(1, 0, 1, 0, Some(Dynamic::F)).unwrap();
        let line = Spanner { kind: SpannerKind::Crescendo, voice: 0, start: SpPos { measure: 0, tick: 0 }, end: SpPos { measure: 1, tick: 960 }, endings: 0, adjust: Default::default(), part_adjust: Default::default() };
        s.add_spanner(1, line).unwrap();
        s.set_rehearsal(2, "A").unwrap();
        let at = EventRef { part: 1, voice: 0, measure: 1, start: 0 };
        let red = Patch { y: Some(25), color: Some(ColorChoice::Rgb([200, 0, 0])), ..Default::default() };
        s.set_adjust_in(Some(1), &[Item::Event { at, of: Target::Dynamic }], red).unwrap();
        s.set_adjust_in(Some(1), &[Item::Spanner { part: 1, kind: line.kind, voice: 0, start: line.start, end: line.end }], Patch { y: Some(10), ..Default::default() }).unwrap();
        s.toggle_part_break(1, 2, LayoutBreak::System).unwrap();
        s.set_part_layout(1, PartLayout { name: Some("Oboe I".into()), page: Some(PageSetup { space: 220, ..PageSetup::A4 }), ..Default::default() }).unwrap();

        let bytes = mscx_write::export_mscz(&s, "t").unwrap();
        let all = files(&bytes);
        let get = |suffix: &str| all.iter().find(|f| f.0.ends_with(suffix)).unwrap().1.clone();
        let (main, part) = (get("t.mscx"), get("Oboe I.mscx"));
        assert!(get("container.xml").contains("Excerpts/0_Oboe I/0_Oboe I.mscx"));
        assert!(get("Oboe I.mss").contains("<createMultiMeasureRests>1<"));
        // every link of the part leads to an element of the score, and every note, rest and mark is linked
        let doc = roxmltree::Document::parse(&main).unwrap();
        let ids: std::collections::HashSet<&str> = doc.descendants().filter(|n| n.has_tag_name("eid")).filter_map(|n| n.text()).collect();
        let copy = roxmltree::Document::parse(&part).unwrap();
        let links: Vec<&str> = copy.descendants().filter(|n| n.has_tag_name("linkedTo")).filter_map(|n| n.text()).collect();
        assert!(links.iter().all(|l| ids.contains(l)));
        let linked = |n: &roxmltree::Node| n.children().any(|c| c.has_tag_name("linkedTo"));
        for tag in ["Chord", "Note", "Rest", "Dynamic", "HairPin", "RehearsalMark"] {
            let found: Vec<_> = copy.descendants().filter(|n| n.has_tag_name(tag)).collect();
            assert!(!found.is_empty() && found.iter().all(linked), "{tag}");
        }

        let r = mscx::import_mscz(&bytes).unwrap();
        assert!(!r.warnings.iter().any(|w| w.contains("parte(s)")), "{:?}", r.warnings);
        let back = r.score;
        let x = back.parts[1].excerpt.clone().unwrap();
        assert_eq!((x.name.as_deref(), x.page.map(|p| p.space), x.no_multi_rests, x.kept), (Some("Oboe I"), Some(220), false, true));
        assert!(back.parts[0].excerpt.is_none());
        assert_eq!(back.parts[1].measures[2].part_break, Some(LayoutBreak::System));
        assert!(back.parts[1].measures[2].layout_break.is_none() && back.page.is_none_or(|p| p.space != 220));
        let e = back.event(at).unwrap();
        assert_eq!(e.part_adjust, s.event(at).unwrap().part_adjust);
        assert!(e.adjust.is_empty());
        assert_eq!((back.parts[1].spanners[0].part_adjust.y, back.parts[1].spanners[0].adjust.y), (10, 0));
        // a part without a page of its own comes back without one
        let mut plain = s.clone();
        plain.set_part_layout(0, PartLayout { kept: true, ..Default::default() }).unwrap();
        assert_eq!(mscx::import_mscz(&mscx_write::export_mscz(&plain, "t").unwrap()).unwrap().score.parts[0].excerpt.as_ref().unwrap().page, None);
        // and once more, with the parts the file had
        assert!(files(&mscx_write::export_mscz(&back, "t").unwrap()).iter().any(|f| f.0.ends_with("Oboe I.mscx")));
    }

    #[test]
    fn measures_that_stand_for_a_run_of_rests_are_not_measures() {
        let xml = r#"<museScore><Score><Staff id="1"><Measure len="8/4"><multiMeasureRest>2</multiMeasureRest></Measure><Measure/><Measure/></Staff></Score></museScore>"#;
        assert_eq!(super::without_multi_rests(xml).matches("<Measure").count(), 2);
    }
}
