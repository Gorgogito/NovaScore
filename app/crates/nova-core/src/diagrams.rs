//! Diagramas de acordes para guitarra (mástil visto de frente): un dibujo por posición, independiente del
//! símbolo de acorde. Hay una búsqueda de digitaciones según la afinación y la cejilla de la parte.
use crate::chords::{ChordMark, Quality};
use crate::Score;
use serde::{Deserialize, Serialize};

/// Cejilla: un dedo que pisa todas las cuerdas de `from` a `to` (0 = la más grave) en el traste `fret`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Barre {
    pub fret: u8,
    pub from: u8,
    pub to: u8,
}

/// Un diagrama sobre el compás `measure` en `tick`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FretDiagram {
    pub measure: usize,
    pub tick: u32,
    /// Por cuerda, de la más grave a la más aguda: -1 no se toca, 0 al aire, n el traste.
    pub frets: Vec<i8>,
    /// Primer traste dibujado (1 = se ve la cejuela).
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub base: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub barre: Option<Barre>,
}

fn one() -> u8 {
    1
}
fn is_one(n: &u8) -> bool {
    *n == 1
}

/// Cuántos trastes caben en el dibujo.
pub const WINDOW: u8 = 4;
/// Afinación estándar de seis cuerdas, de la más grave a la más aguda.
pub const STANDARD: [u8; 6] = [40, 45, 50, 55, 59, 64];

/// La cejilla que usaría quien toca: el traste más bajo pisado, si lo pisa más de una cuerda sin aire ni
/// cuerdas más bajas entre ellas.
pub fn barre_of(frets: &[i8]) -> Option<Barre> {
    let lowest = frets.iter().copied().filter(|&f| f > 0).min()?;
    let on: Vec<usize> = (0..frets.len()).filter(|&i| frets[i] == lowest).collect();
    if on.len() < 2 {
        return None;
    }
    let (from, to) = (on[0], *on.last().unwrap());
    frets[from..=to].iter().all(|&f| f >= lowest).then_some(Barre { fret: lowest as u8, from: from as u8, to: to as u8 })
}

/// Cuántos dedos pide una digitación (la cejilla cuenta uno).
pub fn fingers(frets: &[i8], barre: Option<Barre>) -> usize {
    let pressed = frets.iter().filter(|&&f| f > 0).count();
    match barre {
        Some(b) => {
            let covered = (b.from as usize..=b.to as usize).filter(|&i| frets[i] == b.fret as i8).count();
            pressed - covered + 1
        }
        None => pressed,
    }
}

/// Primer traste que se dibuja para estas cuerdas: 1 si todo cabe junto a la cejuela.
pub fn base_of(frets: &[i8]) -> u8 {
    let top = frets.iter().copied().max().unwrap_or(0);
    if top <= WINDOW as i8 {
        return 1;
    }
    frets.iter().copied().filter(|&f| f > 0).min().unwrap_or(1) as u8
}

impl FretDiagram {
    pub fn new(measure: usize, tick: u32, frets: Vec<i8>) -> Self {
        let base = base_of(&frets);
        let barre = barre_of(&frets);
        FretDiagram { measure, tick, frets, base, barre }
    }

    /// Lee un diagrama escrito como `x32010` (o `x,3,2,0,1,0` con trastes de dos cifras): x = no se toca, 0 = aire.
    pub fn parse(text: &str, strings: usize) -> Option<Vec<i8>> {
        let text = text.trim();
        let parts: Vec<&str> = if text.contains(|c: char| c == ',' || c == ' ' || c == '-') { text.split(|c: char| c == ',' || c == ' ' || c == '-').filter(|s| !s.is_empty()).collect() } else { Vec::new() };
        let frets: Vec<i8> = if parts.is_empty() {
            text.chars().map(|c| if c.eq_ignore_ascii_case(&'x') { Some(-1) } else { c.to_digit(10).map(|d| d as i8) }).collect::<Option<_>>()?
        } else {
            parts.iter().map(|s| if s.eq_ignore_ascii_case("x") { Some(-1) } else { s.parse::<i8>().ok().filter(|f| (0..=24).contains(f)) }).collect::<Option<_>>()?
        };
        (frets.len() == strings && frets.iter().any(|&f| f >= 0)).then_some(frets)
    }

