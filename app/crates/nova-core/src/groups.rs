//! Families of instruments, joined by a bracket or brace at the start of each system, and the order of instruments.
//! A group is marked on its staves, like `Part.joined`: the first one has `Part.group` and the rest `Part.in_group`,
//! so removing or moving instruments cannot leave it pointing at the wrong staves. Groups are not nested.

use std::ops::Range;

use serde::{Deserialize, Serialize};

use crate::{Clef, EditError, Part, Score, SpannerKind, TimeSig, Transpose};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GroupKind {
    /// The thick bracket of an orchestral family.
    Bracket,
    Brace,
    /// A thin square bracket.
    Square,
}

impl GroupKind {
    /// `type` of a MuseScore `<bracket>`.
    pub(crate) fn mscx(self) -> u8 {
        match self {
            GroupKind::Bracket => 0,
            GroupKind::Brace => 1,
            GroupKind::Square => 2,
        }
    }

    pub(crate) fn from_mscx(n: u8) -> Option<GroupKind> {
        match n {
            0 => Some(GroupKind::Bracket),
            1 => Some(GroupKind::Brace),
            2 => Some(GroupKind::Square),
            _ => None,
        }
    }

    pub(crate) fn xml(self) -> &'static str {
        match self {
            GroupKind::Bracket => "bracket",
            GroupKind::Brace => "brace",
            GroupKind::Square => "square",
        }
    }

    pub(crate) fn from_xml(s: &str) -> Option<GroupKind> {
        match s {
            "bracket" => Some(GroupKind::Bracket),
            "brace" => Some(GroupKind::Brace),
            "square" => Some(GroupKind::Square),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Group {
    pub kind: GroupKind,
    /// Barlines run through all the staves of the group.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub barlines: bool,
}

/// An instrument of a new score.
#[derive(Debug, Clone, Deserialize)]
pub struct NewPart {
    pub name: String,
    pub staves: Vec<Clef>,
    pub program: u8,
    #[serde(default)]
    pub percussion: bool,
    #[serde(default)]
    pub transpose: Option<Transpose>,
    #[serde(default)]
    pub tuning: Option<Vec<u8>>,
}

/// A family of a new score, from one instrument to another (counted from 0).
#[derive(Debug, Clone, Copy, Deserialize)]
pub struct NewGroup {
    pub first: usize,
    pub last: usize,
    pub kind: GroupKind,
    #[serde(default)]
    pub barlines: bool,
}

/// The MuseScore staff definitions without their brackets and joined barlines.
fn without_brackets(xml: &str) -> String {
    let mut out = String::with_capacity(xml.len());
    let mut rest = xml;
    loop {
        let at = [rest.find("<bracket "), rest.find("<barLineSpan")].into_iter().flatten().min();
        let Some(at) = at else { break };
        let tail = &rest[at..];
        // either `<x .../>` or `<x ...>…</x>`
        let Some(close) = tail.find('>') else { break };
        let end = if tail[..close].ends_with('/') {
            close + 1
        } else {
            let name = if tail.starts_with("<bracket") { "</bracket>" } else { "</barLineSpan>" };
            match tail.find(name) {
                Some(p) => p + name.len(),
                None => break,
            }
        };
        out.push_str(rest[..at].trim_end());
        rest = &tail[end..];
    }
    out.push_str(rest);
    out
}

impl Score {
    /// An empty score for an ensemble.
    pub fn new_ensemble(title: &str, time: TimeSig, fifths: i8, measures: usize, parts: &[NewPart], groups: &[NewGroup]) -> Result<Score, EditError> {
        if parts.is_empty() || parts.len() > 64 || parts.iter().any(|p| p.staves.is_empty() || p.staves.len() > 4) {
            return Err(EditError::OutOfRange);
        }
        let mut s = Score::new(title, time, fifths, measures);
        let mut starts = Vec::new();
        for n in parts {
            let i = s.add_instrument(&n.name, &n.staves, n.program, n.percussion);
            starts.push(i);
            for p in &mut s.parts[i..] {
                p.transpose = n.transpose;
            }
            if n.staves.len() == 1 {
                s.parts[i].tuning = n.tuning.clone().filter(|t| !t.is_empty() && t.len() <= 8);
            }
        }
        // the part every new score comes with was only there to give the others their length
        s.parts.remove(0);
        for g in groups {
            let (Some(&a), Some(&b)) = (starts.get(g.first), starts.get(g.last)) else { return Err(EditError::OutOfRange) };
            s.set_group(a - 1, b - 1, Some(Group { kind: g.kind, barlines: g.barlines }))?;
        }
        Ok(s)
    }

    /// The groups, as ranges of staves.
    pub fn groups(&self) -> Vec<(Range<usize>, Group)> {
        let mut out = Vec::new();
        for (i, p) in self.parts.iter().enumerate() {
            let Some(g) = p.group else { continue };
            let end = i + 1 + self.parts[i + 1..].iter().take_while(|q| q.in_group).count();
            out.push((i..end, g));
        }
        out
    }

    /// Once the arrangement of staves changes, what a MuseScore file said about brackets no longer holds.
    pub(crate) fn forget_ms_brackets(&mut self) {
        for p in &mut self.parts {
            if let Some(o) = &mut p.ms {
                o.staff_xml = without_brackets(&o.staff_xml);
            }
        }
    }

    /// Make the marks consistent: a staff only continues a group that exists, and the staves of one instrument are in
    /// or out of it together.
    pub fn unify_groups(&mut self) {
        let mut open = false;
        for i in 0..self.parts.len() {
            let joined = self.parts[i].joined;
            let p = &mut self.parts[i];
            if joined {
                p.group = None;
                p.in_group = open;
                continue;
            }
            if p.group.is_some() {
                p.in_group = false;
                open = true;
            } else {
                open &= p.in_group;
                p.in_group = open;
            }
        }
    }

    /// Group the instruments from the one of staff `first` to the one of staff `last`, or (`None`) undo the group that
    /// staff `first` belongs to. A group that overlaps the new one gives up those staves.
    pub fn set_group(&mut self, first: usize, last: usize, group: Option<Group>) -> Result<(), EditError> {
        if first >= self.parts.len() || last >= self.parts.len() || last < first {
            return Err(EditError::OutOfRange);
        }
        let before = self.groups();
        match group {
            None => {
                let (range, _) = before.iter().find(|(r, _)| r.contains(&first)).cloned().ok_or(EditError::OutOfRange)?;
                for p in &mut self.parts[range] {
                    (p.group, p.in_group) = (None, false);
                }
            }
            Some(g) => {
                let from = self.instrument_staves(first).start;
                let to = self.instrument_staves(last).end;
                for p in &mut self.parts[from..to] {
                    (p.group, p.in_group) = (None, true);
                }
                (self.parts[from].group, self.parts[from].in_group) = (Some(g), false);
                // what was left below of a group that overlaps this one is no longer in any
                if let Some(p) = self.parts.get_mut(to) {
                    p.in_group = false;
                }
            }
        }
        self.unify_groups();
        if self.groups() == before {
            return Err(EditError::OutOfRange);
        }
        self.forget_ms_brackets();
        Ok(())
    }

    /// Take the staves of one instrument out, handing its group on to the next staff when it started one.
    pub(crate) fn take_instrument(&mut self, staves: Range<usize>) -> Vec<Part> {
        let head = self.parts[staves.start].group;
        let taken: Vec<Part> = self.parts.drain(staves.clone()).collect();
        if let (Some(g), Some(next)) = (head, self.parts.get_mut(staves.start)) {
            if next.in_group {
                (next.group, next.in_group) = (Some(g), false);
            }
        }
        taken
    }

    /// Swap an instrument (all its staves) with the one above or below it.
    pub fn move_instrument(&mut self, part: usize, up: bool) -> Result<(), EditError> {
        if part >= self.parts.len() {
            return Err(EditError::OutOfRange);
        }
        let mine = self.instrument_staves(part);
        let other = if up {
            self.instrument_staves(mine.start.checked_sub(1).ok_or(EditError::OutOfRange)?)
        } else if mine.end < self.parts.len() {
            self.instrument_staves(mine.end)
        } else {
            return Err(EditError::OutOfRange);
        };
        // moving down is moving the one below up
        let (upper, lower) = if up { (other, mine) } else { (mine, other) };
        // the places in a group stay where they are: a group keeps its position and size, its instruments change
        let places: Vec<_> = self.groups();
        let volta: Vec<_> = self.parts[0].spanners.iter().filter(|s| s.kind == SpannerKind::Volta).cloned().collect();
        self.parts[0].spanners.retain(|s| s.kind != SpannerKind::Volta);
        let block: Vec<Part> = self.parts.drain(lower.clone()).collect();
        let n = block.len();
        for (k, p) in block.into_iter().enumerate() {
            self.parts.insert(upper.start + k, p);
        }
        for p in &mut self.parts {
            (p.group, p.in_group) = (None, false);
        }
        // sizes follow the instruments that are now in each place
        let now = |old: usize| if lower.contains(&old) { upper.start + (old - lower.start) } else if upper.contains(&old) { old + n } else { old };
        for (r, g) in places {
            let mut at: Vec<usize> = r.clone().map(now).collect();
            // a group that held only one of the two takes the one that moved into its place
            let swapped = upper.start..lower.end;
            let holds_upper = r.contains(&upper.start);
            let holds_lower = r.contains(&lower.start);
            if holds_upper != holds_lower {
                at.retain(|i| !swapped.contains(i));
                let moved_in = if holds_upper { upper.start..upper.start + n } else { upper.start + n..lower.end };
                at.extend(moved_in);
            }
            let (Some(&from), Some(&to)) = (at.iter().min(), at.iter().max()) else { continue };
            for p in &mut self.parts[from..=to] {
                p.in_group = true;
            }
            (self.parts[from].group, self.parts[from].in_group) = (Some(g), false);
        }
        self.parts[0].spanners.extend(volta);
        self.unify_groups();
        self.forget_ms_brackets();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io::{export_musicxml, import_musicxml};
    use crate::mscx::import_mscz;
    use crate::mscx_write::export_mscz;
    use crate::{Clef, SpPos, Spanner, TimeSig};

    const BRACKET: Group = Group { kind: GroupKind::Bracket, barlines: true };

    /// Flute, oboe, piano (two staves), violin, cello.
    fn band() -> Score {
        let mut s = Score::new("t", TimeSig { num: 4, den: 4 }, 0, 4);
        s.parts[0].name = "Flauta".into();
        s.add_instrument("Oboe", &[Clef::Treble], 68, false);
        s.add_instrument("Piano", &[Clef::Treble, Clef::Bass], 0, false);
        s.add_instrument("Violín", &[Clef::Treble], 40, false);
        s.add_instrument("Violonchelo", &[Clef::Bass], 42, false);
        s
    }

    fn names(s: &Score) -> Vec<&str> {
        s.parts.iter().map(|p| p.name.as_str()).collect()
    }

    fn spans(s: &Score) -> Vec<(usize, usize, GroupKind)> {
        s.groups().into_iter().map(|(r, g)| (r.start, r.end, g.kind)).collect()
    }

    #[test]
    fn a_group_covers_whole_instruments_and_can_be_undone() {
        let mut s = band();
        s.set_group(0, 1, Some(BRACKET)).unwrap();
        // asking for one staff of the piano takes the two
        s.set_group(2, 2, Some(Group { kind: GroupKind::Brace, barlines: false })).unwrap();
        assert_eq!(spans(&s), vec![(0, 2, GroupKind::Bracket), (2, 4, GroupKind::Brace)]);
        s.set_group(1, 4, Some(BRACKET)).unwrap();
        assert_eq!(spans(&s), vec![(0, 1, GroupKind::Bracket), (1, 5, GroupKind::Bracket)]);
        s.set_group(3, 3, None).unwrap();
        assert_eq!(spans(&s), vec![(0, 1, GroupKind::Bracket)]);
        assert!(s.set_group(3, 3, None).is_err());
        // making a group shorter leaves the staves below out of it
        s.set_group(0, 4, Some(BRACKET)).unwrap();
        s.set_group(0, 1, Some(BRACKET)).unwrap();
        assert_eq!(spans(&s), vec![(0, 2, GroupKind::Bracket)]);
    }

    #[test]
    fn removing_the_first_staff_of_a_group_hands_it_on() {
        let mut s = band();
        s.set_group(0, 1, Some(BRACKET)).unwrap();
        s.remove_part(0).unwrap();
        assert_eq!(spans(&s), vec![(0, 1, GroupKind::Bracket)]);
        assert_eq!(names(&s)[0], "Oboe");
    }

    #[test]
    fn moving_swaps_whole_instruments_and_groups_keep_their_place() {
        let mut s = band();
        s.set_group(0, 1, Some(BRACKET)).unwrap();
        s.set_group(4, 5, Some(BRACKET)).unwrap();
        s.parts[0].spanners.push(Spanner { kind: SpannerKind::Volta, voice: 0, start: SpPos { measure: 1, tick: 0 }, end: SpPos { measure: 1, tick: 1920 }, endings: 1, adjust: Default::default(), part_adjust: Default::default() });
        // the piano goes up past the oboe: the first group is now flute and piano
        s.move_instrument(3, true).unwrap();
        assert_eq!(names(&s), ["Flauta", "Piano", "Piano", "Oboe", "Violín", "Violonchelo"]);
        assert_eq!(spans(&s), vec![(0, 3, GroupKind::Bracket), (4, 6, GroupKind::Bracket)]);
        assert!(s.parts[2].joined);
        // within a group the members just change places, and voltas stay on the top staff
        s.move_instrument(0, false).unwrap();
        assert_eq!(names(&s)[..3], ["Piano", "Piano", "Flauta"]);
        assert_eq!(spans(&s)[0], (0, 3, GroupKind::Bracket));
        assert_eq!(s.parts[0].spanners.len(), 1);
        assert!(s.parts[2].spanners.is_empty());
        assert!(s.move_instrument(0, true).is_err());
        assert!(s.move_instrument(5, false).is_err());
    }

    #[test]
    fn musescore_and_musicxml_keep_the_groups() {
        let mut s = band();
        s.set_group(0, 1, Some(BRACKET)).unwrap();
        s.set_group(4, 5, Some(Group { kind: GroupKind::Square, barlines: false })).unwrap();
        for (what, back) in [
            ("mscz", import_mscz(&export_mscz(&s, "t").unwrap()).unwrap().score),
            ("musicxml", import_musicxml(&export_musicxml(&s)).unwrap().score),
        ] {
            assert_eq!(names(&back), names(&s), "{what}");
            assert_eq!(back.groups(), s.groups(), "{what}");
        }
    }

    #[test]
    fn an_ensemble_starts_with_its_instruments_and_families() {
        let part = |name: &str, staves: &[Clef]| NewPart { name: name.into(), staves: staves.to_vec(), program: 0, percussion: false, transpose: None, tuning: None };
        let parts = [part("Violín", &[Clef::Treble]), part("Viola", &[Clef::Alto]), part("Piano", &[Clef::Treble, Clef::Bass])];
        let groups = [NewGroup { first: 0, last: 1, kind: GroupKind::Bracket, barlines: true }];
        let s = Score::new_ensemble("t", TimeSig { num: 3, den: 4 }, -1, 5, &parts, &groups).unwrap();
        assert_eq!(names(&s), ["Violín", "Viola", "Piano", "Piano"]);
        assert!(s.parts.iter().all(|p| p.measures.len() == 5));
        assert!(s.parts[3].joined);
        assert_eq!(spans(&s), vec![(0, 2, GroupKind::Bracket)]);
        assert!(Score::new_ensemble("t", TimeSig { num: 4, den: 4 }, 0, 1, &[], &[]).is_err());
    }

    #[test]
    fn brackets_of_an_imported_file_go_only_when_the_arrangement_changes() {
        let xml = "\n        <StaffType group=\"pitched\"/>\n        <bracket type=\"0\" span=\"2\" col=\"0\" visible=\"1\"/>\n        <barLineSpan>1</barLineSpan>";
        assert_eq!(without_brackets(xml), "\n        <StaffType group=\"pitched\"/>");
        assert_eq!(without_brackets("<bracket type=\"1\" span=\"2\"></bracket><x/>"), "<x/>");
    }
}
