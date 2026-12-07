//! Bajo cifrado: las cifras escritas bajo una nota del bajo (`Event.figures`).
//!
//! En el modelo es un texto: un nivel por palabra, de arriba abajo. Cada nivel es
//! `[prefijo][número][sufijo][_]`: prefijo `bb b n # x`, número 1–15, sufijo `b n # x + \ /`, y `_` si lleva
//! línea de continuación. Ejemplos: `6`, `6 #4`, `b`, `7# 5_`.
use crate::Score;
use crate::EditError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Sign {
    #[default]
    None,
    DoubleFlat,
    Flat,
    Natural,
    Sharp,
    DoubleSharp,
    Cross,
    Backslash,
    Slash,
}

impl Sign {
    /// Código de MuseScore (`<prefix>`, `<suffix>`).
    pub fn code(self) -> u8 {
        self as u8
    }
    pub fn from_code(c: i64) -> Sign {
        match c {
            1 => Sign::DoubleFlat,
            2 => Sign::Flat,
            3 => Sign::Natural,
            4 => Sign::Sharp,
            5 => Sign::DoubleSharp,
            6 => Sign::Cross,
            7 => Sign::Backslash,
            8 => Sign::Slash,
            _ => Sign::None,
        }
    }
    pub fn text(self) -> &'static str {
        match self {
            Sign::None => "",
            Sign::DoubleFlat => "bb",
            Sign::Flat => "b",
            Sign::Natural => "n",
            Sign::Sharp => "#",
            Sign::DoubleSharp => "x",
            Sign::Cross => "+",
            Sign::Backslash => "\\",
            Sign::Slash => "/",
        }
    }
    /// Nombre que usa MusicXML.
    pub fn xml(self) -> &'static str {
        match self {
            Sign::None => "",
            Sign::DoubleFlat => "flat-flat",
            Sign::Flat => "flat",
            Sign::Natural => "natural",
            Sign::Sharp => "sharp",
            Sign::DoubleSharp => "double-sharp",
            Sign::Cross => "cross",
            Sign::Backslash => "backslash",
            Sign::Slash => "slash",
        }
    }
    pub fn from_xml(s: &str) -> Sign {
        match s.trim() {
            "flat-flat" => Sign::DoubleFlat,
            "flat" => Sign::Flat,
            "natural" => Sign::Natural,
            "sharp" => Sign::Sharp,
            "double-sharp" | "sharp-sharp" => Sign::DoubleSharp,
            "cross" => Sign::Cross,
            "backslash" => Sign::Backslash,
            "slash" => Sign::Slash,
            _ => Sign::None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Level {
    pub prefix: Sign,
    pub digit: Option<u8>,
    pub suffix: Sign,
    pub cont: bool,
}

impl Level {
    pub fn parse(word: &str) -> Option<Level> {
        let mut rest = word.trim();
        let cont = rest.ends_with('_');
        if cont {
            rest = &rest[..rest.len() - 1];
        }
        let mut level = Level { cont, ..Default::default() };
        for (t, s) in [("bb", Sign::DoubleFlat), ("b", Sign::Flat), ("n", Sign::Natural), ("#", Sign::Sharp), ("x", Sign::DoubleSharp)] {
            if let Some(r) = rest.strip_prefix(t) {
                level.prefix = s;
                rest = r;
                break;
            }
        }
        let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        if !digits.is_empty() {
            let d: u8 = digits.parse().ok().filter(|d| (1..=15).contains(d))?;
            level.digit = Some(d);
            rest = &rest[digits.len()..];
        }
        if !rest.is_empty() {
            level.suffix = [Sign::Flat, Sign::Natural, Sign::Sharp, Sign::DoubleSharp, Sign::Cross, Sign::Backslash, Sign::Slash].into_iter().find(|s| s.text() == rest)?;
        }
        // a lone sign is a prefix, whatever it was read as
        if level.digit.is_none() && level.prefix == Sign::None && level.suffix != Sign::None {
            level.prefix = std::mem::take(&mut level.suffix);
        }
        (level.digit.is_some() || level.prefix != Sign::None || level.cont).then_some(level)
    }

    pub fn text(&self) -> String {
        format!("{}{}{}{}", self.prefix.text(), self.digit.map_or(String::new(), |d| d.to_string()), self.suffix.text(), if self.cont { "_" } else { "" })
    }
}

/// Niveles de un texto; `None` si alguna palabra no se entiende.
pub fn parse(text: &str) -> Option<Vec<Level>> {
    let levels: Option<Vec<Level>> = text.split_whitespace().map(Level::parse).collect();
    levels.filter(|l| !l.is_empty() && l.len() <= 6)
}

/// Texto normalizado de un conjunto de niveles.
pub fn text_of(levels: &[Level]) -> String {
    levels.iter().map(Level::text).collect::<Vec<_>>().join(" ")
}

/// `<FiguredBass>` de MuseScore para `ticks` de duración.
pub fn mscx(levels: &[Level], ticks_frac: &str) -> String {
    let mut s = format!("<FiguredBass>\n<ticks>{ticks_frac}</ticks>\n");
    for l in levels {
        s.push_str("<FiguredBassItem>\n<brackets b0=\"0\" b1=\"0\" b2=\"0\" b3=\"0\" b4=\"0\"/>\n");
        if l.prefix != Sign::None {
            s.push_str(&format!("<prefix>{}</prefix>\n", l.prefix.code()));
        }
        if let Some(d) = l.digit {
            s.push_str(&format!("<digit>{d}</digit>\n"));
        }
        if l.suffix != Sign::None {
            s.push_str(&format!("<suffix>{}</suffix>\n", l.suffix.code()));
        }
        if l.cont {
            s.push_str("<continuationLine>2</continuationLine>\n");
        }
        s.push_str("</FiguredBassItem>\n");
    }
    s.push_str("</FiguredBass>");
    s
}

/// Texto de un `<FiguredBass>` de MuseScore con solo cifras sencillas (sin paréntesis ni texto libre).
pub fn from_mscx(node: roxmltree::Node) -> Option<String> {
    let mut levels = Vec::new();
    for item in node.children().filter(|c| c.has_tag_name("FiguredBassItem")) {
        let num = |name: &str| item.children().find(|c| c.has_tag_name(name)).and_then(|c| c.text()).and_then(|t| t.trim().parse::<i64>().ok());
        let brackets = item.children().find(|c| c.has_tag_name("brackets")).map_or(false, |b| b.attributes().any(|a| a.value() != "0"));
        if brackets || item.children().any(|c| c.is_element() && !["brackets", "prefix", "digit", "suffix", "continuationLine", "ord"].contains(&c.tag_name().name())) {
            return None;
        }
        let digit = num("digit").map(|d| d as u8).filter(|d| (1..=15).contains(d));
        if num("digit").is_some() && digit.is_none() {
            return None;
        }
        levels.push(Level { prefix: Sign::from_code(num("prefix").unwrap_or(0)), digit, suffix: Sign::from_code(num("suffix").unwrap_or(0)), cont: num("continuationLine").unwrap_or(0) > 0 });
    }
    if levels.is_empty() || node.children().any(|c| c.is_element() && !["ticks", "FiguredBassItem", "eid", "linkedMain"].contains(&c.tag_name().name())) {
        return None;
    }
    Some(text_of(&levels))
}

/// `<figured-bass>` de MusicXML.
pub fn xml(levels: &[Level], duration: u32, divisions: u32) -> String {
    let mut s = String::from("<figured-bass>");
    for l in levels {
        s.push_str("<figure>");
        if l.prefix != Sign::None {
            s.push_str(&format!("<prefix>{}</prefix>", l.prefix.xml()));
        }
        if let Some(d) = l.digit {
            s.push_str(&format!("<figure-number>{d}</figure-number>"));
        }
        if l.suffix != Sign::None {
            s.push_str(&format!("<suffix>{}</suffix>", l.suffix.xml()));
        }
        if l.cont {
            s.push_str("<extend type=\"start\"/>");
        }
        s.push_str("</figure>");
    }
    let _ = divisions;
    s.push_str(&format!("<duration>{duration}</duration></figured-bass>"));
    s
}

/// Texto de un `<figured-bass>` de MusicXML.
pub fn from_xml(node: roxmltree::Node) -> Option<String> {
    let mut levels = Vec::new();
    for f in node.children().filter(|c| c.has_tag_name("figure")) {
        let get = |name: &str| f.children().find(|c| c.has_tag_name(name)).and_then(|c| c.text()).map(|t| t.trim().to_string());
        let digit = get("figure-number").and_then(|t| t.parse::<u8>().ok()).filter(|d| (1..=15).contains(d));
        levels.push(Level {
            prefix: get("prefix").map_or(Sign::None, |t| Sign::from_xml(&t)),
            digit,
            suffix: get("suffix").map_or(Sign::None, |t| Sign::from_xml(&t)),
            cont: f.children().any(|c| c.has_tag_name("extend") && c.attribute("type") != Some("stop")),
        });
    }
    levels.retain(|l| l.digit.is_some() || l.prefix != Sign::None || l.suffix != Sign::None || l.cont);
    (!levels.is_empty()).then(|| text_of(&levels))
}

impl Score {
    /// Pone (o con texto vacío quita) las cifras del bajo cifrado de la nota que empieza en un evento.
    pub fn set_figures(&mut self, part: usize, voice: usize, m: usize, start: u32, text: &str) -> Result<(), EditError> {
        let events = self.voice_events_mut(part, voice, m)?;
        let e = events.iter_mut().find(|e| e.start == start).ok_or(EditError::OutOfRange)?;
        let t = text.trim();
        if t.is_empty() {
            e.figures = None;
            return Ok(());
        }
        let levels = parse(t).ok_or(EditError::OutOfRange)?;
        e.figures = Some(text_of(&levels));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_parse_and_print() {
        assert_eq!(text_of(&parse("6  #4").unwrap()), "6 #4");
        assert_eq!(text_of(&parse("7# 5_").unwrap()), "7# 5_");
        assert_eq!(text_of(&parse("b").unwrap()), "b");
        assert_eq!(text_of(&parse("bb6").unwrap()), "bb6");
        assert_eq!(parse("6+").unwrap()[0].suffix, Sign::Cross);
        assert!(parse("").is_none() && parse("hola").is_none() && parse("20").is_none() && parse("1 2 3 4 5 6 7").is_none());
    }

    #[test]
    fn musescore_and_musicxml_forms_read_back() {
        let levels = parse("6 #4 7# 5_ b").unwrap();
        let xml = format!("<m>{}</m>", mscx(&levels, "1/4"));
        let doc = roxmltree::Document::parse(&xml).unwrap();
        let node = doc.descendants().find(|c| c.has_tag_name("FiguredBass")).unwrap();
        assert_eq!(from_mscx(node).unwrap(), "6 #4 7# 5_ b");
        let xml = format!("<m>{}</m>", super::xml(&levels, 1, 1));
        let doc = roxmltree::Document::parse(&xml).unwrap();
        let node = doc.descendants().find(|c| c.has_tag_name("figured-bass")).unwrap();
        assert_eq!(from_xml(node).unwrap(), "6 #4 7# 5_ b");
        // with brackets or free text, MuseScore's own is kept as it was
        let doc = roxmltree::Document::parse("<FiguredBass><FiguredBassItem><brackets b0=\"1\" b1=\"0\" b2=\"0\" b3=\"0\" b4=\"0\"/><digit>6</digit></FiguredBassItem></FiguredBass>").unwrap();
        assert!(from_mscx(doc.root_element()).is_none());
    }
}