    /// Lo contrario: `x32010`, o con comas si algún traste pasa de 9.
    pub fn text(&self) -> String {
        let one = |f: i8| if f < 0 { "x".to_string() } else { f.to_string() };
        if self.frets.iter().any(|&f| f > 9) {
            self.frets.iter().map(|&f| one(f)).collect::<Vec<_>>().join(",")
        } else {
            self.frets.iter().map(|&f| one(f)).collect()
        }
    }
}

/// La mejor digitación del acorde con esas cuerdas (`open` = alturas al aire, ya con la cejilla). Prefiere
/// posiciones bajas, pocos dedos y muchas cuerdas; el bajo es la fundamental (o el bajo indicado).
pub fn find(open: &[u8], root: u8, quality: Quality, bass: u8) -> Option<Vec<i8>> {
    let n = open.len();
    if !(4..=8).contains(&n) {
        return None;
    }
    let intervals = quality.intervals();
    let wanted: Vec<u8> = intervals.iter().map(|i| (root + i) % 12).collect();
    // in a seventh chord the fifth may go; every other note must be there
    let needed: Vec<u8> = intervals.iter().enumerate().filter(|(_, &i)| !(intervals.len() == 4 && i == 7)).map(|(_, &i)| (root + i) % 12).collect();
    let min_strings = if n >= 6 { 4 } else { 3 };
    let mut best: Option<(f64, Vec<i8>)> = None;
    for lo in 1..=12i8 {
        // the diagram begins at fret `lo`; open strings only when it begins at the nut
        let hi = lo + WINDOW as i8 - 1;
        let mut options: Vec<Vec<i8>> = Vec::new();
        for s in 0..n {
            let mut o = vec![-1];
            if lo == 1 {
                o.push(0);
            }
            o.extend(lo..=hi);
            // keep only frets whose note belongs to the chord
            o.retain(|&f| f < 0 || wanted.contains(&((open[s] as i16 + f as i16) as u8 % 12)));
            options.push(o);
        }
        let mut frets = vec![-1i8; n];
        search(0, open, &options, &needed, bass, min_strings, lo, &mut frets, &mut best);
    }
    best.map(|(_, f)| f)
}

#[allow(clippy::too_many_arguments)]
fn search(s: usize, open: &[u8], options: &[Vec<i8>], needed: &[u8], bass: u8, min_strings: usize, lo: i8, frets: &mut Vec<i8>, best: &mut Option<(f64, Vec<i8>)>) {
    let n = open.len();
    if s == n {
        let sounding: Vec<usize> = (0..n).filter(|&i| frets[i] >= 0).collect();
        if sounding.len() < min_strings {
            return;
        }
        // no muted string between sounding ones
        if sounding.windows(2).any(|w| w[1] != w[0] + 1) {
            return;
        }
        let pc = |i: usize| ((open[i] as i16 + frets[i] as i16) as u8) % 12;
        if pc(sounding[0]) != bass || !needed.iter().all(|t| sounding.iter().any(|&i| pc(i) == *t)) {
            return;
        }
        let barre = barre_of(frets);
        let fing = fingers(frets, barre);
        if fing > 4 {
            return;
        }
        let top = frets.iter().copied().max().unwrap_or(0);
        // a diagram that does not start at the nut needs its lowest fret pressed
        if lo > 1 && frets.iter().all(|&f| f != lo) {
            return;
        }
        let pressed_low = frets.iter().copied().filter(|&f| f > 0).min().unwrap_or(0);
        let cost = (pressed_low.max(1) as f64 - 1.0) * 1.5 + fing as f64 + (n - sounding.len()) as f64 * 1.2 + (top - pressed_low).max(0) as f64 * 0.3 + if lo > 1 { 1.0 } else { 0.0 }
            // open strings beside a fret-4 stretch are a shape nobody plays (x20402); the barre is
            + if top >= 4 && frets.iter().any(|&f| f == 0) { 2.5 } else { 0.0 };
        if best.as_ref().map_or(true, |(c, _)| cost < *c - 1e-9) {
            *best = Some((cost, frets.clone()));
        }
        return;
    }
    for &f in &options[s] {
        frets[s] = f;
        search(s + 1, open, options, needed, bass, min_strings, lo, frets, best);
    }
    frets[s] = -1;
}

