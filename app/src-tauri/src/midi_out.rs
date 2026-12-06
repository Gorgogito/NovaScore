//! Playing to a MIDI device (midir, MIT). The interface sends the messages ahead of time, each with its moment counted
//! from the start of the playback, and a thread here hands them over when they are due: the timing does not depend on
//! the timers of the web view.

use midir::{MidiOutput, MidiOutputConnection};
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::{BTreeSet, BinaryHeap};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

const CLIENT: &str = "NovaScore";
const FILE: &str = "midi-out.json";
/// A device that writes what it receives to the file in this variable: only for the interface tests.
const LOG: &str = "NOVASCORE_MIDI_OUT_LOG";
const LOG_NAME: &str = "Registro de prueba";
/// How far ahead a message may be asked for, in milliseconds.
const HORIZON: f64 = 3_600_000.0;

pub trait Sink: Send {
    fn send(&mut self, message: &[u8]) -> Result<(), String>;
}

impl Sink for MidiOutputConnection {
    fn send(&mut self, message: &[u8]) -> Result<(), String> {
        MidiOutputConnection::send(self, message).map_err(|e| e.to_string())
    }
}

struct Log(std::fs::File, Instant);

impl Sink for Log {
    fn send(&mut self, message: &[u8]) -> Result<(), String> {
        let bytes: Vec<String> = message.iter().map(u8::to_string).collect();
        writeln!(self.0, "{} {}", self.1.elapsed().as_millis(), bytes.join(" ")).map_err(|e| e.to_string())
    }
}

struct State {
    sink: Option<(String, Box<dyn Sink>)>,
    /// `(microseconds from the origin, order of arrival, message)`, the earliest first.
    queue: BinaryHeap<Reverse<(u64, u64, Vec<u8>)>>,
    origin: Instant,
    /// Of the playback in course: what an earlier one still sends is ignored.
    session: u64,
    arrived: u64,
    /// Notes held and channels written to, to leave the device quiet.
    sounding: BTreeSet<(u8, u8)>,
    used: u16,
    failed: Option<String>,
    quit: bool,
}

impl State {
    fn deliver(&mut self, message: &[u8]) {
        let Some((_, sink)) = &mut self.sink else { return };
        if let Err(e) = sink.send(message) {
            self.failed = Some(e);
        }
        let channel = message[0] & 0x0f;
        self.used |= 1 << channel;
        match (message[0] & 0xf0, message.get(2)) {
            (0x90, Some(&v)) if v > 0 => {
                self.sounding.insert((channel, message[1]));
            }
            (0x80 | 0x90, _) => {
                self.sounding.remove(&(channel, message[1]));
            }
            _ => {}
        }
    }

    /// Forget what was to come, release what sounds and the pedal.
    fn silence(&mut self) {
        self.queue.clear();
        for (channel, note) in std::mem::take(&mut self.sounding) {
            self.deliver(&[0x80 | channel, note, 0]);
        }
        let used = self.used;
        for channel in (0..16).filter(|c| used & (1 << c) != 0) {
            self.deliver(&[0xb0 | channel, 64, 0]);
            self.deliver(&[0xb0 | channel, 123, 0]);
            // a bend left half way would detune what is played next
            self.deliver(&[0xe0 | channel, 0, 64]);
        }
        self.used = 0;
    }
}

struct Shared {
    state: Mutex<State>,
    changed: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn run(&self) {
        let mut state = self.lock();
        while !state.quit {
            let Some(Reverse((at, ..))) = state.queue.peek() else {
                state = self.changed.wait(state).unwrap_or_else(|e| e.into_inner());
                continue;
            };
            let due = state.origin + Duration::from_micros(*at);
            let now = Instant::now();
            if due <= now {
                if let Some(Reverse((.., message))) = state.queue.pop() {
                    state.deliver(&message);
                }
                continue;
            }
            // in short naps: `sleep` is precise on Windows, the wait of a condition variable is not
            drop(state);
            std::thread::sleep((due - now).min(Duration::from_millis(2)));
            state = self.lock();
        }
    }
}

/// A channel message of two or three bytes; nothing else is passed on to a device.
fn valid(message: &[u8]) -> bool {
    let Some((&status, data)) = message.split_first() else { return false };
    let length = match status & 0xf0 {
        0x80 | 0x90 | 0xa0 | 0xb0 | 0xe0 => 2,
        0xc0 | 0xd0 => 1,
        _ => return false,
    };
    data.len() == length && data.iter().all(|&b| b < 128)
}

