//! Importar Guitar Pro 3, 4 y 5 (`.gp3`, `.gp4`, `.gp5`).
//!
//! El archivo se lee a un modelo propio y se escribe como MusicXML en memoria, que entra por el importador de
//! MusicXML (tablatura, técnicas, repeticiones, voces y tresillos ya están allí). Después se ponen el cifrado y los
//! diagramas de acorde del archivo. Formato: los de Guitar Pro 3–5 son binarios sin documentar; la estructura sigue lo
//! publicado por la comunidad (TuxGuitar, PyGuitarPro) y se comprobó con archivos escritos por PyGuitarPro.
use crate::io::ImportReport;
use std::collections::BTreeMap;
use std::fmt::Write as _;

struct Reader<'a> {
    d: &'a [u8],
    p: usize,
}

type R<T> = Result<T, String>;

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> R<&'a [u8]> {
        if self.p + n > self.d.len() {
            return Err(format!("El archivo termina antes de lo esperado (posición {}).", self.p));
        }
        let s = &self.d[self.p..self.p + n];
        self.p += n;
        Ok(s)
    }
    fn skip(&mut self, n: usize) -> R<()> {
        self.take(n).map(|_| ())
    }
    fn u8(&mut self) -> R<u8> {
        Ok(self.take(1)?[0])
    }
    fn i8(&mut self) -> R<i8> {
        Ok(self.u8()? as i8)
    }
    fn bool(&mut self) -> R<bool> {
        Ok(self.u8()? != 0)
    }
    fn i16(&mut self) -> R<i16> {
        let b = self.take(2)?;
        Ok(i16::from_le_bytes([b[0], b[1]]))
    }
    fn i32(&mut self) -> R<i32> {
        let b = self.take(4)?;
        Ok(i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
    fn f64(&mut self) -> R<f64> {
        let b = self.take(8)?;
        Ok(f64::from_le_bytes(b.try_into().unwrap()))
    }
    fn text(b: &[u8]) -> String {
        // Windows-1252, which is what the format uses
        b.iter().map(|&c| char::from(c)).collect()
    }
    /// One byte of length, then `count` bytes of which only the first `size` count.
    fn byte_string(&mut self, count: usize) -> R<String> {
        let size = self.u8()? as usize;
        let b = self.take(count)?;
        Ok(Self::text(&b[..size.min(count)]))
    }
    fn int_string(&mut self) -> R<String> {
        let n = self.i32()?;
        if !(0..=1_000_000).contains(&n) {
            return Err("Texto de longitud imposible: el archivo está dañado.".into());
        }
        Ok(Self::text(self.take(n as usize)?))
    }
    fn int_byte_string(&mut self) -> R<String> {
        let n = self.i32()?;
        if !(1..=1_000_000).contains(&n) {
            return Err("Texto de longitud imposible: el archivo está dañado.".into());
        }
        self.byte_string(n as usize - 1)
    }
}

#[derive(Default, Clone)]
struct GNote {
    string: u8,
    fret: i32,
    tied: bool,
    dead: bool,
    hammer: bool,
    slide: bool,
    bend: Option<(u8, u8)>, // semitones, shape: 0 bend, 1 bend + release, 2 prebend
    vibrato: bool,
    palm_mute: bool,
    let_ring: bool,
    staccato: bool,
    accent: bool,
    harmonic: bool,
    tie_start: bool,
}

#[derive(Default, Clone)]
struct GBeat {
    /// 0 = empty (takes no time), 1 = rest, 2 = notes.
    kind: u8,
    ticks: u32,
    tuplet: Option<(u32, u32)>,
    notes: Vec<GNote>,
    text: Option<String>,
    chord: Option<(String, i32, Vec<i32>)>,
    tempo: Option<i32>,
}

#[derive(Default, Clone)]
struct Header {
    num: u8,
    den: u8,
    repeat_open: bool,
    repeat_close: i8,
    alt: u8,
    marker: Option<String>,
    key: Option<i8>,
}

#[derive(Default)]
struct Track {
    name: String,
    percussion: bool,
    strings: Vec<i32>,
    capo: i32,
    program: u8,
    /// measure → voice → beats
    measures: Vec<Vec<Vec<GBeat>>>,
}

struct Song {
    title: String,
    subtitle: String,
    artist: String,
    words: String,
    copyright: String,
    tempo: i32,
    key: i8,
    headers: Vec<Header>,
    tracks: Vec<Track>,
}

#[derive(Clone, Copy, PartialEq, PartialOrd)]
struct Version {
    major: u8,
    minor: u8,
    patch: u8,
}

fn parse_version(s: &str) -> Option<Version> {
    let v = s.strip_prefix("FICHIER GUITAR PRO v")?;
    let mut it = v.trim().split('.');
    let major = it.next()?.parse().ok()?;
    let minor = it.next().and_then(|m| m.parse().ok()).unwrap_or(0);
    let patch = it.next().and_then(|m| m.parse().ok()).unwrap_or(0);
    Some(Version { major, minor, patch })
}

fn read_song(bytes: &[u8]) -> R<Song> {
    let mut r = Reader { d: bytes, p: 0 };
    let version = {
        let s = r.byte_string(30)?;
        if s.starts_with("CLIPBOARD") {
            return Err("Es un fragmento copiado de Guitar Pro, no una partitura.".into());
        }
        parse_version(&s).ok_or("No parece un archivo de Guitar Pro 3, 4 o 5.")?
    };
    let major = version.major;
    if !(3..=5).contains(&major) {
        return Err("Solo se leen Guitar Pro 3, 4 y 5.".into());
    }
    let gp5 = major == 5;
    let v500 = gp5 && version.minor == 0 && version.patch == 0;
    // score information
    let title = r.int_byte_string()?;
    let subtitle = r.int_byte_string()?;
    let artist = r.int_byte_string()?;
    let _album = r.int_byte_string()?;
    let words = r.int_byte_string()?;
    if gp5 {
        let _music = r.int_byte_string()?;
    }
    let copyright = r.int_byte_string()?;
    let _tab = r.int_byte_string()?;
    let _instructions = r.int_byte_string()?;
    for _ in 0..r.i32()?.clamp(0, 1000) {
        r.int_byte_string()?;
    }
    let tempo;
    let key;
    if gp5 {
        // lyrics, master effect, page setup
        r.skip(4)?;
        for _ in 0..5 {
            r.skip(4)?;
            r.int_string()?;
        }
        if !v500 {
            r.skip(4 + 4 + 11)?;
        }
        r.skip(4 * 2 + 4 * 4 + 4 + 2)?;
        for _ in 0..10 {
            r.int_byte_string()?;
        }
        r.int_byte_string()?; // tempo name
        tempo = r.i32()?;
        if !v500 {
            r.skip(1)?;
        }
        key = r.i8()?;
        r.skip(4)?; // octave
    } else {
        let _triplet = r.bool()?;
        if major == 4 {
            r.skip(4)?;
            for _ in 0..5 {
                r.skip(4)?;
                r.int_string()?;
            }
        }
        tempo = r.i32()?;
        key = r.i32()? as i8;
        if major == 4 {
            r.skip(1)?;
        }
    }
    // MIDI channels: instrument of each of the 64
    let mut channel_program = vec![0i32; 64];
    for slot in channel_program.iter_mut() {
        *slot = r.i32()?;
        r.skip(6 + 2)?;
    }
    if gp5 {
        r.skip(19 * 2)?; // directions
        r.skip(4)?; // master reverb
    }
    let nmeasures = r.i32()?;
    let ntracks = r.i32()?;
    if !(1..=4000).contains(&nmeasures) || !(1..=64).contains(&ntracks) {
        return Err("El número de compases o de pistas no tiene sentido: el archivo está dañado.".into());
    }
    // measure headers
    let mut headers: Vec<Header> = Vec::new();
    for n in 0..nmeasures as usize {
        if gp5 && n > 0 {
            r.skip(1)?;
        }
        let flags = r.u8()?;
        let mut h = Header { num: headers.last().map_or(4, |p: &Header| p.num), den: headers.last().map_or(4, |p: &Header| p.den), repeat_close: -1, ..Default::default() };
        if flags & 0x01 != 0 {
            h.num = r.i8()?.clamp(1, 99) as u8;
        }
        if flags & 0x02 != 0 {
            h.den = r.i8()?.clamp(1, 64) as u8;
        }
        h.repeat_open = flags & 0x04 != 0;
        if flags & 0x08 != 0 {
            h.repeat_close = r.i8()?;
            if gp5 {
                h.repeat_close -= 1;
            }
        }
        let mut alt_value = 0u8;
        if !gp5 && flags & 0x10 != 0 {
            alt_value = r.u8()?;
        }
        if flags & 0x20 != 0 {
            h.marker = Some(r.int_byte_string()?);
            r.skip(4)?;
        }
        if flags & 0x40 != 0 {
            h.key = Some(r.i8()?);
            r.skip(1)?;
        }
        if gp5 {
            if flags & 0x10 != 0 {
                h.alt = r.u8()?;
            }
            if flags & 0x03 != 0 {
                r.skip(4)?;
            }
            if flags & 0x10 == 0 {
                r.skip(1)?;
            }
            r.skip(1)?; // triplet feel
        } else if flags & 0x10 != 0 {
            // the ending number becomes a mask of the endings that are not already taken since the repeat opened
            let mut taken = 0u8;
            for p in headers.iter().rev() {
                if p.repeat_open {
                    break;
                }
                taken |= p.alt;
            }
            let value = alt_value.min(8) as u32;
            h.alt = (((1u32 << value) - 1) as u8) ^ taken;
        }
        headers.push(h);
    }
    // tracks
    let mut tracks: Vec<Track> = Vec::new();
    for i in 0..ntracks as usize {
        if gp5 && (i == 0 || v500) {
            r.skip(1)?;
        }
        let flags = r.u8()?;
        let mut t = Track { percussion: flags & 0x01 != 0, ..Default::default() };
        t.name = r.byte_string(40)?;
        let nstrings = r.i32()?;
        for s in 0..7 {
            let tuning = r.i32()?;
            if (s as i32) < nstrings {
                t.strings.push(tuning);
            }
        }
        let _port = r.i32()?;
        let channel = r.i32()? - 1;
        let _effect_channel = r.i32()?;
        if channel == 9 {
            t.percussion = true;
        }
        t.program = channel_program.get(channel.max(0) as usize).copied().unwrap_or(0).clamp(0, 127) as u8;
        let _frets = r.i32()?;
        t.capo = r.i32()?.clamp(0, 24);
        r.skip(4)?; // color
        if gp5 {
            r.skip(2 + 3 + 4 + 4 + 4 + 12)?;
            // RSE instrument: three ints, then an effect number
            r.skip(12)?;
            if v500 {
                r.skip(3)?;
            } else {
                r.skip(4)?;
                r.skip(4)?; // equalizer
                r.int_byte_string()?;
                r.int_byte_string()?;
            }
        }
        if t.strings.is_empty() || t.strings.len() > 7 {
            t.strings = vec![64, 59, 55, 50, 45, 40];
        }
        tracks.push(t);
    }
    if gp5 {
        r.skip(if v500 { 2 } else { 1 })?;
    }
    // measures: measure by measure, track by track
    for _ in 0..headers.len() {
        for t in tracks.iter_mut() {
            let nvoices = if gp5 { 2 } else { 1 };
            let mut voices = Vec::new();
            for _ in 0..nvoices {
                let nbeats = r.i32()?;
                if !(0..=2000).contains(&nbeats) {
                    return Err("Un compás tiene un número de pulsos imposible: el archivo está dañado.".into());
                }
                let mut beats = Vec::new();
                for _ in 0..nbeats {
                    beats.push(read_beat(&mut r, major, v500, t)?);
                }
                voices.push(beats);
            }
            if gp5 {
                r.skip(1).ok(); // line break (absent at the very end of some files)
            }
            t.measures.push(voices);
        }
    }
    // a tied note takes the fret of the one it continues, which in turn is tied to
    for t in tracks.iter_mut() {
        for v in 0..2 {
            let mut last: BTreeMap<u8, (usize, usize, usize, i32)> = BTreeMap::new();
            for m in 0..t.measures.len() {
                let Some(beats) = t.measures[m].get(v) else { continue };
                let n = beats.len();
                for b in 0..n {
                    for k in 0..t.measures[m][v][b].notes.len() {
                        let (string, tied, fret) = {
                            let nt = &t.measures[m][v][b].notes[k];
                            (nt.string, nt.tied, nt.fret)
                        };
                        if tied {
                            if let Some(&(pm, pb, pk, pf)) = last.get(&string) {
                                t.measures[m][v][b].notes[k].fret = pf;
                                t.measures[pm][v][pb].notes[pk].tie_start = true;
                            }
                        }
                        let f = t.measures[m][v][b].notes[k].fret;
                        let _ = fret;
                        last.insert(string, (m, b, k, f));
                    }
                }
            }
        }
    }
    Ok(Song { title, subtitle, artist, words, copyright, tempo, key, headers, tracks })
}

fn read_beat(r: &mut Reader, major: u8, v500: bool, track: &Track) -> R<GBeat> {
    let flags = r.u8()?;
    let mut b = GBeat { kind: 2, ..Default::default() };
    if flags & 0x40 != 0 {
        b.kind = if r.u8()? == 0 { 0 } else { 1 };
    }
    let value = 1i32 << ((r.i8()? as i32) + 2).clamp(0, 10);
    let mut ticks = (1920 / value.max(1)) as u32;
    if flags & 0x01 != 0 {
        ticks = ticks * 3 / 2;
    }
    if flags & 0x20 != 0 {
        let n = r.i32()?;
        let times = match n {
            3 => 2,
            5..=7 => 4,
            9..=13 => 8,
            _ => 0,
        };
        if times > 0 {
            b.tuplet = Some((n as u32, times));
            ticks = ticks * times / n as u32;
        }
    }
    b.ticks = ticks;
    if flags & 0x02 != 0 {
        b.chord = read_chord(r, major, track.strings.len())?;
    }
    if flags & 0x04 != 0 {
        let t = r.int_byte_string()?;
        if !t.trim().is_empty() {
            b.text = Some(t.trim().to_string());
        }
    }
    let mut beat_harmonic = false;
    if flags & 0x08 != 0 {
        beat_harmonic = read_beat_effects(r, major)?;
    }
    if flags & 0x10 != 0 {
        b.tempo = read_mix_table(r, major, v500)?;
    }
    // notes
    let strings = r.u8()?;
    let n = track.strings.len();
    for s in 1..=n {
        if strings & (1 << (7 - s)) != 0 {
            let mut note = read_note(r, major, s as u8)?;
            note.harmonic |= beat_harmonic;
            b.notes.push(note);
        }
    }
    if b.kind == 2 && b.notes.is_empty() {
        b.kind = 1;
    }
    if major == 5 {
        let flags2 = r.i16()?;
        if flags2 & 0x0800 != 0 {
            r.skip(1)?;
        }
    }
    if b.kind == 0 {
        b.ticks = 0;
    }
    Ok(b)
}

fn read_chord(r: &mut Reader, major: u8, nstrings: usize) -> R<Option<(String, i32, Vec<i32>)>> {
    let new_format = r.bool()?;
    if !new_format {
        let name = r.int_byte_string()?;
        let first = r.i32()?;
        let mut frets = vec![-1; nstrings];
        if first != 0 {
            for i in 0..6 {
                let f = r.i32()?;
                if i < nstrings {
                    frets[i] = f;
                }
            }
        }
        return Ok(Some((name, first, frets)));
    }
    let _ = major;
    r.skip(1 + 3 + 1 + 1 + 1 + 4 + 4 + 1)?; // sharp, blank, root, type, extension, bass, tonality, add
    let name = r.byte_string(22)?;
    r.skip(3)?; // fifth, ninth, eleventh
    let first = r.i32()?;
    let mut frets = vec![-1; nstrings];
    for i in 0..7 {
        let f = r.i32()?;
        if i < nstrings {
            frets[i] = f;
        }
    }
    r.skip(1 + 5 + 5 + 5 + 7 + 1 + 7 + 1)?; // barres, omissions, fingerings, show
    Ok(Some((name, first, frets)))
}

/// Beat effects. Returns whether the whole beat carries a harmonic (Guitar Pro 3 only).
fn read_beat_effects(r: &mut Reader, major: u8) -> R<bool> {
    let mut harmonic = false;
    if major == 3 {
        let flags = r.u8()?;
        if flags & 0x20 != 0 {
            let slap = r.u8()?;
            r.skip(4)?; // the depth of the bar, or the unused value of a slap
            let _ = slap;
        }
        if flags & 0x40 != 0 {
            r.skip(2)?;
        }
        harmonic = flags & 0x0c != 0;
    } else {
        let flags1 = r.u8()?;
        let flags2 = r.u8()?;
        if flags1 & 0x20 != 0 {
            r.skip(1)?;
        }
        if flags2 & 0x04 != 0 {
            read_bend(r)?;
        }
        if flags1 & 0x40 != 0 {
            r.skip(2)?;
        }
        if flags2 & 0x02 != 0 {
            r.skip(1)?;
        }
    }
    Ok(harmonic)
}

fn read_mix_table(r: &mut Reader, major: u8, v500: bool) -> R<Option<i32>> {
    let gp5 = major == 5;
    r.skip(1)?; // instrument
    if gp5 {
        r.skip(12)?; // RSE instrument
        r.skip(if v500 { 3 } else { 4 })?;
        if v500 {
            r.skip(1)?;
        }
    }
    // volume, balance, chorus, reverb, phaser, tremolo: -1 when unchanged
    let mut changed = [false; 6];
    for c in changed.iter_mut() {
        *c = r.i8()? >= 0;
    }
    if gp5 {
        r.int_byte_string()?; // tempo name
    }
    let tempo = r.i32()?;
    for c in changed {
        if c {
            r.skip(1)?; // how long the change takes
        }
    }
    if tempo >= 0 {
        r.skip(1)?;
        if gp5 && !v500 {
            r.skip(1)?; // hide the tempo
        }
    }
    if major >= 4 {
        r.skip(1)?; // which tracks the change applies to
    }
    if gp5 {
        r.skip(1)?; // wah
        if !v500 {
            r.int_byte_string()?;
            r.int_byte_string()?;
        }
    }
    Ok((tempo >= 0).then_some(tempo))
}

fn read_bend(r: &mut Reader) -> R<Option<(u8, u8)>> {
    r.skip(1 + 4)?; // type, value
    let n = r.i32()?;
    if !(0..=100).contains(&n) {
        return Err("Una inflexión tiene un número de puntos imposible.".into());
    }
    let mut points = Vec::new();
    for _ in 0..n {
        let pos = r.i32()?;
        let val = r.i32()?;
        r.skip(1)?;
        points.push((pos, val));
    }
    if points.is_empty() {
        return Ok(None);
    }
    let semitones = |v: i32| ((v as f64) / 25.0).round() as i32;
    let max = points.iter().map(|p| semitones(p.1)).max().unwrap_or(0);
    let first = semitones(points[0].1);
    let last = semitones(points[points.len() - 1].1);
    if max <= 0 {
        return Ok(None);
    }
    let shape = match (first > 0, last < max) {
        (true, true) => 3,
        (true, false) => 2,
        (false, true) => 1,
        (false, false) => 0,
    };
    Ok(Some((max.clamp(1, 4) as u8, shape)))
}

fn read_note(r: &mut Reader, major: u8, string: u8) -> R<GNote> {
    let flags = r.u8()?;
    let mut n = GNote { string, ..Default::default() };
    let mut kind = 1u8;
    if flags & 0x20 != 0 {
        kind = r.u8()?;
    }
    if major < 5 && flags & 0x01 != 0 {
        r.skip(2)?;
    }
    if flags & 0x10 != 0 {
        r.skip(1)?;
    }
    if flags & 0x20 != 0 {
        n.fret = (r.i8()? as i32).clamp(0, 99);
    }
    if flags & 0x80 != 0 {
        r.skip(2)?;
    }
    if major == 5 {
        if flags & 0x01 != 0 {
            r.f64()?;
        }
        r.skip(1)?;
    }
    n.tied = kind == 2;
    n.dead = kind == 3;
    n.accent = flags & 0x40 != 0;
    if flags & 0x08 != 0 {
        read_note_effects(r, major, &mut n)?;
    }
    Ok(n)
}

fn read_note_effects(r: &mut Reader, major: u8, n: &mut GNote) -> R<()> {
    let flags1 = r.u8()?;
    let flags2 = if major >= 4 { r.u8()? } else { 0 };
    n.hammer = flags1 & 0x02 != 0;
    n.let_ring = flags1 & 0x08 != 0;
    if major >= 4 {
        n.staccato = flags2 & 0x01 != 0;
        n.palm_mute = flags2 & 0x02 != 0;
        n.vibrato = flags2 & 0x40 != 0;
    }
    if flags1 & 0x01 != 0 {
        n.bend = read_bend(r)?;
    }
    if flags1 & 0x10 != 0 {
        // grace note
        if major == 5 {
            r.skip(5)?;
        } else {
            r.skip(4)?;
        }
    }
    if major >= 4 {
        if flags2 & 0x04 != 0 {
            r.skip(1)?; // tremolo picking
        }
        if flags2 & 0x08 != 0 {
            r.skip(1)?;
            n.slide = true;
        }
        if flags2 & 0x10 != 0 {
            let kind = r.i8()?;
            n.harmonic = true;
            if major == 5 {
                match kind {
                    2 => r.skip(3)?,
                    3 => r.skip(1)?,
                    _ => {}
                }
            }
        }
        if flags2 & 0x20 != 0 {
            r.skip(2)?; // trill
        }
    } else if flags1 & 0x04 != 0 {
        n.slide = true;
    }
    Ok(())
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// Step, alteration and octave of a MIDI note, with sharps in keys that have them and flats otherwise.
fn spell(midi: i32, sharps: bool) -> (&'static str, i32, i32) {
    const SHARP: [(&str, i32); 12] = [("C", 0), ("C", 1), ("D", 0), ("D", 1), ("E", 0), ("F", 0), ("F", 1), ("G", 0), ("G", 1), ("A", 0), ("A", 1), ("B", 0)];
    const FLAT: [(&str, i32); 12] = [("C", 0), ("D", -1), ("D", 0), ("E", -1), ("E", 0), ("F", 0), ("G", -1), ("G", 0), ("A", -1), ("A", 0), ("B", -1), ("B", 0)];
    let (s, a) = if sharps { SHARP[midi.rem_euclid(12) as usize] } else { FLAT[midi.rem_euclid(12) as usize] };
    (s, a, midi.div_euclid(12) - 1)
}

fn to_musicxml(song: &Song) -> String {
    let mut x = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<score-partwise version=\"3.1\">\n");
    let _ = write!(x, "<work><work-title>{}</work-title></work>", esc(&song.title));
    let _ = write!(x, "<identification><creator type=\"composer\">{}</creator><rights>{}</rights></identification>", esc(if song.words.is_empty() { &song.artist } else { &song.words }), esc(&song.copyright));
    x.push_str("<part-list>");
    for (i, t) in song.tracks.iter().enumerate() {
        let n = i + 1;
        let _ = write!(x, "<score-part id=\"P{n}\"><part-name>{}</part-name>", esc(&t.name));
        if t.percussion {
            let mut drums: Vec<i32> = t.measures.iter().flatten().flatten().flat_map(|b| b.notes.iter().map(|n| n.fret)).collect();
            drums.sort_unstable();
            drums.dedup();
            for d in &drums {
                let _ = write!(x, "<score-instrument id=\"P{n}-D{d}\"><instrument-name>{d}</instrument-name></score-instrument>");
            }
            for d in &drums {
                let _ = write!(x, "<midi-instrument id=\"P{n}-D{d}\"><midi-channel>10</midi-channel><midi-program>1</midi-program><midi-unpitched>{}</midi-unpitched></midi-instrument>", d + 1);
            }
        } else {
            let _ = write!(x, "<score-instrument id=\"P{n}-I1\"><instrument-name>{}</instrument-name></score-instrument><midi-instrument id=\"P{n}-I1\"><midi-channel>{}</midi-channel><midi-program>{}</midi-program></midi-instrument>", esc(&t.name), (i % 15) + 1 + usize::from(i % 15 >= 9), t.program as u32 + 1);
        }
        x.push_str("</score-part>");
    }
    x.push_str("</part-list>\n");
    // tempo changes are shared by every part: they go into the first one
    let mut tempos: BTreeMap<(usize, u32), i32> = BTreeMap::new();
    for t in &song.tracks {
        for (m, voices) in t.measures.iter().enumerate() {
            if let Some(beats) = voices.first() {
                let mut at = 0u32;
                for b in beats {
                    if let Some(tp) = b.tempo {
                        tempos.entry((m, at)).or_insert(tp);
                    }
                    at += b.ticks;
                }
            }
        }
    }
    for (ti, t) in song.tracks.iter().enumerate() {
        let n = ti + 1;
        let bass = !t.percussion && t.strings.iter().max().map_or(false, |&m| m < 52);
        let _ = write!(x, "<part id=\"P{n}\">\n");
        let mut key = song.key.clamp(-7, 7);
        for (mi, h) in song.headers.iter().enumerate() {
            let _ = write!(x, "<measure number=\"{}\">", mi + 1);
            let prev = if mi > 0 { Some(&song.headers[mi - 1]) } else { None };
            let new_key = h.key.map(|k| k.clamp(-7, 7));
            let key_changed = mi == 0 || new_key.is_some_and(|k| k != key);
            if let Some(k) = new_key {
                key = k;
            }
            let time_changed = prev.map_or(true, |p| p.num != h.num || p.den != h.den);
            if mi == 0 || time_changed || key_changed {
                x.push_str("<attributes>");
                if mi == 0 {
                    x.push_str("<divisions>480</divisions>");
                }
                if mi == 0 || key_changed {
                    let _ = write!(x, "<key><fifths>{}</fifths></key>", key.clamp(-7, 7));
                }
                if mi == 0 || time_changed {
                    let _ = write!(x, "<time><beats>{}</beats><beat-type>{}</beat-type></time>", h.num, h.den);
                }
                if mi == 0 {
                    if t.percussion {
                        x.push_str("<clef><sign>percussion</sign></clef>");
                    } else {
                        let _ = write!(x, "<clef><sign>{}</sign><line>{}</line></clef>", if bass { "F" } else { "G" }, if bass { 4 } else { 2 });
                        let _ = write!(x, "<staff-details>");
                        for (i, &m) in t.strings.iter().rev().enumerate() {
                            let (st, al, oc) = spell(m, true);
                            let alter = if al != 0 { format!("<tuning-alter>{al}</tuning-alter>") } else { String::new() };
                            let _ = write!(x, "<staff-tuning line=\"{}\"><tuning-step>{st}</tuning-step>{alter}<tuning-octave>{oc}</tuning-octave></staff-tuning>", i + 1);
                        }
                        if t.capo > 0 {
                            let _ = write!(x, "<capo>{}</capo>", t.capo);
                        }
                        x.push_str("</staff-details>");
                        x.push_str("<transpose><diatonic>-7</diatonic><chromatic>-12</chromatic></transpose>");
                    }
                }
                x.push_str("</attributes>");
            }
            // repeats, endings and markers
            if let Some(mark) = &h.marker {
                let _ = write!(x, "<direction placement=\"above\"><direction-type><rehearsal>{}</rehearsal></direction-type></direction>", esc(mark));
            }
            let ending = |h: &Header| -> String { (0..8).filter(|i| h.alt & (1 << i) != 0).map(|i| (i + 1).to_string()).collect::<Vec<_>>().join(",") };
            if h.repeat_open || (h.alt != 0 && prev.map_or(true, |p| p.alt != h.alt)) {
                x.push_str("<barline location=\"left\">");
                if h.alt != 0 && prev.map_or(true, |p| p.alt != h.alt) {
                    let _ = write!(x, "<ending number=\"{}\" type=\"start\"/>", ending(h));
                }
                if h.repeat_open {
                    x.push_str("<repeat direction=\"forward\"/>");
                }
                x.push_str("</barline>");
            }
            let measure_ticks = (1920 * h.num as u32) / h.den.max(1) as u32;
            for vi in 0..2 {
                let Some(beats) = t.measures.get(mi).and_then(|v| v.get(vi)) else { continue };
                if beats.iter().all(|b| b.kind == 0) {
                    continue;
                }
                let mut used = 0u32;
                if vi > 0 {
                    let first_voice: u32 = t.measures[mi][0].iter().map(|b| b.ticks).sum();
                    let _ = write!(x, "<backup><duration>{}</duration></backup>", first_voice);
                }
                for b in beats {
                    if b.kind == 0 {
                        continue;
                    }
                    if ti == 0 && vi == 0 {
                        if let Some(&tp) = tempos.get(&(mi, used)) {
                            let _ = write!(x, "<direction><direction-type><metronome><beat-unit>quarter</beat-unit><per-minute>{tp}</per-minute></metronome></direction-type><sound tempo=\"{tp}\"/></direction>");
                        } else if mi == 0 && used == 0 {
                            let _ = write!(x, "<direction><direction-type><metronome><beat-unit>quarter</beat-unit><per-minute>{}</per-minute></metronome></direction-type><sound tempo=\"{}\"/></direction>", song.tempo.clamp(20, 400), song.tempo.clamp(20, 400));
                        }
                    }
                    if let Some(text) = &b.text {
                        let _ = write!(x, "<direction placement=\"above\"><direction-type><words>{}</words></direction-type><voice>{}</voice></direction>", esc(text), vi + 1);
                    }
                    let tm = b.tuplet.map_or(String::new(), |(a, n)| format!("<time-modification><actual-notes>{a}</actual-notes><normal-notes>{n}</normal-notes></time-modification>"));
                    if b.kind == 1 {
                        let _ = write!(x, "<note><rest/><duration>{}</duration><voice>{}</voice>{tm}</note>", b.ticks, vi + 1);
                    } else {
                        let sharps = key >= 0;
                        for (k, nt) in b.notes.iter().enumerate() {
                            x.push_str("<note>");
                            if k > 0 {
                                x.push_str("<chord/>");
                            }
                            let inst;
                            if t.percussion {
                                let _ = write!(x, "<unpitched><display-step>E</display-step><display-octave>4</display-octave></unpitched>");
                                inst = format!("<instrument id=\"P{n}-D{}\"/>", nt.fret);
                            } else {
                                let string_idx = nt.string as usize - 1;
                                let open = t.strings.get(string_idx).copied().unwrap_or(40);
                                let midi = (open + nt.fret + 12).clamp(0, 127);
                                let (step, alter, oct) = spell(midi, sharps);
                                let alter = if alter != 0 { format!("<alter>{alter}</alter>") } else { String::new() };
                                let _ = write!(x, "<pitch><step>{step}</step>{alter}<octave>{oct}</octave></pitch>");
                                inst = String::new();
                            }
                            let _ = write!(x, "<duration>{}</duration>", b.ticks);
                            if nt.tied {
                                x.push_str("<tie type=\"stop\"/>");
                            }
                            if nt.tie_start {
                                x.push_str("<tie type=\"start\"/>");
                            }
                            let _ = write!(x, "{inst}<voice>{}</voice>{tm}", vi + 1);
                            if nt.dead {
                                x.push_str("<notehead>x</notehead>");
                            }
                            x.push_str("<notations>");
                            if nt.tied {
                                x.push_str("<tied type=\"stop\"/>");
                            }
                            if nt.tie_start {
                                x.push_str("<tied type=\"start\"/>");
                            }
                            if nt.staccato || nt.accent {
                                let _ = write!(x, "<articulations>{}{}</articulations>", if nt.staccato { "<staccato/>" } else { "" }, if nt.accent { "<accent/>" } else { "" });
                            }
                            x.push_str("<technical>");
                            if !t.percussion {
                                let _ = write!(x, "<string>{}</string><fret>{}</fret>", nt.string, nt.fret);
                            }
                            if nt.hammer {
                                x.push_str("<hammer-on type=\"start\" number=\"1\">H</hammer-on>");
                            } else if nt.slide {
                                x.push_str("<slide type=\"start\" number=\"1\" line-type=\"solid\"/>");
                            }
                            if let Some((semi, shape)) = nt.bend {
                                let down = format!("<bend><bend-alter>-{semi}</bend-alter><release/></bend>");
                                let up = |extra: &str| format!("<bend><bend-alter>{semi}</bend-alter>{extra}</bend>");
                                match shape {
                                    0 => x.push_str(&up("")),
                                    1 => {
                                        x.push_str(&up(""));
                                        x.push_str(&down);
                                    }
                                    2 => x.push_str(&up("<pre-bend/>")),
                                    _ => {
                                        x.push_str(&up("<pre-bend/>"));
                                        x.push_str(&down);
                                    }
                                }
                            }
                            if nt.harmonic {
                                x.push_str("<harmonic><natural/></harmonic>");
                            }
                            for (on, name) in [(nt.vibrato, "vibrato"), (nt.palm_mute, "palm mute"), (nt.let_ring, "let ring")] {
                                if on {
                                    let _ = write!(x, "<other-technical>{name}</other-technical>");
                                }
                            }
                            x.push_str("</technical></notations></note>");
                        }
                    }
                    used += b.ticks;
                }
            }
            // end of a repeat or of an ending
            let next = song.headers.get(mi + 1);
            let ends_ending = h.alt != 0 && next.map_or(true, |nx| nx.alt != h.alt);
            if h.repeat_close >= 0 || ends_ending {
                x.push_str("<barline location=\"right\">");
                if ends_ending {
                    let kind = if h.repeat_close >= 0 { "stop" } else { "discontinue" };
                    let _ = write!(x, "<ending number=\"{}\" type=\"{kind}\"/>", ending(h));
                }
                if h.repeat_close >= 0 {
                    let times = h.repeat_close as i32 + 1;
                    if times > 2 {
                        let _ = write!(x, "<repeat direction=\"backward\" times=\"{times}\"/>");
                    } else {
                        x.push_str("<repeat direction=\"backward\"/>");
                    }
                }
                x.push_str("</barline>");
            }
            x.push_str("</measure>\n");
        }
        x.push_str("</part>\n");
    }
    x.push_str("</score-partwise>\n");
    x
}

/// Lee un archivo de Guitar Pro 3, 4 o 5.
pub fn import_gp(bytes: &[u8]) -> Result<ImportReport, String> {
    if bytes.starts_with(b"BCFZ") || bytes.starts_with(b"BCFS") || bytes.starts_with(b"PK") {
        return Err("Es un archivo de Guitar Pro 6 o 7 (.gpx, .gp): de momento solo se leen Guitar Pro 3, 4 y 5 (.gp3, .gp4, .gp5). Desde Guitar Pro puedes guardarlo como .gp5.".into());
    }
    let song = read_song(bytes)?;
    let xml = to_musicxml(&song);
    let mut report = crate::io::import_musicxml(&xml).map_err(|e| format!("No se pudo convertir el archivo de Guitar Pro: {e}"))?;
    let s = &mut report.score;
    if s.title.trim().is_empty() || s.title == "Sin título" {
        s.title = song.title.clone();
    }
    if !song.subtitle.trim().is_empty() {
        s.subtitle = song.subtitle.clone();
    }
    // chord names and diagrams, from the first track that has them
    let mut seen = 0;
    if let Some(t) = song.tracks.iter().find(|t| t.measures.iter().flatten().flatten().any(|b| b.chord.is_some())) {
        for (mi, voices) in t.measures.iter().enumerate() {
            let mut at = 0u32;
            if let Some(beats) = voices.first() {
                for b in beats {
                    if let Some((name, first, frets)) = &b.chord {
                        if !name.trim().is_empty() && s.set_chord(mi, at, name.trim()).is_ok() {
                            seen += 1;
                        }
                        let _ = first;
                        let lowest_first: Vec<i8> = frets.iter().rev().map(|&f| f.clamp(-1, 24) as i8).collect();
                        if lowest_first.iter().any(|&f| f >= 0) {
                            let _ = s.set_diagram(mi, at, Some(lowest_first));
                        }
                    }
                    at += b.ticks;
                }
            }
        }
    }
    report.warnings.push(format!(
        "Guitar Pro: {} pista(s), {} compases{}. No se importan adornos, trémolos, arrastres, volúmenes ni cambios de sonido.",
        song.tracks.len(),
        song.headers.len(),
        if seen > 0 { format!(", {seen} acordes") } else { String::new() }
    ));
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A writer of just enough of the format to test the reader. It follows the layout the reader expects, so it proves the
    /// conversion and the model, not that real files from Guitar Pro read the same.
    struct W(Vec<u8>);
    impl W {
        fn u8(&mut self, v: u8) {
            self.0.push(v);
        }
        fn i32(&mut self, v: i32) {
            self.0.extend_from_slice(&v.to_le_bytes());
        }
        fn i16(&mut self, v: i16) {
            self.0.extend_from_slice(&v.to_le_bytes());
        }
        fn zeros(&mut self, n: usize) {
            self.0.extend(std::iter::repeat(0).take(n));
        }
        fn bstr(&mut self, s: &str, count: usize) {
            self.u8(s.len().min(count) as u8);
            let mut b = s.as_bytes().to_vec();
            b.resize(count, 0);
            self.0.extend_from_slice(&b);
        }
        fn ibstr(&mut self, s: &str) {
            self.i32(s.len() as i32 + 1);
            self.bstr(s, s.len());
        }
    }

    fn beat(w: &mut W, v: u8, flags: u8, dur: i8, text: Option<&str>, chord: Option<&str>, notes: &[(u8, u8, u8, Option<(u8, u8)>)]) {
        // notes: (string 1..6, fret, type, effect flags1)
        w.u8(flags | if chord.is_some() { 0x02 } else { 0 } | if text.is_some() { 0x04 } else { 0 });
        if flags & 0x40 != 0 {
            w.u8(2);
        }
        w.u8(dur as u8);
        if let Some(name) = chord {
            w.u8(0); // old format
            w.i32(name.len() as i32 + 1);
            w.bstr(name, name.len());
            w.i32(1); // first fret
            for f in [0, 1, 0, 2, 3, -1] {
                w.i32(f);
            }
        }
        if let Some(t) = text {
            w.ibstr(t);
        }
        let mut mask = 0u8;
        for n in notes {
            mask |= 1 << (7 - n.0);
        }
        w.u8(mask);
        let mut sorted = notes.to_vec();
        sorted.sort_by_key(|n| n.0);
        for (_, fret, kind, eff) in sorted {
            let has_eff = eff.is_some();
            w.u8(0x20 | if has_eff { 0x08 } else { 0 });
            w.u8(kind);
            w.u8(fret);
            if v == 5 {
                w.u8(0); // flags2
            }
            if let Some((f1, f2)) = eff {
                w.u8(f1);
                if v >= 4 {
                    w.u8(f2);
                }
            }
        }
        if v == 5 {
            w.i16(0);
        }
    }

    fn fixture(v: u8) -> Vec<u8> {
        let mut w = W(Vec::new());
        w.bstr(&format!("FICHIER GUITAR PRO v{}", match v { 3 => "3.00", 4 => "4.06", _ => "5.10" }), 30);
        for s in ["Prueba", "", "Yo", "", "Yo"] {
            w.ibstr(s);
        }
        if v == 5 {
            w.ibstr("");
        }
        for _ in 0..3 {
            w.ibstr("");
        }
        w.i32(0);
        if v == 5 {
            w.i32(0);
            for _ in 0..5 {
                w.i32(0);
                w.i32(0);
            }
            w.zeros(4 + 4 + 11);
            w.zeros(8 + 16 + 4 + 2);
            for _ in 0..10 {
                w.ibstr("");
            }
            w.ibstr("");
            w.i32(96);
            w.u8(0);
            w.u8(0); // key
            w.i32(0);
        } else {
            w.u8(0); // triplet feel
            if v == 4 {
                w.i32(0);
                for _ in 0..5 {
                    w.i32(0);
                    w.i32(0);
                }
            }
            w.i32(96);
            w.i32(0);
            if v == 4 {
                w.u8(0);
            }
        }
        for i in 0..64 {
            w.i32(if i == 0 { 25 } else { 0 });
            w.zeros(8);
        }
        if v == 5 {
            w.zeros(38);
            w.i32(0);
        }
        w.i32(3); // measures
        w.i32(1); // tracks
        // headers
        for m in 0..3 {
            if v == 5 && m > 0 {
                w.u8(0);
            }
            let mut flags = 0u8;
            if m == 0 {
                flags |= 0x01 | 0x02 | 0x04;
            }
            if m == 1 {
                flags |= 0x08 | 0x20;
            }
            if m == 2 {
                flags |= 0x10;
            }
            w.u8(flags);
            if m == 0 {
                w.u8(4);
                w.u8(4);
            }
            if m == 1 {
                w.u8(if v == 5 { 2 } else { 1 });
                w.ibstr("Estrofa");
                w.zeros(4);
            }
            if m == 2 {
                if v == 5 {
                    w.u8(0b10);
                } else {
                    w.u8(2);
                }
            }
            if v == 5 {
                if flags & 0x03 != 0 {
                    w.zeros(4);
                }
                if flags & 0x10 == 0 {
                    w.u8(0);
                }
                w.u8(0);
            }
        }
        // the track
        if v == 5 {
            w.u8(0);
        }
        w.u8(0);
        w.bstr("Guitarra", 40);
        w.i32(6);
        for t in [64, 59, 55, 50, 45, 40, 0] {
            w.i32(t);
        }
        w.i32(1);
        w.i32(1);
        w.i32(2);
        w.i32(24);
        w.i32(2); // capo
        w.zeros(4);
        if v == 5 {
            w.zeros(2 + 3 + 4 + 4 + 4 + 12 + 12 + 4 + 4);
            w.ibstr("");
            w.ibstr("");
            w.u8(0); // after the tracks
        }
        // measure 1: C with a chord diagram, a hammer-on, a chord with text, a rest
        let notes_of = |w: &mut W, flags: u8| {
            let _ = (w, flags);
        };
        let _ = notes_of;
        for m in 0..3 {
            for voice in 0..(if v == 5 { 2 } else { 1 }) {
                if voice == 1 {
                    w.i32(0);
                    continue;
                }
                match m {
                    0 => {
                        w.i32(5);
                        beat(&mut w, v, 0, 0, None, Some("C"), &[(5, 3, 1, None)]);
                        beat(&mut w, v, 0, 1, None, None, &[(3, 0, 1, Some((0x02, 0)))]);
                        beat(&mut w, v, 0, 1, None, None, &[(3, 2, 1, None)]);
                        beat(&mut w, v, 0, 0, Some("dolce"), None, &[(2, 0, 1, None), (1, 1, 1, None)]);
                        beat(&mut w, v, 0x40, 0, None, None, &[]);
                    }
                    1 => {
                        w.i32(2);
                        beat(&mut w, v, 0x01, -1, None, None, &[(1, 5, 1, if v >= 4 { Some((0, 0x40)) } else { None })]);
                        beat(&mut w, v, 0, 0, None, None, &[(1, 5, 2, None)]);
                    }
                    _ => {
                        w.i32(1);
                        beat(&mut w, v, 0, -2, None, None, &[(6, 0, 1, None)]);
                    }
                }
            }
            if v == 5 {
                w.u8(0);
            }
        }
        w.0
    }

    #[test]
    fn guitar_pro_3_4_and_5_files_become_a_tablature_score() {
        for v in [3u8, 4, 5] {
            let bytes = fixture(v);
            let r = import_gp(&bytes).unwrap_or_else(|e| panic!("v{v}: {e}"));
            let s = &r.score;
            assert_eq!(s.title, "Prueba", "v{v}");
            assert_eq!(s.parts.len(), 1);
            let p = &s.parts[0];
            assert_eq!(p.tuning.as_deref(), Some(&[40u8, 45, 50, 55, 59, 64][..]), "v{v}");
            assert_eq!(p.capo, 2, "v{v}");
            assert_eq!(s.tempo, 96, "v{v}");
            assert_eq!(p.measures.len(), 3, "v{v}");
            let ev = &p.measures[0].events;
            let notes: Vec<&crate::Event> = ev.iter().filter(|e| matches!(e.content, crate::Content::Note { .. })).collect();
            assert_eq!(notes.len(), 4, "v{v}: {:?}", ev.iter().map(|e| (e.start, e.ticks)).collect::<Vec<_>>());
            // string 5 fret 3 is C3 (48); the strings are kept
            assert_eq!(notes[0].strings, vec![5], "v{v}");
            if let crate::Content::Note { pitches, .. } = &notes[0].content {
                assert_eq!(pitches[0].midi(), 48, "v{v}");
            }
            assert_eq!(notes[1].tech, Some(crate::Tech::Hammer), "v{v}");
            assert_eq!(notes[3].text.as_deref(), Some("dolce"), "v{v}");
            if let crate::Content::Note { pitches, .. } = &notes[3].content {
                assert_eq!(pitches.len(), 2, "v{v}");
            }
            // repeat, marker, vibrato, dotted half, tie
            assert!(p.measures[0].start_repeat, "v{v}");
            assert!(p.measures[1].end_repeat >= 1, "v{v}");
            assert_eq!(p.measures[1].rehearsal.as_deref(), Some("Estrofa"), "v{v}");
            let m2 = &p.measures[1].events;
            assert_eq!(m2[0].ticks, 1440, "v{v}");
            assert_eq!(m2[0].guitar.vibrato, v >= 4, "v{v}");
            assert!(matches!(m2[0].content, crate::Content::Note { tie: true, .. }), "v{v}: the tie goes on the note it starts from");
            assert!(matches!(m2[1].content, crate::Content::Note { .. }), "v{v}");
            assert!(s.chords.iter().any(|c| c.measure == 0 && c.tick == 0), "v{v}: {:?}", s.chords);
            // a whole note in measure 3
            assert_eq!(p.measures[2].events[0].ticks, 1920, "v{v}");
        }
    }

    /// Writes the three fixtures to `samples/` (`cargo test write_gp_samples -- --ignored`).
    #[test]
    #[ignore]
    fn write_gp_samples() {
        for (v, name) in [(3u8, "prueba.gp3"), (4, "prueba.gp4"), (5, "prueba.gp5")] {
            std::fs::write(format!("../../../samples/{name}"), fixture(v)).unwrap();
        }
    }

    #[test]
    fn damaged_or_foreign_files_are_refused_with_a_reason() {
        assert!(import_gp(b"nada").is_err());
        let mut b = fixture(5);
        b.truncate(b.len() / 2);
        assert!(import_gp(&b).is_err());
        let gp6 = b"BCFZ....";
        assert!(import_gp(gp6).unwrap_err().contains("Guitar Pro"));
    }
}