impl Quality {
    fn intervals(self) -> &'static [u8] {
        match self {
            Quality::Major => &[0, 4, 7],
            Quality::Minor => &[0, 3, 7],
            Quality::Dominant7 => &[0, 4, 7, 10],
            Quality::Major7 => &[0, 4, 7, 11],
            Quality::Minor7 => &[0, 3, 7, 10],
            Quality::Dim => &[0, 3, 6],
            Quality::Dim7 => &[0, 3, 6, 9],
        }
    }
}

impl Score {
    /// Las cuerdas al aire (con la cejilla) del primer instrumento con tablatura, o la guitarra estándar.
    fn open_strings(&self) -> Vec<u8> {
        self.parts.iter().find_map(|p| p.tuning.as_ref().map(|t| t.iter().map(|&s| s.saturating_add(p.capo)).collect())).unwrap_or_else(|| STANDARD.to_vec())
    }

    /// El diagrama de ese lugar, si hay.
    pub fn diagram_at(&self, measure: usize, tick: u32) -> Option<&FretDiagram> {
        self.diagrams.iter().find(|d| (d.measure, d.tick) == (measure, tick))
    }

    /// Pone, sustituye o quita (`frets` vacío) el diagrama de un lugar.
    pub fn set_diagram(&mut self, measure: usize, tick: u32, frets: Option<Vec<i8>>) -> Result<(), String> {
        let count = self.parts.first().map_or(0, |p| p.measures.len());
        if measure >= count {
            return Err("ese compás no existe".into());
        }
        self.diagrams.retain(|d| (d.measure, d.tick) != (measure, tick));
        if let Some(f) = frets {
            let strings = self.open_strings().len();
            if f.len() != strings || f.iter().all(|&x| x < 0) || f.iter().any(|&x| x > 24) {
                return Err(format!("el diagrama necesita {strings} cuerdas (x = no se toca, 0 = al aire)"));
            }
            self.diagrams.push(FretDiagram::new(measure, tick, f));
            self.diagrams.sort_by_key(|d| (d.measure, d.tick));
        }
        Ok(())
    }

