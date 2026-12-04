//! A MIDI keyboard as an input device (midir, MIT). Keys held together make a chord, which is complete when the first
//! of them is released.

use midir::{Ignore, MidiInput, MidiInputConnection};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter};

const CLIENT: &str = "NovaScore";
const FILE: &str = "midi.json";

#[derive(Debug, PartialEq, Eq)]
pub enum Out {
    /// A key went down (note, velocity) or up: to be heard.
    Down(u8, u8),
    Up(u8),
    /// Notes to write, low to high.
    Chord(Vec<u8>),
}

#[derive(Debug, Default)]
pub struct Keys {
    held: Vec<u8>,
    /// Pressed and not written yet.
    pending: Vec<u8>,
}

impl Keys {
    /// One message from the device.
    pub fn feed(&mut self, message: &[u8]) -> Vec<Out> {
        let [status, note, value] = *message else { return Vec::new() };
        if note > 127 || value > 127 {
            return Vec::new();
        }
        match status & 0xf0 {
            0x90 if value > 0 => {
                if !self.held.contains(&note) {
                    self.held.push(note);
                }
                if !self.pending.contains(&note) {
                    self.pending.push(note);
                }
                vec![Out::Down(note, value)]
            }
            // a note on without velocity is a note off
            0x80 | 0x90 => {
                self.held.retain(|&n| n != note);
                let mut out = vec![Out::Up(note)];
                if self.pending.contains(&note) {
                    let mut chord = std::mem::take(&mut self.pending);
                    chord.sort_unstable();
                    out.push(Out::Chord(chord));
                }
                out
            }
            // «all sound off» and «all notes off»
            0xb0 if note == 120 || note == 123 => {
                self.pending.clear();
                self.held.drain(..).map(Out::Up).collect()
            }
            _ => Vec::new(),
        }
    }
}

#[derive(Clone, Serialize)]
struct Key {
    note: u8,
    velocity: u8,
}

pub fn emit(app: &AppHandle, outs: Vec<Out>) {
    for out in outs {
        let _ = match out {
            Out::Down(note, velocity) => app.emit("midi-key", Key { note, velocity }),
            Out::Up(note) => app.emit("midi-key", Key { note, velocity: 0 }),
            Out::Chord(notes) => app.emit("midi-chord", notes),
        };
    }
}

/// The choice of the user: a device by name, or none. Without a stored choice the first device is used.
#[derive(Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
struct Preference {
    device: Option<String>,
}

fn preference(dir: &Path) -> Option<Preference> {
    serde_json::from_str(&std::fs::read_to_string(dir.join(FILE)).ok()?).ok()
}

pub fn remember(dir: &Path, device: Option<&str>) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let text = serde_json::to_string(&Preference { device: device.map(str::to_string) }).map_err(|e| e.to_string())?;
    std::fs::write(dir.join(FILE), text).map_err(|e| e.to_string())
}

/// Which of the devices present to open.
pub fn wanted(dir: &Path, present: &[String]) -> Option<String> {
    match preference(dir) {
        Some(p) => p.device.filter(|d| present.contains(d)),
        None => present.first().cloned(),
    }
}

pub fn devices() -> Result<Vec<String>, String> {
    let input = MidiInput::new(CLIENT).map_err(|e| e.to_string())?;
    Ok(input.ports().iter().filter_map(|p| input.port_name(p).ok()).collect())
}

/// The open device. Dropping the connection closes it.
#[derive(Default)]
pub struct Midi(pub Mutex<Option<(String, MidiInputConnection<Keys>)>>);

impl Midi {
    pub fn current(&self) -> Option<String> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|c| c.0.clone())
    }

    /// Open `name` (closing the one open before), or only close.
    pub fn open(&self, app: &AppHandle, name: Option<&str>) -> Result<(), String> {
        let mut open = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if name.is_some() && open.as_ref().map(|c| c.0.as_str()) == name && devices()?.iter().any(|d| Some(d.as_str()) == name) {
            return Ok(());
        }
        *open = None;
        let Some(name) = name else { return Ok(()) };
        let mut input = MidiInput::new(CLIENT).map_err(|e| e.to_string())?;
        input.ignore(Ignore::All);
        let port = input
            .ports()
            .into_iter()
            .find(|p| input.port_name(p).is_ok_and(|n| n == name))
            .ok_or_else(|| format!("No está el dispositivo MIDI «{name}»."))?;
        let app = app.clone();
        let connection = input
            .connect(&port, "entrada", move |_, message, keys| emit(&app, keys.feed(message)), Keys::default())
            .map_err(|e| format!("No se pudo abrir «{name}» (¿lo está usando otro programa?): {e}"))?;
        *open = Some((name.to_string(), connection));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chords(messages: &[[u8; 3]]) -> Vec<Vec<u8>> {
        let mut keys = Keys::default();
        messages.iter().flat_map(|m| keys.feed(m)).filter_map(|o| if let Out::Chord(c) = o { Some(c) } else { None }).collect()
    }

    const fn on(note: u8) -> [u8; 3] {
        [0x90, note, 80]
    }
    const fn off(note: u8) -> [u8; 3] {
        [0x80, note, 0]
    }

    #[test]
    fn keys_held_together_are_one_chord() {
        assert_eq!(chords(&[on(60), off(60), on(62), off(62)]), vec![vec![60], vec![62]]);
        assert_eq!(chords(&[on(67), on(60), on(64), off(60), off(67), off(64)]), vec![vec![60, 64, 67]]);
        // another channel, and note on without velocity as note off
        assert_eq!(chords(&[[0x93, 60, 10], [0x93, 60, 0]]), vec![vec![60]]);
        // a key kept down is not written again with what comes after
        assert_eq!(chords(&[on(48), on(60), off(60), on(62), off(62), off(48)]), vec![vec![48, 60], vec![62]]);
    }

    #[test]
    fn other_messages_and_resets_write_nothing() {
        assert_eq!(chords(&[[0xb0, 64, 127], [0xe0, 0, 64], off(60)]), Vec::<Vec<u8>>::new());
        assert_eq!(chords(&[on(60), [0xb0, 123, 0], off(60)]), Vec::<Vec<u8>>::new());
        assert!(Keys::default().feed(&[0xf8]).is_empty() && Keys::default().feed(&[0x90, 200, 1]).is_empty());
        let mut keys = Keys::default();
        assert_eq!(keys.feed(&on(60)), vec![Out::Down(60, 80)]);
        assert_eq!(keys.feed(&off(60)), vec![Out::Up(60), Out::Chord(vec![60])]);
    }

    #[test]
    fn the_stored_choice_wins_over_the_first_device() {
        let dir = std::env::temp_dir().join(format!("novascore-midi-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let present = vec!["A".to_string(), "B".to_string()];
        assert_eq!((wanted(&dir, &present), wanted(&dir, &[])), (Some("A".into()), None));
        remember(&dir, Some("B")).unwrap();
        assert_eq!((wanted(&dir, &present), wanted(&dir, &present[..1])), (Some("B".into()), None));
        remember(&dir, None).unwrap();
        assert_eq!(wanted(&dir, &present), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