pub struct Output {
    shared: Arc<Shared>,
}

impl Default for Output {
    fn default() -> Self {
        let state = State { sink: None, queue: BinaryHeap::new(), origin: Instant::now(), session: 0, arrived: 0, sounding: BTreeSet::new(), used: 0, failed: None, quit: false };
        let shared = Arc::new(Shared { state: Mutex::new(state), changed: Condvar::new() });
        let worker = shared.clone();
        std::thread::spawn(move || worker.run());
        Output { shared }
    }
}

impl Drop for Output {
    fn drop(&mut self) {
        let mut state = self.shared.lock();
        state.silence();
        state.quit = true;
        self.shared.changed.notify_all();
    }
}

impl Output {
    pub fn current(&self) -> Option<String> {
        self.shared.lock().sink.as_ref().map(|s| s.0.clone())
    }

    /// Use this destination (or none), leaving the one before quiet.
    pub fn connect(&self, sink: Option<(String, Box<dyn Sink>)>) {
        let mut state = self.shared.lock();
        state.silence();
        state.sink = sink;
        state.failed = None;
    }

    /// Open the device `name` (closing the one open before), or only close.
    pub fn open(&self, name: Option<&str>) -> Result<(), String> {
        // closed first: some drivers do not open a port twice
        self.connect(None);
        let Some(name) = name else { return Ok(()) };
        let sink: Box<dyn Sink> = match std::env::var_os(LOG).filter(|_| name == LOG_NAME) {
            Some(file) => Box::new(Log(std::fs::File::create(PathBuf::from(file)).map_err(|e| e.to_string())?, Instant::now())),
            None => {
                let output = MidiOutput::new(CLIENT).map_err(|e| e.to_string())?;
                let port = output.ports().into_iter().find(|p| output.port_name(p).is_ok_and(|n| n == name)).ok_or_else(|| format!("No está el dispositivo MIDI «{name}»."))?;
                Box::new(output.connect(&port, "salida").map_err(|e| format!("No se pudo abrir «{name}» (¿lo está usando otro programa?): {e}"))?)
            }
        };
        self.connect(Some((name.to_string(), sink)));
        Ok(())
    }

    /// A playback begins now: gives its number.
    pub fn start(&self) -> Result<u64, String> {
        let mut state = self.shared.lock();
        if state.sink.is_none() {
            return Err("No hay salida MIDI abierta.".into());
        }
        state.silence();
        state.failed = None;
        state.origin = Instant::now();
        state.session += 1;
        Ok(state.session)
    }

    /// Messages of a playback, each with the milliseconds from its start. Fails if the device stopped taking them.
    pub fn send(&self, session: u64, messages: Vec<(f64, Vec<u8>)>) -> Result<(), String> {
        let mut state = self.shared.lock();
        if session != state.session {
            return Ok(());
        }
        for (at, message) in messages {
            if !valid(&message) || !(0.0..=HORIZON).contains(&at.max(0.0)) {
                return Err("mensaje MIDI no válido".into());
            }
            state.arrived += 1;
            let order = state.arrived;
            state.queue.push(Reverse(((at.max(0.0) * 1000.0) as u64, order, message)));
        }
        self.shared.changed.notify_all();
        match state.failed.take() {
            Some(e) => Err(format!("El dispositivo MIDI no responde: {e}")),
            None => Ok(()),
        }
    }

    /// The playback `session` ends here, unless another one has taken its place.
    pub fn stop(&self, session: u64) {
        let mut state = self.shared.lock();
        if session == state.session {
            state.session += 1;
            state.silence();
        }
    }