    /// Pone el diagrama que corresponde al acorde de ese lugar.
    pub fn auto_diagram(&mut self, measure: usize, tick: u32) -> Result<(), String> {
        let c: ChordMark = *self.chords.iter().find(|c| (c.measure, c.tick) == (measure, tick)).ok_or("no hay un símbolo de acorde ahí; escribe antes el acorde (tecla K)")?;
        let open = self.open_strings();
        let frets = find(&open, c.root, c.quality, c.bass).ok_or("no encuentro una digitación cómoda para ese acorde con esta afinación")?;
        self.set_diagram(measure, tick, Some(frets))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shape(root: u8, q: Quality) -> String {
        FretDiagram::new(0, 0, find(&STANDARD, root, q, root).unwrap()).text()
    }

    #[test]
    fn open_chords_are_the_ones_every_guitarist_knows() {
        assert_eq!(shape(0, Quality::Major), "x32010");
        assert_eq!(shape(9, Quality::Minor), "x02210");
        assert_eq!(shape(4, Quality::Minor), "022000");
        assert_eq!(shape(7, Quality::Dominant7), "320001");
        assert_eq!(shape(2, Quality::Major), "xx0232");
    }

    #[test]
    fn higher_chords_use_a_barre() {
        let f = find(&STANDARD, 5, Quality::Major, 5).unwrap();
        let d = FretDiagram::new(0, 0, f);
        assert_eq!(d.text(), "133211");
        assert_eq!(d.barre, Some(Barre { fret: 1, from: 0, to: 5 }));
        let b = FretDiagram::new(0, 0, find(&STANDARD, 11, Quality::Minor, 11).unwrap());
        assert_eq!((b.text().as_str(), b.barre), ("x24432", Some(Barre { fret: 2, from: 1, to: 5 })));
        // far up the neck the diagram starts at the first fret that is pressed
        let high = FretDiagram::new(0, 0, vec![-1, 7, 9, 9, 8, 7]);
        assert_eq!(high.base, 7);
    }

    #[test]
    fn the_shape_follows_the_tuning() {
        // drop D: the open strings make D major with the whole chord on three strings
        let open = [38u8, 45, 50, 54, 59, 64];
        let f = find(&open, 2, Quality::Major, 2).unwrap();
        assert!(f.iter().all(|&x| x <= 4));
        // seven strings and ukulele-like four strings still give something
        assert!(find(&[40, 45, 50, 55, 59, 64, 69], 0, Quality::Major, 0).is_some());
        assert!(find(&[43, 48, 52, 57], 0, Quality::Major, 0).is_some());
    }

    #[test]
    fn text_round_trips_and_rejects_nonsense() {
        assert_eq!(FretDiagram::parse("x32010", 6), Some(vec![-1, 3, 2, 0, 1, 0]));
        assert_eq!(FretDiagram::parse("x,10,12,12", 6), None);
        assert_eq!(FretDiagram::parse("x 10 12 12 11 10", 6), Some(vec![-1, 10, 12, 12, 11, 10]));
        assert_eq!(FretDiagram::parse("32010", 6), None);
        assert_eq!(FretDiagram::new(0, 0, vec![-1, 10, 12, 12, 11, 10]).text(), "x,10,12,12,11,10");
        // what is written is read back, with its barre and its position on the neck
        for f in [vec![-1, 3, 2, 0, 1, 0], vec![1, 3, 3, 2, 1, 1], vec![-1, 10, 12, 12, 11, 10], vec![-1, 2, 4, 4, 3, 2]] {
            let d = FretDiagram::new(2, 480, f);
            let xml = d.mscx();
            let doc = roxmltree::Document::parse(&xml).unwrap();
            assert_eq!(FretDiagram::from_mscx(doc.root_element(), 2, 480), Some(d), "{xml}");
        }
    }

    #[test]
    fn diagrams_travel_through_musicxml_mscx_and_bar_edits() {
        let mut s = Score::new_piano("T", crate::TimeSig { num: 4, den: 4 }, 0, 4);
        s.parts.truncate(1);
        for (m, c) in ["C", "F", "Bm"].iter().enumerate() {
            s.set_chord(m, 0, c).unwrap();
            s.auto_diagram(m, 0).unwrap();
        }
        s.set_diagram(1, 0, Some(vec![-1, 8, 10, 10, 9, 8])).unwrap();
        let back = crate::io::import_musicxml(&crate::io::export_musicxml(&s)).unwrap().score;
        assert_eq!(back.diagrams, s.diagrams);
        let written = crate::mscx_write::export_mscx(&s);
        assert_eq!(crate::mscx::import_mscx(&written).unwrap().score.diagrams, s.diagrams);
        // a bar inserted before moves them; deleting the bar takes its diagram
        s.insert_measures(0, 1).unwrap();
        assert_eq!(s.diagrams.iter().map(|d| d.measure).collect::<Vec<_>>(), vec![1, 2, 3]);
    }

    #[test]
    fn a_diagram_belongs_to_its_chord_and_can_be_removed() {
        let mut s = Score::new_piano("T", crate::TimeSig { num: 4, den: 4 }, 0, 2);
        assert!(s.auto_diagram(0, 0).is_err());
        s.set_chord(0, 0, "G7").unwrap();
        s.auto_diagram(0, 0).unwrap();
        assert_eq!(s.diagram_at(0, 0).unwrap().text(), "320001");
        assert!(s.set_diagram(0, 0, Some(vec![0, 0, 0])).is_err());
        s.set_diagram(0, 0, None).unwrap();
        assert!(s.diagrams.is_empty());
        let json = serde_json::to_string(&s).unwrap();
        assert!(!json.contains("diagrams"));
    }
}

impl FretDiagram {
    /// El `<FretDiagram>` de MuseScore: cuerda 0 = la más grave, trastes contados desde el primero dibujado.
    pub fn mscx(&self) -> String {
        // MuseScore 4.6: the size goes outside, the dots and markers inside <fretDiagram>
        let mut xml = String::from("<FretDiagram>\n");
        if self.frets.len() != 6 {
            xml += &format!("<strings>{}</strings>\n", self.frets.len());
        }
        xml += "<frets>5</frets>\n";
        if self.base > 1 {
            xml += &format!("<fretOffset>{}</fretOffset>\n", self.base - 1);
        }
        xml += "<fretDiagram>\n";
        for (s, &f) in self.frets.iter().enumerate() {
            let covered = self.barre.is_some_and(|b| (b.from as usize..=b.to as usize).contains(&s) && f == b.fret as i8);
            let inner = match f {
                -1 => "<marker>cross</marker>".to_string(),
                0 => "<marker>circle</marker>".to_string(),
                _ if covered => continue,
                _ => format!("<dot fret=\"{}\">normal</dot>", f - self.base as i8 + 1),
            };
            xml += &format!("<string no=\"{s}\">{inner}</string>\n");
        }
        if let Some(b) = self.barre {
            xml += &format!("<barre start=\"{}\" end=\"{}\">{}</barre>\n", b.from, b.to, b.fret - self.base + 1);
        }
        xml + "</fretDiagram>\n</FretDiagram>"
    }