    pub fn silence(&self) {
        self.shared.lock().silence();
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Preference {
    device: Option<String>,
}

pub fn remember(dir: &Path, device: Option<&str>) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let text = serde_json::to_string(&Preference { device: device.map(str::to_string) }).map_err(|e| e.to_string())?;
    std::fs::write(dir.join(FILE), text).map_err(|e| e.to_string())
}

/// The device chosen before. None until the user chooses one: playback uses the built-in sound.
pub fn chosen(dir: &Path) -> Option<String> {
    serde_json::from_str::<Preference>(&std::fs::read_to_string(dir.join(FILE)).ok()?).ok()?.device
}

pub fn devices() -> Result<Vec<String>, String> {
    let output = MidiOutput::new(CLIENT).map_err(|e| e.to_string())?;
    let mut names: Vec<String> = output.ports().iter().filter_map(|p| output.port_name(p).ok()).collect();
    if std::env::var_os(LOG).is_some() {
        names.push(LOG_NAME.into());
    }
    Ok(names)
}

#[cfg(test)]
mod tests {
    use super::*;

    type Received = Arc<Mutex<Vec<(Instant, Vec<u8>)>>>;
    struct Fake(Received);
    impl Sink for Fake {
        fn send(&mut self, message: &[u8]) -> Result<(), String> {
            self.0.lock().unwrap().push((Instant::now(), message.to_vec()));
            Ok(())
        }
    }

    fn fake() -> (Output, Received) {
        let output = Output::default();
        let received: Received = Default::default();
        output.connect(Some(("fake".into(), Box::new(Fake(received.clone())))));
        (output, received)
    }

    fn messages(received: &Received) -> Vec<Vec<u8>> {
        received.lock().unwrap().iter().map(|m| m.1.clone()).collect()
    }

    #[test]
    fn messages_go_out_when_they_are_due_and_in_order() {
        let (output, received) = fake();
        let start = Instant::now();
        let session = output.start().unwrap();
        // sent out of order, two of them at the same moment
        output.send(session, vec![(150.0, vec![0x80, 60, 0]), (50.0, vec![0xc0, 73]), (50.0, vec![0x90, 60, 90]), (100.0, vec![0xb0, 7, 90])]).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(messages(&received), [vec![0xc0, 73], vec![0x90, 60, 90], vec![0xb0, 7, 90], vec![0x80, 60, 0]]);
        for ((at, _), due) in received.lock().unwrap().iter().zip([50u64, 50, 100, 150]) {
            let late = at.duration_since(start).as_millis() as i64 - due as i64;
            assert!((0..40).contains(&late), "due at {due} ms, {late} ms late");
        }
    }

    #[test]
    fn stopping_releases_the_notes_and_forgets_the_rest() {
        let (output, received) = fake();
        let session = output.start().unwrap();
        output.send(session, vec![(0.0, vec![0x92, 64, 90]), (5000.0, vec![0x92, 65, 90])]).unwrap();
        std::thread::sleep(Duration::from_millis(60));
        output.stop(session);
        assert_eq!(messages(&received), [vec![0x92, 64, 90], vec![0x82, 64, 0], vec![0xb2, 64, 0], vec![0xb2, 123, 0], vec![0xe2, 0, 64]]);
        // what the stopped playback still sends is ignored, and its stop does not touch the next one
        output.send(session, vec![(0.0, vec![0x90, 70, 90])]).unwrap();
        let next = output.start().unwrap();
        output.stop(session);
        output.send(next, vec![(0.0, vec![0x90, 72, 90])]).unwrap();
        std::thread::sleep(Duration::from_millis(60));
        assert_eq!(messages(&received).last(), Some(&vec![0x90, 72, 90]));
        assert_eq!(messages(&received).len(), 6);
    }

    #[test]
    fn only_channel_messages_are_passed_on() {
        let (output, received) = fake();
        let session = output.start().unwrap();
        for bad in [vec![0xf0, 1, 2], vec![0x90, 200, 1], vec![0x90, 60], vec![60, 60, 60], vec![]] {
            assert!(output.send(session, vec![(0.0, bad.clone())]).is_err(), "{bad:?}");
        }
        assert!(output.send(session, vec![(1e12, vec![0x90, 60, 1])]).is_err());
        std::thread::sleep(Duration::from_millis(40));
        assert!(messages(&received).is_empty());
        output.connect(None);
        assert!(output.start().is_err() && output.current().is_none());
    }

    #[test]
    fn no_device_is_used_until_one_is_chosen() {
        let dir = std::env::temp_dir().join(format!("novascore-midiout-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(chosen(&dir), None);
        remember(&dir, Some("Modulo")).unwrap();
        assert_eq!(chosen(&dir), Some("Modulo".into()));
        remember(&dir, None).unwrap();
        assert_eq!(chosen(&dir), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