    /// Lo que entiende de un `<FretDiagram>`: `None` si trae algo que no cabe (dedos, símbolos propios, varios puntos
    /// en una cuerda), para conservarlo tal cual.
    pub fn from_mscx(node: roxmltree::Node, measure: usize, tick: u32) -> Option<FretDiagram> {
        let int = |name: &str| node.children().find(|c| c.has_tag_name(name)).and_then(|c| c.text()).and_then(|t| t.trim().parse::<i32>().ok());
        let strings = int("strings").unwrap_or(6);
        let offset = int("fretOffset").unwrap_or(0).max(0);
        if !(1..=8).contains(&strings) || offset > 23 {
            return None;
        }
        let mut frets = vec![0i8; strings as usize];
        let inner = node.children().find(|c| c.has_tag_name("fretDiagram"));
        for child in node.children().chain(inner.iter().flat_map(|i| i.children())).filter(|c| c.is_element()) {
            match child.tag_name().name() {
                "fretDiagram" | "Harmony" | "eid" | "strings" | "frets" | "fretOffset" | "visible" | "fretShowNut" | "mag" => {}
                "string" => {
                    let s = child.attribute("no")?.parse::<usize>().ok().filter(|&s| s < frets.len())?;
                    for part in child.children().filter(|c| c.is_element()) {
                        match part.tag_name().name() {
                            "marker" => match part.text().map(str::trim) {
                                Some("X") | Some("cross") => frets[s] = -1,
                                Some("O") | Some("circle") => frets[s] = 0,
                                _ => return None,
                            },
                            "dot" => {
                                let fret = part.attribute("fret")?.parse::<i32>().ok()?;
                                if part.text().map(str::trim) != Some("normal") || !(1..=24).contains(&(fret + offset)) {
                                    return None;
                                }
                                frets[s] = (fret + offset) as i8;
                            }
                            _ => return None,
                        }
                    }
                }
                "barre" => {
                    let start = child.attribute("start")?.parse::<i32>().ok()?;
                    let end = child.attribute("end")?.parse::<i32>().ok()?;
                    let fret = child.text()?.trim().parse::<i32>().ok()? + offset;
                    let end = if end < 0 { strings - 1 } else { end };
                    // MuseScore writes the ends from MusicXML in either order
                    let (start, end) = (start.min(end), start.max(end));
                    if !(0..=end).contains(&start) || end >= strings || !(1..=24).contains(&fret) {
                        return None;
                    }
                    for s in start..=end {
                        if frets[s as usize] <= 0 {
                            frets[s as usize] = fret as i8;
                        }
                    }
                }
                _ => return None,
            }
        }
        if frets.iter().all(|&f| f < 0) {
            return None;
        }
        let mut d = FretDiagram::new(measure, tick, frets);
        if offset > 0 && d.frets.iter().all(|&f| f <= 0 || f > offset as i8) {
            d.base = offset as u8 + 1;
        }
        Some(d)
    }
}

impl Score {
    /// Lo que se escribe en el cuadro del diagrama: vacío lo quita, «auto» lo calcula desde el acorde y
    /// `x32010` lo fija a mano.
    pub fn set_diagram_text(&mut self, measure: usize, tick: u32, text: &str) -> Result<(), String> {
        let text = text.trim();
        if text.is_empty() {
            return self.set_diagram(measure, tick, None);
        }
        if text.eq_ignore_ascii_case("auto") {
            return self.auto_diagram(measure, tick);
        }
        let strings = self.open_strings().len();
        let frets = FretDiagram::parse(text, strings).ok_or_else(|| format!("escribe {strings} cuerdas de la más grave a la más aguda, con x si no se toca y 0 si va al aire (ejemplo: x32010; con trastes de dos cifras, separados por comas)"))?;
        self.set_diagram(measure, tick, Some(frets))
    }
}

impl FretDiagram {
    /// El `<frame>` de MusicXML: la cuerda 1 es la más aguda y los trastes se escriben tal cual; lo que no se toca no
    /// lleva `<frame-note>`.
    pub fn xml_frame(&self) -> String {
        let n = self.frets.len();
        let mut x = format!("<frame><frame-strings>{n}</frame-strings><frame-frets>{}</frame-frets>", WINDOW.max(self.frets.iter().map(|&f| (f - self.base as i8 + 1).max(0) as u8).max().unwrap_or(0)));
        if self.base > 1 {
            x += &format!("<first-fret>{}</first-fret>", self.base);
        }
        for (s, &f) in self.frets.iter().enumerate().rev() {
            if f < 0 {
                continue;
            }
            let bar = match self.barre {
                Some(b) if s == b.to as usize && f == b.fret as i8 => "<barre type=\"start\"/>",
                Some(b) if s == b.from as usize && f == b.fret as i8 => "<barre type=\"stop\"/>",
                _ => "",
            };
            x += &format!("<frame-note><string>{}</string><fret>{f}</fret>{bar}</frame-note>", n - s);
        }
        x + "</frame>"
    }

    /// Lo contrario de [`FretDiagram::xml_frame`].
    pub fn from_xml_frame(frame: roxmltree::Node, measure: usize, tick: u32) -> Option<FretDiagram> {
        let num = |n: roxmltree::Node, name: &str| n.children().find(|c| c.has_tag_name(name)).and_then(|c| c.text()).and_then(|t| t.trim().parse::<i32>().ok());
        let n = num(frame, "frame-strings").unwrap_or(6);
        if !(1..=8).contains(&n) {
            return None;
        }
        let mut frets = vec![-1i8; n as usize];
        let mut barre: Option<(i8, usize, usize)> = None;
        for note in frame.children().filter(|c| c.has_tag_name("frame-note")) {
            let s = num(note, "string")?;
            let f = num(note, "fret")?;
            if !(1..=n).contains(&s) || !(0..=24).contains(&f) {
                return None;
            }
            let idx = (n - s) as usize;
            frets[idx] = f as i8;
            if let Some(b) = note.children().find(|c| c.has_tag_name("barre")) {
                let at = barre.get_or_insert((f as i8, idx, idx));
                at.1 = at.1.min(idx);
                at.2 = at.2.max(idx);
                let _ = b;
            }
        }
        if frets.iter().all(|&f| f < 0) {
            return None;
        }
        let mut d = FretDiagram::new(measure, tick, frets);
        if let Some((fret, from, to)) = barre.filter(|(_, a, b)| a < b) {
            d.barre = Some(Barre { fret: fret as u8, from: from as u8, to: to as u8 });
        }
        if let Some(first) = num(frame, "first-fret").filter(|&f| f > 1 && f <= 24) {
            if d.frets.iter().all(|&f| f <= 0 || f >= first as i8) {
                d.base = first as u8;
            }
        }
        Some(d)
    }
}
