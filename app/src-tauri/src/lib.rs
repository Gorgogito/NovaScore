mod audio;
mod deskew;
mod midi_in;
mod midi_out;
mod omr;
mod images;
mod pdf;
mod recent;
mod recovery;

use nova_core::pitches::PitchEdit;
use nova_core::clipboard::{Clip, Pasted};
use nova_core::io::{self, PedalEvent, Sound};
use nova_core::selection::{EventRef, VoiceSpan};
use nova_core::{Artic, Barline, Clef, Document, Dynamic, EditError, Jump, Marker, PartUpdate, Pitch, Score, SpPos, Spanner, SpannerKind, Syllabic, TimeSig};
use serde::Serialize;
use std::sync::Mutex;
use tauri::{Emitter, Manager, State};

struct AppState(Mutex<Document>);

/// What was copied. It is not part of the document: it survives opening another score.
struct Clipboard(Mutex<Option<Clip>>);

type Res = Result<Score, String>;

fn lock<'a>(s: &'a State<AppState>) -> std::sync::MutexGuard<'a, Document> {
    s.0.lock().unwrap_or_else(|e| e.into_inner())
}

#[tauri::command]
fn get_score(state: State<AppState>) -> Score {
    lock(&state).score.clone()
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
fn new_score(state: State<AppState>, title: String, composer: Option<String>, num: u32, den: u32, fifths: i8, measures: usize, parts: Option<Vec<nova_core::groups::NewPart>>, groups: Option<Vec<nova_core::groups::NewGroup>>) -> Result<Score, String> {
    if num == 0 || num > 32 || !matches!(den, 1 | 2 | 4 | 8 | 16) {
        return Err("invalid time signature".into());
    }
    let mut doc = lock(&state);
    let (time, fifths, measures) = (TimeSig { num, den }, fifths.clamp(-7, 7), measures.clamp(1, 500));
    // without a list of instruments: a piano
    let mut score = match parts {
        Some(parts) => Score::new_ensemble(title.trim(), time, fifths, measures, &parts, &groups.unwrap_or_default()).map_err(|e| e.to_string())?,
        None => Score::new_piano(title.trim(), time, fifths, measures),
    };
    score.composer = composer.unwrap_or_default().trim().to_string();
    doc.replace(score);
    Ok(doc.score.clone())
}

#[derive(Serialize)]
struct Entered {
    score: Score,
    measure: usize,
    start: u32,
}

fn check_pitch(step: u8, alter: i8) -> Result<(), String> {
    if step > 6 || !(-2..=2).contains(&alter) {
        return Err("invalid pitch".into());
    }
    Ok(())
}

/// Enter a note (notes crossing the barline are split and tied) and return the next cursor.
#[tauri::command]
fn enter_note(state: State<AppState>, part: usize, voice: usize, measure: usize, start: u32, ticks: u32, step: u8, alter: i8, octave: i8) -> Result<Entered, String> {
    check_pitch(step, alter)?;
    let mut doc = lock(&state);
    let (m, s) = doc
        .edit(|s| s.put_note(part, voice, measure, start, ticks, vec![Pitch { step, alter, octave }]))
        .map_err(|e| e.to_string())?;
    Ok(Entered { score: doc.score.clone(), measure: m, start: s })
}

#[tauri::command]
fn add_pitch(state: State<AppState>, part: usize, voice: usize, measure: usize, start: u32, step: u8, alter: i8, octave: i8) -> Res {
    check_pitch(step, alter)?;
    let mut doc = lock(&state);
    doc.edit(|s| s.add_pitch(part, voice, measure, start, Pitch { step, alter, octave })).map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

#[tauri::command]
fn toggle_tie(state: State<AppState>, part: usize, voice: usize, measure: usize, start: u32) -> Res {
    let mut doc = lock(&state);
    doc.edit(|s| s.toggle_tie(part, voice, measure, start)).map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

/// Set the dynamic marking that starts at an event; `None` (or the same marking) clears it.
#[tauri::command]
fn set_dynamic(state: State<AppState>, part: usize, voice: usize, measure: usize, start: u32, dynamic: Option<String>) -> Res {
    let d = match dynamic {
        Some(name) => Some(Dynamic::from_name(&name).ok_or("unknown dynamic")?),
        None => None,
    };
    let mut doc = lock(&state);
    doc.edit(|s| s.set_dynamic(part, voice, measure, start, d)).map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

/// Set the figured bass under the note at an event (empty text removes it).
#[tauri::command]
fn set_figures(state: State<AppState>, part: usize, voice: usize, measure: usize, start: u32, text: String) -> Res {
    let mut doc = lock(&state);
    doc.edit(|s| s.set_figures(part, voice, measure, start, &text)).map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

/// Set the fingerings of the note or chord at an event (empty text removes them).
#[tauri::command]
fn set_fingering(state: State<AppState>, part: usize, voice: usize, measure: usize, start: u32, text: String) -> Res {
    let mut doc = lock(&state);
    doc.edit(|s| s.set_fingering(part, voice, measure, start, &text)).map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

/// Set the staff text that starts at an event (empty text removes it).
#[tauri::command]
fn set_text(state: State<AppState>, part: usize, voice: usize, measure: usize, start: u32, text: String) -> Res {
    let mut doc = lock(&state);
    doc.edit(|s| s.set_text(part, voice, measure, start, &text)).map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

/// Set one of the texts of an event: on its staff, for the whole system or an expression (empty removes it).
#[tauri::command]
fn set_text_of(state: State<AppState>, part: usize, voice: usize, measure: usize, start: u32, kind: nova_core::engraving::TextKind, text: String) -> Res {
    let mut doc = lock(&state);
    doc.edit(|s| s.set_text_of(part, voice, measure, start, kind, &text)).map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

/// Move, reshape, hide or colour elements by hand.
#[tauri::command]
fn set_adjust(state: State<AppState>, items: Vec<nova_core::adjust::Item>, patch: nova_core::adjust::Patch, view: Option<usize>) -> Res {
    let mut doc = lock(&state);
    doc.edit(|s| s.set_adjust_in(view, &items, patch)).map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

/// Put, change or (empty text) remove the rehearsal mark of a measure.
#[tauri::command]
fn set_rehearsal(state: State<AppState>, measure: usize, text: String) -> Res {
    let mut doc = lock(&state);
    doc.edit(|s| s.set_rehearsal(measure, &text)).map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

/// Paper, margins and staff size (`null`: NovaScore's own).
#[tauri::command]
fn set_page(state: State<AppState>, page: Option<nova_core::page::PageSetup>) -> Res {
    let mut doc = lock(&state);
    doc.edit(|s| s.set_page(page)).map_err(|_| "Los márgenes no dejan sitio para la música.".to_string())?;
    Ok(doc.score.clone())
}

/// Put or take away a system or page break after a measure.
#[tauri::command]
fn toggle_break(state: State<AppState>, measure: usize, kind: nova_core::page::LayoutBreak, view: Option<usize>) -> Res {
    let mut doc = lock(&state);
    doc.edit(|s| match view {
        Some(part) => s.toggle_part_break(part, measure, kind),
        None => s.toggle_break(measure, kind),
    })
    .map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

/// What the part of an instrument has of its own: name, page and multimeasure rests.
#[tauri::command]
fn set_part_layout(state: State<AppState>, part: usize, layout: nova_core::page::PartLayout) -> Res {
    let mut doc = lock(&state);
    doc.edit(|s| s.set_part_layout(part, layout)).map_err(|_| "Los márgenes no dejan sitio para la música.".to_string())?;
    Ok(doc.score.clone())
}

/// Which measure numbers are printed.
#[tauri::command]
fn set_numbering(state: State<AppState>, kind: String) -> Res {
    let n = nova_core::engraving::Numbering::from_name(&kind).ok_or("unknown numbering")?;
    let mut doc = lock(&state);
    doc.edit(|s| {
        s.numbering = Some(n);
        Ok::<(), EditError>(())
    })
    .map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

/// Stem direction of the selected notes ("up", "down"; anything else leaves it automatic).
#[tauri::command]
fn set_stem(state: State<AppState>, events: Vec<EventRef>, dir: Option<String>) -> Res {
    let dir = dir.as_deref().and_then(nova_core::engraving::StemDir::from_name);
    let mut doc = lock(&state);
    doc.edit(|s| s.set_stem(&events, dir)).map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

/// Beaming of the selected notes ("begin", "mid", "none"; anything else leaves it automatic).
#[tauri::command]
fn set_beam(state: State<AppState>, events: Vec<EventRef>, mode: Option<String>) -> Res {
    let mode = mode.as_deref().and_then(nova_core::engraving::BeamMode::from_name);
    let mut doc = lock(&state);
    doc.edit(|s| s.set_beam(&events, mode)).map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

/// Pin a note of a chord to a string (1 = highest; 0 = automatic) in tablature.
#[tauri::command]
fn set_string(state: State<AppState>, part: usize, voice: usize, measure: usize, start: u32, midi: i32, string: u8) -> Res {
    let mut doc = lock(&state);
    doc.edit(|s| s.set_string(part, voice, measure, start, midi, string)).map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

/// Guitar technique on a note of a tablature part (the same one again removes it).
#[tauri::command]
fn set_tech(state: State<AppState>, part: usize, voice: usize, measure: usize, start: u32, tech: Option<nova_core::Tech>) -> Res {
    let mut doc = lock(&state);
    doc.edit(|s| s.set_tech(part, voice, measure, start, tech)).map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

/// Set (or clear when `end_measure` is `None`) the end of the melisma line of a verse's syllable.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
fn set_lyric_extend(state: State<AppState>, part: usize, voice: usize, measure: usize, start: u32, verse: u8, end_measure: Option<usize>, end_tick: u32) -> Res {
    let end = end_measure.map(|m| SpPos { measure: m, tick: end_tick });
    let mut doc = lock(&state);
    doc.edit(|s| s.set_lyric_extend(part, voice, measure, start, verse, end)).map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

/// Set the lyric syllable of a verse on a note (empty text removes it). `syllabic`: single|begin|middle|end.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
fn set_lyric(state: State<AppState>, part: usize, voice: usize, measure: usize, start: u32, verse: u8, text: String, syllabic: String) -> Res {
    let syl = match syllabic.as_str() {
        "single" => Syllabic::Single,
        "begin" => Syllabic::Begin,
        "middle" => Syllabic::Middle,
        "end" => Syllabic::End,
        _ => return Err("unknown syllabic".into()),
    };
    let mut doc = lock(&state);
    doc.edit(|s| s.set_lyric(part, voice, measure, start, verse, &text, syl)).map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

/// Toggle an articulation on the notes between two positions (inclusive).
#[tauri::command]
#[allow(clippy::too_many_arguments)]
fn toggle_articulation(state: State<AppState>, part: usize, voice: usize, start_measure: usize, start_tick: u32, end_measure: usize, end_tick: u32, kind: String) -> Res {
    let a = Artic::from_name(&kind).ok_or("unknown articulation")?;
    let mut doc = lock(&state);
    doc.edit(|s| {
        s.toggle_articulation(part, voice, SpPos { measure: start_measure, tick: start_tick }, SpPos { measure: end_measure, tick: end_tick }, a).map(|_| ())
    })
    .map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

/// Toggle the repeat sign at the start (`start`) or end of a measure.
#[tauri::command]
fn toggle_repeat(state: State<AppState>, measure: usize, start: bool) -> Res {
    let mut doc = lock(&state);
    doc.edit(|s| s.toggle_repeat(measure, start)).map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

/// Add or remove a segno, coda, "To Coda" or fine marker on a measure.
#[tauri::command]
fn toggle_marker(state: State<AppState>, measure: usize, marker: Marker) -> Res {
    let mut doc = lock(&state);
    doc.edit(|s| s.toggle_marker(measure, marker)).map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

/// Set the D.C./D.S. jump at the end of a measure (the same one again, or `None`, removes it).
#[tauri::command]
fn set_jump(state: State<AppState>, measure: usize, jump: Option<Jump>) -> Res {
    let mut doc = lock(&state);
    doc.edit(|s| s.set_jump(measure, jump)).map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

/// Add a slur or hairpin between two positions, or remove it if it already exists.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
fn toggle_spanner(state: State<AppState>, part: usize, kind: String, voice: u8, start_measure: usize, start_tick: u32, end_measure: usize, end_tick: u32, endings: Option<u8>) -> Res {
    let kind = match kind.as_str() {
        "slur" => SpannerKind::Slur,
        "crescendo" => SpannerKind::Crescendo,
        "decrescendo" => SpannerKind::Decrescendo,
        "ottava8va" => SpannerKind::Ottava8va,
        "ottava8vb" => SpannerKind::Ottava8vb,
        "ottava15ma" => SpannerKind::Ottava15ma,
        "ottava15mb" => SpannerKind::Ottava15mb,
        "pedal" => SpannerKind::Pedal,
        "trill" => SpannerKind::Trill,
        "ritardando" => SpannerKind::Ritardando,
        "accelerando" => SpannerKind::Accelerando,
        "volta" => SpannerKind::Volta,
        _ => return Err("unknown spanner kind".into()),
    };
    let sp = Spanner { kind, voice, start: SpPos { measure: start_measure, tick: start_tick }, end: SpPos { measure: end_measure, tick: end_tick }, endings: endings.unwrap_or(0), adjust: Default::default(), part_adjust: Default::default() };
    let mut doc = lock(&state);
    doc.edit(|s| s.toggle_spanner(part, sp).map(|_| ())).map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

/// Remove the slurs and hairpins of a voice that overlap a range.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
fn remove_spanners(state: State<AppState>, part: usize, voice: usize, start_measure: usize, start_tick: u32, end_measure: usize, end_tick: u32) -> Res {
    let mut doc = lock(&state);
    doc.edit(|s| {
        s.remove_spanners_in(part, voice, SpPos { measure: start_measure, tick: start_tick }, SpPos { measure: end_measure, tick: end_tick }).map(|_| ())
    })
    .map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

/// Bracket the instruments from one staff to another as a family, or (`null`) undo the family of `first`.
#[tauri::command]
fn set_group(state: State<AppState>, first: usize, last: usize, group: Option<nova_core::groups::Group>) -> Res {
    let mut doc = lock(&state);
    doc.edit(|s| s.set_group(first, last, group)).map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

/// What is shown: concert pitch, and whether instruments that only rest are left out of a system.
#[tauri::command]
fn set_view(state: State<AppState>, concert_pitch: bool, hide_empty: bool, hide_in_first: bool) -> Res {
    let mut doc = lock(&state);
    doc.edit(|s| {
        (s.concert_pitch, s.hide_empty, s.hide_in_first) = (concert_pitch, hide_empty, hide_in_first);
        Ok::<_, EditError>(())
    })
    .map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

/// Another instrument for a part from a measure on, or (`null`) no change at that measure.
#[tauri::command]
fn set_instrument_change(state: State<AppState>, part: usize, measure: usize, change: Option<nova_core::instruments::InstrumentChange>) -> Res {
    let mut doc = lock(&state);
    doc.edit(|s| s.set_instrument_change(part, measure, change)).map_err(|_| "No se puede cambiar de instrumento ahí (el primer compás usa el del pentagrama; percusión y tablatura no cambian).".to_string())?;
    Ok(doc.score.clone())
}

/// Write the selected notes on the staff above or below of their instrument.
#[tauri::command]
fn move_to_staff(state: State<AppState>, refs: Vec<EventRef>, up: bool) -> Res {
    let mut doc = lock(&state);
    doc.edit(|s| s.move_to_staff(&refs, up)).map_err(|_| "No se puede: solo se pasa a otro pentagrama del mismo instrumento (piano, órgano, arpa).".to_string())?;
    Ok(doc.score.clone())
}

#[tauri::command]
fn move_instrument(state: State<AppState>, part: usize, up: bool) -> Res {
    let mut doc = lock(&state);
    doc.edit(|s| s.move_instrument(part, up)).map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

#[tauri::command]
fn add_part(state: State<AppState>, name: String, staves: Vec<Clef>, program: u8, percussion: bool, transpose: Option<nova_core::Transpose>, tuning: Option<Vec<u8>>) -> Res {
    if staves.is_empty() || staves.len() > 4 {
        return Err("invalid number of staves".into());
    }
    let mut doc = lock(&state);
    doc.edit(|s| {
        let i = s.add_instrument(&name, &staves, program, percussion);
        for p in &mut s.parts[i..] {
            p.transpose = transpose;
        }
        if staves.len() == 1 {
            s.parts[i].tuning = tuning.filter(|t| !t.is_empty() && t.len() <= 8);
        }
        Ok(())
    })
    .map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

#[tauri::command]
fn set_joined(state: State<AppState>, part: usize, joined: bool) -> Res {
    let mut doc = lock(&state);
    doc.edit(|s| s.set_joined(part, joined)).map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

#[tauri::command]
fn remove_part(state: State<AppState>, part: usize) -> Res {
    let mut doc = lock(&state);
    doc.edit(|s| s.remove_part(part)).map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

#[tauri::command]
fn set_guitar(state: State<AppState>, part: usize, tuning: Option<Vec<u8>>, capo: u8, keep_frets: bool) -> Res {
    let mut doc = lock(&state);
    doc.edit(|s| s.set_guitar(part, tuning, capo, keep_frets)).map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

#[tauri::command]
fn update_part(state: State<AppState>, part: usize, update: PartUpdate) -> Res {
    let mut doc = lock(&state);
    doc.edit(|s| s.update_part(part, update)).map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

#[tauri::command]
fn export_pdf(state: State<AppState>, path: String, svgs: Vec<String>) -> Result<(), String> {
    // the paper of the open score (a part of it is printed on the same)
    let paper = lock(&state).score.page.map(|p| (p.width, p.height));
    let bytes = pdf::svgs_to_pdf(&svgs, paper)?;
    std::fs::write(path, bytes).map_err(|e| e.to_string())
}

/// One PNG or SVG file per page, by the extension of `path`. With several pages the files are numbered, and the ones
/// that already exist are only replaced with `overwrite` (the dialog asked about the chosen name only): without it
/// nothing is written and their names come back.
#[tauri::command]
fn export_images(state: State<AppState>, path: String, svgs: Vec<String>, dpi: u32, overwrite: bool) -> Result<Vec<String>, String> {
    let paper = lock(&state).score.page.map(|p| (p.width, p.height));
    let chosen = std::path::Path::new(&path);
    if !overwrite && svgs.len() > 1 {
        let taken: Vec<String> = (0..svgs.len()).map(|n| images::page_file(chosen, n, svgs.len())).filter(|f| f.exists()).map(|f| f.to_string_lossy().into_owned()).collect();
        if !taken.is_empty() {
            return Ok(taken);
        }
    }
    for (file, bytes) in images::pictures(chosen, &svgs, paper, dpi)? {
        write_whole(&file, &bytes).map_err(|e| format!("No se pudo escribir {}: {e}", file.display()))?;
    }
    Ok(Vec::new())
}

/// A video made by the interface (MP4 or WebM): same way as the audio.
#[tauri::command]
fn write_video(request: tauri::ipc::Request<'_>) -> Result<(), String> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else { return Err("faltan los datos".into()) };
    let header = request.headers().get("path").and_then(|v| v.to_str().ok()).ok_or("falta la ruta")?;
    let path = percent_encoding::percent_decode_str(header).decode_utf8().map_err(|e| e.to_string())?;
    let lower = path.to_lowercase();
    let webm = lower.ends_with(".webm") && bytes.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]);
    let mp4 = lower.ends_with(".mp4") && bytes.len() > 8 && &bytes[4..8] == b"ftyp";
    if !webm && !mp4 {
        return Err("Solo se escribe vídeo .mp4 o .webm".into());
    }
    write_whole(std::path::Path::new(path.as_ref()), bytes).map_err(|e| format!("No se pudo escribir el vídeo: {e}"))
}

/// Audio made by the interface: the bytes are the body of the request and the file comes in the `path` header.
#[tauri::command]
fn write_wav(request: tauri::ipc::Request<'_>) -> Result<(), String> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else { return Err("faltan los datos".into()) };
    let header = request.headers().get("path").and_then(|v| v.to_str().ok()).ok_or("falta la ruta")?;
    let path = percent_encoding::percent_decode_str(header).decode_utf8().map_err(|e| e.to_string())?;
    if !path.to_lowercase().ends_with(".wav") || !bytes.starts_with(b"RIFF") {
        return Err("Solo se escribe audio .wav".into());
    }
    write_whole(std::path::Path::new(path.as_ref()), bytes).map_err(|e| format!("No se pudo escribir el audio: {e}"))
}

/// Path from `NOVASCORE_EXPORT_PDF`: when set, the app exports the open score to PDF and quits.
#[tauri::command]
fn startup_export() -> Option<String> {
    std::env::var("NOVASCORE_EXPORT_PDF").ok().filter(|s| !s.is_empty())
}

/// Part from `NOVASCORE_EXPORT_PART` (an index from 0): with `NOVASCORE_EXPORT_PDF`, export only that part, as the part
/// is printed (runs of rests grouped). Used to check the drawing without interaction.
#[tauri::command]
fn startup_export_part() -> Option<usize> {
    std::env::var("NOVASCORE_EXPORT_PART").ok().and_then(|s| s.trim().parse().ok())
}

#[tauri::command]
fn quit(app: tauri::AppHandle) {
    app.exit(0);
}

#[derive(Serialize)]
struct Playback {
    sounds: Vec<Sound>,
    /// MIDI channel of every part.
    channels: Vec<u8>,
    /// Sustain pedal presses and releases.
    pedals: Vec<PedalEvent>,
    /// Pitch wheel movements of guitar bends and vibrato.
    bends: Vec<nova_core::guitar::BendEvent>,
    /// Changes of sound of the parts that change instrument.
    programs: Vec<io::ProgramEvent>,
    /// Measures in the order they are played (repeats unfolded).
    order: Vec<usize>,
    /// Tempo along the playing time: (tick, quarter notes per minute).
    tempos: Vec<(u32, u32)>,
}

#[tauri::command]
fn get_sounds(state: State<AppState>) -> Playback {
    let doc = lock(&state);
    Playback { sounds: io::audible_sounds(&doc.score), channels: doc.score.midi_channels(), pedals: io::audible_pedals(&doc.score), bends: nova_core::guitar::audible_bends(&doc.score), programs: io::programs(&doc.score), order: doc.score.playback_order(), tempos: doc.score.tempo_map() }
}

/// Save as MuseScore 4: a `.mscz` archive, or a bare `.mscx` when the path ends in `.mscx`.
#[tauri::command]
fn export_mscz(state: State<AppState>, path: String) -> Result<(), String> {
    let doc = lock(&state);
    let lower = path.to_lowercase();
    if lower.ends_with(".mscx") {
        return std::fs::write(&path, nova_core::mscx_write::export_mscx(&doc.score)).map_err(|e| e.to_string());
    }
    let stem = std::path::Path::new(&path).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let bytes = nova_core::mscx_write::export_mscz(&doc.score, &stem)?;
    std::fs::write(&path, bytes).map_err(|e| e.to_string())
}

#[tauri::command]
fn export_midi(state: State<AppState>, path: String) -> Result<(), String> {
    std::fs::write(path, io::export_midi(&lock(&state).score)).map_err(|e| e.to_string())
}

#[tauri::command]
fn export_musicxml(state: State<AppState>, path: String) -> Result<(), String> {
    std::fs::write(path, io::export_musicxml(&lock(&state).score)).map_err(|e| e.to_string())
}

#[derive(Serialize)]
struct Imported {
    score: Score,
    warnings: Vec<String>,
}

/// Reconocimiento óptico lanzado desde la línea de órdenes (`novascore.exe partitura.pdf`): corre en segundo plano
/// mientras se abre la ventana.
enum Startup {
    None,
    Running(String),
    Done(Result<Imported, String>),
}
static STARTUP: Mutex<Startup> = Mutex::new(Startup::None);

#[derive(Serialize)]
struct StartupState {
    /// `none`, `running` o `done`.
    state: &'static str,
    name: Option<String>,
    imported: Option<Imported>,
    error: Option<String>,
}

/// Estado del reconocimiento de arranque; al entregar el resultado se olvida.
#[tauri::command]
fn omr_startup() -> StartupState {
    let mut st = STARTUP.lock().unwrap_or_else(|e| e.into_inner());
    match std::mem::replace(&mut *st, Startup::None) {
        Startup::None => StartupState { state: "none", name: None, imported: None, error: None },
        Startup::Running(name) => {
            *st = Startup::Running(name.clone());
            StartupState { state: "running", name: Some(name), imported: None, error: None }
        }
        Startup::Done(Ok(i)) => StartupState { state: "done", name: None, imported: Some(i), error: None },
        Startup::Done(Err(e)) => StartupState { state: "done", name: None, imported: None, error: Some(e) },
    }
}

/// Si el primer argumento es un PDF o una imagen, lanza el reconocimiento en un hilo y avisa a la interfaz al terminar.
fn start_omr_from_args(app: &tauri::AppHandle) {
    let Some(path) = std::env::args().nth(1).filter(|p| omr::is_omr_path(p)) else { return };
    let name = std::path::Path::new(&path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.clone());
    *STARTUP.lock().unwrap_or_else(|e| e.into_inner()) = Startup::Running(name);
    let app = app.clone();
    std::thread::spawn(move || {
        let result = omr::recognize(&models_dir(&app), &path, None).map(|r| {
            let state = app.state::<AppState>();
            let mut doc = lock(&state);
            doc.replace(r.score);
            Imported { score: doc.score.clone(), warnings: r.warnings }
        });
        *STARTUP.lock().unwrap_or_else(|e| e.into_inner()) = Startup::Done(result);
        let _ = app.emit("omr-finished", ());
    });
}

#[tauri::command]
fn import_mscz(state: State<AppState>, path: String) -> Result<Imported, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let r = nova_core::mscx::import_mscz(&bytes)?;
    let mut doc = lock(&state);
    doc.replace(r.score);
    Ok(Imported { score: doc.score.clone(), warnings: r.warnings })
}

#[tauri::command]
fn import_midi(state: State<AppState>, path: String) -> Result<Imported, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let r = io::import_midi(&bytes)?;
    let mut doc = lock(&state);
    doc.replace(r.score);
    Ok(Imported { score: doc.score.clone(), warnings: r.warnings })
}

/// Transcribe an audio file (Basic Pitch) into a new score. The heavy work runs on a worker
/// thread and outside the document lock so the window stays responsive.
/// Carpeta de modelos de IA descargados (dentro de los datos de la app).
fn models_dir(app: &tauri::AppHandle) -> std::path::PathBuf {
    app.path().app_data_dir().unwrap_or_else(|_| std::path::PathBuf::from(".")).join("modelos")
}

/// ¿Está el modelo de piano de alta precisión? Devuelve su ruta si existe.
#[tauri::command]
fn piano_model_status(app: tauri::AppHandle) -> Option<String> {
    let p = audio::piano_model_path(&models_dir(&app));
    p.is_file().then(|| p.display().to_string())
}

/// Bandera de cancelación de la descarga en curso.
static PIANO_CANCEL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Descarga el modelo de piano (hilo aparte). Emite `piano-download` con `{done, total}` en bytes.
#[tauri::command]
async fn download_piano_model(app: tauri::AppHandle) -> Result<String, String> {
    let dest = audio::piano_model_path(&models_dir(&app));
    let handle = app.clone();
    let d = dest.clone();
    PIANO_CANCEL.store(false, std::sync::atomic::Ordering::Relaxed);
    tauri::async_runtime::spawn_blocking(move || {
        audio::download_verified(audio::PIANO_URL, &d, audio::PIANO_SHA256, audio::PIANO_SIZE, &PIANO_CANCEL, |done, total| {
            let _ = handle.emit("piano-download", serde_json::json!({ "done": done, "total": total }));
        })
    })
    .await
    .map_err(|e| format!("La descarga se interrumpió: {e}"))??;
    Ok(dest.display().to_string())
}

/// Cancela la descarga del modelo de piano en curso (no deja archivos a medias).
#[tauri::command]
fn cancel_piano_download() {
    PIANO_CANCEL.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// Borra el modelo de piano instalado (libera 98 MB; se puede volver a descargar).
#[tauri::command]
fn delete_piano_model(app: tauri::AppHandle) -> Result<(), String> {
    audio::delete_piano_model(&models_dir(&app))
}

#[tauri::command]
async fn import_audio(app: tauri::AppHandle, state: State<'_, AppState>, path: String, options: audio::AudioImportOptions) -> Result<Imported, String> {
    let models = models_dir(&app);
    let r = tauri::async_runtime::spawn_blocking(move || audio::audio_to_score(&path, &options, &models))
        .await
        .map_err(|e| format!("La transcripción se interrumpió: {e}"))??;
    let mut doc = lock(&state);
    doc.replace(r.score);
    Ok(Imported { score: doc.score.clone(), warnings: r.warnings })
}

/// Estado de Audiveris (el motor de OMR, que se instala aparte).
#[tauri::command]
fn omr_status(app: tauri::AppHandle) -> omr::OmrStatus {
    omr::status(&models_dir(&app))
}

/// Fija (o con `None` olvida) la ruta de Audiveris elegida por el usuario.
#[tauri::command]
fn set_omr_path(app: tauri::AppHandle, path: Option<String>) -> Result<omr::OmrStatus, String> {
    let dir = models_dir(&app);
    omr::set_audiveris_path(&dir, path)?;
    Ok(omr::status(&dir))
}

/// Reconoce una partitura impresa (PDF o imagen) con Audiveris y la abre. Puede tardar minutos.
#[tauri::command]
async fn import_omr(app: tauri::AppHandle, state: State<'_, AppState>, path: String) -> Result<Imported, String> {
    let dir = models_dir(&app);
    let r = tauri::async_runtime::spawn_blocking(move || omr::recognize(&dir, &path, None))
        .await
        .map_err(|e| format!("El reconocimiento se interrumpió: {e}"))??;
    let mut doc = lock(&state);
    doc.replace(r.score);
    Ok(Imported { score: doc.score.clone(), warnings: r.warnings })
}

#[tauri::command]
fn cancel_omr() {
    omr::CANCEL.store(true, std::sync::atomic::Ordering::SeqCst);
}

#[tauri::command]
fn import_musicxml(state: State<AppState>, path: String) -> Result<Imported, String> {
    // plain MusicXML or compressed (.mxl)
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let r = io::import_musicxml_bytes(&bytes)?;
    let mut doc = lock(&state);
    doc.replace(r.score);
    Ok(Imported { score: doc.score.clone(), warnings: r.warnings })
}

#[tauri::command]
fn enter_rest(state: State<AppState>, part: usize, voice: usize, measure: usize, start: u32, ticks: u32) -> Result<Entered, String> {
    let mut doc = lock(&state);
    let (m, s) = doc.edit(|s| s.put_rest(part, voice, measure, start, ticks)).map_err(|e| e.to_string())?;
    Ok(Entered { score: doc.score.clone(), measure: m, start: s })
}

/// Turn the event at `start` into a tuplet (e.g. 3:2 triplet).
#[tauri::command]
fn make_tuplet(state: State<AppState>, part: usize, voice: usize, measure: usize, start: u32, actual: u8, normal: u8) -> Res {
    let mut doc = lock(&state);
    doc.edit(|s| s.make_tuplet(part, voice, measure, start, actual, normal)).map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

#[tauri::command]
fn clear_tuplet(state: State<AppState>, part: usize, voice: usize, measure: usize, start: u32) -> Res {
    let mut doc = lock(&state);
    doc.edit(|s| s.clear_tuplet(part, voice, measure, start)).map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

#[tauri::command]
fn delete_event(state: State<AppState>, part: usize, voice: usize, measure: usize, start: u32) -> Res {
    let mut doc = lock(&state);
    doc.edit(|s| s.delete_event(part, voice, measure, start)).map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

#[tauri::command]
fn transpose_event(state: State<AppState>, part: usize, voice: usize, measure: usize, start: u32, semitones: i32) -> Res {
    let mut doc = lock(&state);
    doc.edit(|s| s.transpose_event(part, voice, measure, start, semitones)).map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

// ---- edits over a selection: each one is a single undo step ----

#[tauri::command]
fn delete_events(state: State<AppState>, events: Vec<EventRef>) -> Res {
    let mut doc = lock(&state);
    doc.edit(|s| s.delete_events(&events)).map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

#[tauri::command]
fn transpose_events(state: State<AppState>, events: Vec<EventRef>, semitones: i32) -> Res {
    let mut doc = lock(&state);
    doc.edit(|s| s.transpose_events(&events, semitones)).map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

#[tauri::command]
fn toggle_articulation_events(state: State<AppState>, events: Vec<EventRef>, kind: String) -> Res {
    let a = Artic::from_name(&kind).ok_or("unknown articulation")?;
    let mut doc = lock(&state);
    doc.edit(|s| s.toggle_articulation_events(&events, a).map(|_| ())).map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

/// Put or remove a fermata ("normal", "angled", "square") or a breath mark ("comma", "caesura").
#[tauri::command]
fn toggle_hold(state: State<AppState>, events: Vec<EventRef>, kind: String) -> Res {
    let hold = nova_core::holds::Hold::from_name(&kind).ok_or("unknown mark")?;
    let mut doc = lock(&state);
    doc.edit(|s| s.toggle_hold(&events, hold).map(|_| ())).map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

#[tauri::command]
fn add_grace(state: State<AppState>, part: usize, voice: usize, measure: usize, start: u32, kind: String) -> Res {
    let mut doc = lock(&state);
    doc.edit(|s| s.add_grace(part, voice, measure, start, &kind).map(|_| ())).map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

#[tauri::command]
fn edit_grace(state: State<AppState>, part: usize, voice: usize, measure: usize, start: u32, index: usize, edit: PitchEdit) -> Res {
    let mut doc = lock(&state);
    doc.edit(|s| s.edit_grace(part, voice, measure, start, index, edit)).map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

#[tauri::command]
fn remove_grace(state: State<AppState>, part: usize, voice: usize, measure: usize, start: u32, index: usize) -> Res {
    let mut doc = lock(&state);
    doc.edit(|s| s.remove_grace(part, voice, measure, start, index)).map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

#[tauri::command]
fn toggle_grace_slur(state: State<AppState>, part: usize, voice: usize, measure: usize, start: u32) -> Res {
    let mut doc = lock(&state);
    doc.edit(|s| s.toggle_grace_slur(part, voice, measure, start)).map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

/// Put or remove a guitar technique (names in `Score::toggle_guitar`).
#[tauri::command]
fn toggle_guitar(state: State<AppState>, events: Vec<EventRef>, kind: String) -> Res {
    let mut doc = lock(&state);
    doc.edit(|s| s.toggle_guitar(&events, &kind).map(|_| ())).map_err(|e| match e {
        EditError::NoHarmonic => "Los armónicos naturales están en los trastes 5, 7, 12, 19 y 24.".to_string(),
        _ => "Elige primero una nota de un instrumento con tablatura.".to_string(),
    })?;
    Ok(doc.score.clone())
}

/// Put or remove an arpeggio, tremolo or glissando (names in `nova_core::effects::Effect`).
#[tauri::command]
fn toggle_effect(state: State<AppState>, events: Vec<EventRef>, kind: String) -> Res {
    let effect = nova_core::effects::Effect::from_name(&kind).ok_or("unknown mark")?;
    let mut doc = lock(&state);
    doc.edit(|s| s.toggle_effect(&events, effect).map(|_| ())).map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

#[tauri::command]
fn set_dynamic_events(state: State<AppState>, events: Vec<EventRef>, dynamic: String) -> Res {
    let d = Dynamic::from_name(&dynamic).ok_or("unknown dynamic")?;
    let mut doc = lock(&state);
    doc.edit(|s| s.set_dynamic_events(&events, Some(d))).map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

#[derive(serde::Deserialize)]
struct PartSpanner {
    part: usize,
    spanner: Spanner,
}

#[tauri::command]
fn toggle_spanners(state: State<AppState>, spanners: Vec<PartSpanner>) -> Res {
    let list: Vec<(usize, Spanner)> = spanners.into_iter().map(|s| (s.part, s.spanner)).collect();
    let mut doc = lock(&state);
    doc.edit(|s| s.toggle_spanners(&list).map(|_| ())).map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

#[tauri::command]
fn remove_spanners_spans(state: State<AppState>, spans: Vec<VoiceSpan>) -> Res {
    let mut doc = lock(&state);
    doc.edit(|s| s.remove_spanners_spans(&spans).map(|_| ())).map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

#[tauri::command]
fn add_measures(state: State<AppState>, count: usize) -> Res {
    let mut doc = lock(&state);
    doc.edit(|s| {
        let end = s.parts.iter().map(|p| p.measures.len()).max().unwrap_or(0);
        s.insert_measures(end, count.clamp(1, 100))
    })
    .map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

#[derive(Serialize)]
struct PasteResult {
    score: Score,
    #[serde(flatten)]
    pasted: Pasted,
}

fn clipboard<'a>(s: &'a State<Clipboard>) -> std::sync::MutexGuard<'a, Option<Clip>> {
    s.0.lock().unwrap_or_else(|e| e.into_inner())
}

#[tauri::command]
fn copy_events(state: State<AppState>, clip: State<Clipboard>, refs: Vec<EventRef>) -> Result<(), String> {
    let copied = lock(&state).score.copy(&refs).ok_or("No hay nada que copiar.")?;
    *clipboard(&clip) = Some(copied);
    Ok(())
}

#[tauri::command]
fn cut_events(state: State<AppState>, clip: State<Clipboard>, refs: Vec<EventRef>) -> Res {
    let mut doc = lock(&state);
    let copied = doc.score.copy(&refs).ok_or("No hay nada que cortar.")?;
    doc.edit(|s| s.erase(&refs)).map_err(|e| e.to_string())?;
    *clipboard(&clip) = Some(copied);
    Ok(doc.score.clone())
}

fn paste_error(e: EditError) -> String {
    match e {
        EditError::BadDuration => "No cabe aquí: un grupo irregular no puede cruzar la barra de compás.".into(),
        _ => "No se puede pegar aquí.".into(),
    }
}

#[tauri::command]
fn paste_events(state: State<AppState>, clip: State<Clipboard>, part: usize, voice: usize, measure: usize, start: u32) -> Result<PasteResult, String> {
    let copied = clipboard(&clip).clone().ok_or("El portapapeles está vacío: selecciona algo y pulsa Ctrl+C.")?;
    let mut doc = lock(&state);
    let pasted = doc.edit(|s| s.paste(&copied, part, voice, SpPos { measure, tick: start })).map_err(paste_error)?;
    Ok(PasteResult { score: doc.score.clone(), pasted })
}

#[tauri::command]
fn repeat_events(state: State<AppState>, refs: Vec<EventRef>) -> Result<PasteResult, String> {
    let mut doc = lock(&state);
    let pasted = doc.edit(|s| s.repeat(&refs)).map_err(paste_error)?;
    Ok(PasteResult { score: doc.score.clone(), pasted })
}

/// Another written value for the note or rest at a position.
#[tauri::command]
fn set_duration(state: State<AppState>, part: usize, voice: usize, measure: usize, start: u32, ticks: u32) -> Res {
    let mut doc = lock(&state);
    doc.edit(|s| s.set_duration(part, voice, measure, start, ticks)).map_err(|e| match e {
        EditError::BadDuration => "Ese valor no cabe ahí.".to_string(),
        _ => "No hay nada que cambiar en esa posición.".to_string(),
    })?;
    Ok(doc.score.clone())
}

/// Accidental, enharmonic spelling or semitones for one pitch of a note (`which`, MIDI) or all of them.
#[tauri::command]
fn edit_pitch(state: State<AppState>, part: usize, voice: usize, measure: usize, start: u32, which: Option<i32>, edit: PitchEdit) -> Res {
    let mut doc = lock(&state);
    doc.edit(|s| s.edit_pitch(part, voice, measure, start, which, edit))
        .map_err(|_| "No se puede: la nota saldría del rango o coincidiría con otra del acorde.".to_string())?;
    Ok(doc.score.clone())
}

#[tauri::command]
fn remove_pitch(state: State<AppState>, part: usize, voice: usize, measure: usize, start: u32, midi: i32) -> Res {
    let mut doc = lock(&state);
    doc.edit(|s| s.remove_pitch(part, voice, measure, start, midi)).map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

/// Title and composer, as one undo step.
#[tauri::command]
fn set_header(state: State<AppState>, title: String, composer: String, subtitle: Option<String>, lyricist: Option<String>, copyright: Option<String>) -> Res {
    let mut doc = lock(&state);
    doc.edit(|s| {
        s.title = title.trim().to_string();
        s.composer = composer.trim().to_string();
        // the ones left out stay as they are
        for (field, value) in [(&mut s.subtitle, subtitle), (&mut s.lyricist, lyricist), (&mut s.copyright, copyright)] {
            if let Some(v) = value {
                *field = v.trim().to_string();
            }
        }
        Ok(())
    })
    .map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

/// How the kinds of text look, and the header and footer (`null`: NovaScore's own).
#[tauri::command]
fn set_style(state: State<AppState>, text_styles: std::collections::BTreeMap<nova_core::style::TextKind, nova_core::style::TextStyle>, header_footer: Option<nova_core::style::HeaderFooter>) -> Res {
    let mut doc = lock(&state);
    doc.edit(|s| {
        s.set_text_styles(text_styles);
        s.set_header_footer(header_footer);
        Ok(())
    })
    .map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

/// Put, change or (`null`) remove the text frame before a measure.
#[tauri::command]
fn set_frame(state: State<AppState>, measure: usize, frame: Option<nova_core::style::Frame>) -> Res {
    let mut doc = lock(&state);
    doc.edit(|s| s.set_frame(measure, frame)).map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

/// Largest style file read: MuseScore's are some tens of kilobytes.
const MAX_STYLE: u64 = 2_000_000;

/// Take the style of a MuseScore `.mss` file.
#[tauri::command]
fn load_style(state: State<AppState>, path: String) -> Res {
    if std::fs::metadata(&path).map_err(|e| e.to_string())?.len() > MAX_STYLE {
        return Err("El archivo es demasiado grande para ser un estilo.".into());
    }
    let style = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let mut doc = lock(&state);
    doc.edit(|s| s.load_style(&style)).map_err(|_| "El archivo no es un estilo de MuseScore.".to_string())?;
    Ok(doc.score.clone())
}

#[tauri::command]
fn save_style(state: State<AppState>, path: String) -> Result<(), String> {
    let style = lock(&state).score.style_file();
    std::fs::write(path, style).map_err(|e| e.to_string())
}

/// Enter the notes of a chord at once and return the next cursor.
#[tauri::command]
fn enter_chord(state: State<AppState>, part: usize, voice: usize, measure: usize, start: u32, ticks: u32, pitches: Vec<Pitch>) -> Result<Entered, String> {
    if pitches.is_empty() {
        return Err("No hay notas que escribir.".into());
    }
    for p in &pitches {
        check_pitch(p.step, p.alter)?;
    }
    let mut doc = lock(&state);
    let (m, s) = doc.edit(|s| s.put_note(part, voice, measure, start, ticks, pitches)).map_err(|e| e.to_string())?;
    Ok(Entered { score: doc.score.clone(), measure: m, start: s })
}

#[derive(Serialize)]
struct MidiStatus {
    devices: Vec<String>,
    current: Option<String>,
    /// Why the device wanted could not be opened.
    error: Option<String>,
}

fn midi_status(midi: &midi_in::Midi, error: Option<String>) -> MidiStatus {
    let (devices, listing) = match midi_in::devices() {
        Ok(d) => (d, None),
        Err(e) => (Vec::new(), Some(e)),
    };
    MidiStatus { devices, current: midi.current(), error: error.or(listing) }
}

/// Look for devices and open the one chosen before (or the first one).
#[tauri::command]
fn midi_refresh(app: tauri::AppHandle, midi: State<midi_in::Midi>) -> Result<MidiStatus, String> {
    let wanted = midi_in::wanted(&data_dir(&app)?, &midi_in::devices()?);
    let error = midi.open(&app, wanted.as_deref()).err();
    Ok(midi_status(&midi, error))
}

#[tauri::command]
fn midi_select(app: tauri::AppHandle, midi: State<midi_in::Midi>, device: Option<String>) -> Result<MidiStatus, String> {
    midi_in::remember(&data_dir(&app)?, device.as_deref())?;
    let error = midi.open(&app, device.as_deref()).err();
    Ok(midi_status(&midi, error))
}

fn midi_out_status(output: &midi_out::Output, error: Option<String>) -> MidiStatus {
    let (devices, listing) = match midi_out::devices() {
        Ok(d) => (d, None),
        Err(e) => (Vec::new(), Some(e)),
    };
    MidiStatus { devices, current: output.current(), error: error.or(listing) }
}

/// Look for MIDI destinations and open the one chosen before, if any.
#[tauri::command]
fn midi_out_refresh(app: tauri::AppHandle, output: State<midi_out::Output>) -> Result<MidiStatus, String> {
    let wanted = midi_out::chosen(&data_dir(&app)?);
    let error = output.open(wanted.as_deref()).err();
    Ok(midi_out_status(&output, error))
}

#[tauri::command]
fn midi_out_select(app: tauri::AppHandle, output: State<midi_out::Output>, device: Option<String>) -> Result<MidiStatus, String> {
    midi_out::remember(&data_dir(&app)?, device.as_deref())?;
    let error = output.open(device.as_deref()).err();
    Ok(midi_out_status(&output, error))
}

#[tauri::command]
fn midi_out_start(output: State<midi_out::Output>) -> Result<u64, String> {
    output.start()
}

/// Messages of a playback: `[milliseconds from its start, bytes]`.
#[tauri::command]
fn midi_out_send(output: State<midi_out::Output>, session: u64, messages: Vec<(f64, Vec<u8>)>) -> Result<(), String> {
    output.send(session, messages)
}

#[tauri::command]
fn midi_out_stop(output: State<midi_out::Output>, session: u64) {
    output.stop(session);
}

/// Feed messages as if a device had sent them: only for the interface tests, which move the data folder.
#[tauri::command]
fn midi_simulate(app: tauri::AppHandle, keys: State<Mutex<midi_in::Keys>>, messages: Vec<Vec<u8>>) -> Result<(), String> {
    if std::env::var_os("NOVASCORE_DATA_DIR").is_none() {
        return Err("solo para las pruebas".into());
    }
    let mut keys = keys.lock().unwrap_or_else(|e| e.into_inner());
    for message in messages {
        midi_in::emit(&app, keys.feed(&message));
    }
    Ok(())
}

#[tauri::command]
fn insert_measures(state: State<AppState>, at: usize, count: usize) -> Res {
    let mut doc = lock(&state);
    doc.edit(|s| s.insert_measures(at, count)).map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

#[tauri::command]
fn delete_measures(state: State<AppState>, from: usize, to: usize) -> Res {
    let mut doc = lock(&state);
    doc.edit(|s| s.delete_measures(from, to)).map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

/// Length of one measure (pick-up or irregular bar); `None` goes back to its time signature.
#[tauri::command]
fn set_measure_len(state: State<AppState>, measure: usize, ticks: Option<u32>) -> Res {
    let mut doc = lock(&state);
    doc.edit(|s| s.set_measure_len(measure, ticks)).map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

#[tauri::command]
fn set_barline(state: State<AppState>, measure: usize, kind: Option<Barline>) -> Res {
    let mut doc = lock(&state);
    doc.edit(|s| s.set_barline(measure, kind)).map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

#[tauri::command]
/// Time signature from `measure` until the next change (measure 0 sets the initial one).
fn set_time(state: State<AppState>, measure: usize, num: u32, den: u32) -> Res {
    if num == 0 || num > 32 || !matches!(den, 1 | 2 | 4 | 8 | 16) {
        return Err("invalid time signature".into());
    }
    let mut doc = lock(&state);
    doc.edit(|s| {
        s.set_time_at(measure, TimeSig { num, den });
        Ok(())
    })
    .map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

#[tauri::command]
fn set_fifths(state: State<AppState>, fifths: i8) -> Res {
    let mut doc = lock(&state);
    doc.edit(|s| {
        s.fifths = fifths.clamp(-7, 7);
        Ok(())
    })
    .map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

/// Tonalidad desde el compás `measure` hasta el siguiente cambio (en el 0, la inicial). La misma que ya rige quita el cambio.
/// Transpone todas las partes con altura desde el compás `from` hasta `to` (ambos incluidos) `semitones` semitonos,
/// con la armadura y el cifrado.
#[tauri::command]
fn transpose_range(state: State<AppState>, from: usize, to: usize, semitones: i32) -> Res {
    let mut doc = lock(&state);
    doc.edit(|s| s.transpose_range(from, to, semitones)).map_err(|_| "No se puede transponer así: algún sonido saldría del rango MIDI.".to_string())?;
    Ok(doc.score.clone())
}

#[tauri::command]
fn set_key(state: State<AppState>, measure: usize, fifths: i8) -> Res {
    let mut doc = lock(&state);
    doc.edit(|s| {
        if measure >= s.parts.iter().map(|p| p.measures.len()).max().unwrap_or(0) {
            return Err(nova_core::EditError::OutOfRange);
        }
        s.set_key_at(measure, fifths);
        Ok(())
    })
    .map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

/// Clef of a part from a position until the next change (the start of the piece sets the initial one).
#[tauri::command]
fn set_clef_at(state: State<AppState>, part: usize, measure: usize, tick: u32, clef: Clef) -> Res {
    let mut doc = lock(&state);
    doc.edit(|s| s.set_clef_at(part, measure, tick, clef)).map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

#[tauri::command]
fn remove_clef(state: State<AppState>, part: usize, measure: usize, tick: u32) -> Res {
    let mut doc = lock(&state);
    doc.edit(|s| s.remove_clef(part, measure, tick)).map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

/// Tempo from a position until the next change (the start of the piece sets the initial one).
#[tauri::command]
fn set_tempo_at(state: State<AppState>, measure: usize, tick: u32, bpm: u32) -> Res {
    let mut doc = lock(&state);
    doc.edit(|s| s.set_tempo_at(measure, tick, bpm)).map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

#[tauri::command]
fn remove_tempo(state: State<AppState>, measure: usize, tick: u32) -> Res {
    let mut doc = lock(&state);
    doc.edit(|s| s.remove_tempo(measure, tick)).map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

/// Swing (unit 240 or 120 ticks) or straight (0) from a measure until the next change.
#[tauri::command]
fn set_swing(state: State<AppState>, measure: usize, unit: u32, ratio: u8) -> Res {
    let mut doc = lock(&state);
    doc.edit(|s| s.set_swing(measure, unit, ratio)).map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

/// The bytes of a SoundFont the user chose. Only sound bank files are read.
fn sound_bank(path: &str) -> Result<Vec<u8>, String> {
    let lower = path.to_lowercase();
    if ![".sf2", ".sf3", ".sfogg", ".dls"].iter().any(|x| lower.ends_with(x)) {
        return Err("El SoundFont debe ser un archivo .sf2, .sf3 o .dls".into());
    }
    let bytes = std::fs::read(path).map_err(|e| format!("No se pudo leer el SoundFont: {e}"))?;
    let form = bytes.get(8..12);
    if !bytes.starts_with(b"RIFF") || !(form == Some(b"sfbk") || form == Some(b"DLS ")) {
        return Err("El archivo no es un SoundFont".into());
    }
    Ok(bytes)
}

#[tauri::command]
async fn read_soundfont(path: String) -> Result<tauri::ipc::Response, String> {
    sound_bank(&path).map(tauri::ipc::Response::new)
}

/// Detect the chord symbols of the score from its notes (replaces the current ones).
#[tauri::command]
fn detect_chords(state: State<AppState>) -> Res {
    let mut doc = lock(&state);
    doc.edit(|s| {
        s.detect_chord_symbols();
        Ok(())
    })
    .map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

/// Fija (o con texto vacío borra) el acorde que empieza en `(measure, tick)`.
/// Añade una parte de acompañamiento (`bass`, `blocks` o `arpeggio`) siguiendo el cifrado de acordes.
#[tauri::command]
fn add_accompaniment(state: State<AppState>, style: nova_core::assist::Accompaniment) -> Result<Entered2, String> {
    let mut doc = lock(&state);
    let mut result: Result<usize, String> = Err("sin resultado".into());
    doc.edit(|s| {
        result = s.add_accompaniment(style);
        if result.is_err() {
            return Err(nova_core::EditError::OutOfRange);
        }
        Ok(())
    })
    .ok();
    let part = result?;
    Ok(Entered2 { score: doc.score.clone(), part })
}

/// Continúa la melodía de una parte: `phrase` > 0 repite sus últimos compases `steps` grados más arriba (o abajo si es
/// negativo) como secuencia; con `phrase` = 0 añade un compás final con la tónica (cadencia). Devuelve el primer compás nuevo.
#[tauri::command]
fn continue_phrase(state: State<AppState>, part: usize, phrase: usize, steps: i32, kind: Option<String>) -> Result<Entered2, String> {
    use nova_core::assist::PhraseMove;
    let how = match kind.as_deref() {
        None | Some("degrees") => PhraseMove::Degrees(steps),
        Some("semitones") => PhraseMove::Semitones(steps),
        Some("invert") => PhraseMove::Invert,
        Some(other) => return Err(format!("Variación desconocida: {other}")),
    };
    let mut doc = lock(&state);
    let mut result: Result<usize, String> = Err("sin resultado".into());
    doc.edit(|s| {
        result = if phrase == 0 { s.end_with_cadence(part) } else { s.vary_phrase(part, phrase, how) };
        if result.is_err() {
            return Err(nova_core::EditError::OutOfRange);
        }
        Ok(())
    })
    .ok();
    let first = result?;
    Ok(Entered2 { score: doc.score.clone(), part: first })
}

/// Propone el cifrado de acordes para la melodía de una parte (un acorde por compás, en mayor o en menor).
/// `progression` (números romanos, p. ej. `I-V-vi-IV`) escribe esa progresión en lugar de analizar la melodía.
/// `part` del resultado = número de acordes escritos.
#[tauri::command]
fn harmonize(state: State<AppState>, part: usize, minor: bool, progression: Option<String>, per_bar: Option<u8>, sevenths: Option<bool>, inversions: Option<bool>, secondary: Option<bool>, variant: Option<u8>) -> Result<Entered2, String> {
    let per_bar = match per_bar.unwrap_or(1) {
        0 | 1 => 1,
        2 | 3 => 2,
        _ => 4,
    };
    let opts = nova_core::assist::HarmonyOptions { sevenths: sevenths.unwrap_or(false), inversions: inversions.unwrap_or(false), secondary: secondary.unwrap_or(false), variant: variant.unwrap_or(0) };
    let mut doc = lock(&state);
    let mut result: Result<usize, String> = Err("sin resultado".into());
    doc.edit(|s| {
        result = match progression.as_deref() {
            Some(text) if !text.trim().is_empty() => s.set_progression(text, minor, per_bar),
            _ => s.harmonize(part, minor, per_bar, opts),
        };
        if result.is_err() {
            return Err(nova_core::EditError::OutOfRange);
        }
        Ok(())
    })
    .ok();
    let n = result?;
    Ok(Entered2 { score: doc.score.clone(), part: n })
}

#[derive(Serialize)]
struct Entered2 {
    score: Score,
    part: usize,
}

/// Revisión de la partitura: tesitura, voces cruzadas y quintas/octavas paralelas.
#[tauri::command]
fn review_score(state: State<AppState>) -> Vec<nova_core::assist::Issue> {
    lock(&state).score.review()
}

#[tauri::command]
fn set_chord(state: State<AppState>, measure: usize, tick: u32, text: String, view: Option<usize>) -> Res {
    let mut doc = lock(&state);
    let mut err = None;
    doc.edit(|s| {
        err = s.set_chord_in(view, measure, tick, &text).err();
        Ok(())
    })
    .map_err(|e| e.to_string())?;
    if let Some(e) = err {
        return Err(e);
    }
    Ok(doc.score.clone())
}

/// Put, compute (`auto`) or remove (empty) the fretboard diagram at a position.
#[tauri::command]
fn set_fret_diagram(state: State<AppState>, measure: usize, tick: u32, text: String) -> Res {
    let mut doc = lock(&state);
    let mut err = None;
    doc.edit(|s| {
        err = s.set_diagram_text(measure, tick, &text).err();
        Ok(())
    })
    .map_err(|e| e.to_string())?;
    if let Some(e) = err {
        return Err(e);
    }
    Ok(doc.score.clone())
}

#[tauri::command]
fn clear_chords(state: State<AppState>) -> Res {
    let mut doc = lock(&state);
    doc.edit(|s| {
        s.chords.clear();
        Ok(())
    })
    .map_err(|e| e.to_string())?;
    Ok(doc.score.clone())
}

#[tauri::command]
fn undo(state: State<AppState>) -> Score {
    let mut doc = lock(&state);
    doc.undo();
    doc.score.clone()
}

#[tauri::command]
fn redo(state: State<AppState>) -> Score {
    let mut doc = lock(&state);
    doc.redo();
    doc.score.clone()
}

#[tauri::command]
fn save_score(state: State<AppState>, path: String) -> Result<(), String> {
    let json = serde_json::to_string_pretty(&lock(&state).score).map_err(|e| e.to_string())?;
    write_whole(std::path::Path::new(&path), json.as_bytes()).map_err(|e| format!("No se pudo guardar {path}: {e}"))
}

/// Replace a file only once the new content is on disk: a power cut leaves the old one or the new one, never half.
fn write_whole(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".guardando");
    let tmp = path.with_file_name(name);
    let written = std::fs::File::create(&tmp)
        .and_then(|mut f| f.write_all(bytes).and_then(|()| f.sync_all()))
        .and_then(|()| std::fs::rename(&tmp, path));
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    written
}

/// Folder of the autosaved copy. `NOVASCORE_DATA_DIR` moves it, so that the interface tests (`tests/ui`) never touch
/// the user's own copy.
fn data_dir(app: &tauri::AppHandle) -> Result<std::path::PathBuf, String> {
    if let Some(d) = std::env::var_os("NOVASCORE_DATA_DIR") {
        return Ok(d.into());
    }
    app.path().app_data_dir().map_err(|e| e.to_string())
}

#[tauri::command]
fn autosave(app: tauri::AppHandle, state: State<AppState>) -> Result<(), String> {
    recovery::write(&data_dir(&app)?, &lock(&state).score)
}

#[tauri::command]
fn recovery_info(app: tauri::AppHandle) -> Option<recovery::RecoveryInfo> {
    recovery::info(&data_dir(&app).ok()?)
}

/// Open the autosaved copy. The file stays until the score is saved or discarded.
#[tauri::command]
fn recover_score(app: tauri::AppHandle, state: State<AppState>) -> Res {
    let score = recovery::read(&data_dir(&app)?).ok_or("No se pudo leer la copia de recuperación.")?;
    let mut doc = lock(&state);
    doc.replace(score);
    Ok(doc.score.clone())
}

#[tauri::command]
fn discard_recovery(app: tauri::AppHandle) -> Result<(), String> {
    recovery::discard(&data_dir(&app)?)
}

/// Read a score file of any format that needs no questions (audio and printed scores have their own paths).
fn read_score(path: &str) -> Result<(Score, Vec<String>), String> {
    let ext = std::path::Path::new(path).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let bytes = std::fs::read(path).map_err(|e| format!("No se pudo leer {path}: {e}"))?;
    let r = match ext.as_str() {
        "nova" => {
            let text = String::from_utf8(bytes).map_err(|_| "El archivo .nova no es válido.".to_string())?;
            return Ok((Score::from_nova(&text).map_err(|e| format!("El archivo .nova no es válido: {e}"))?, Vec::new()));
        }
        "mscz" | "mscx" => nova_core::mscx::import_mscz(&bytes)?,
        "mid" | "midi" => io::import_midi(&bytes)?,
        // Guitar Pro 3-5 (6 and 7 get a message that says so)
        "gp3" | "gp4" | "gp5" | "gpx" | "gp" => nova_core::gp::import_gp(&bytes)?,
        // plain MusicXML or compressed (.mxl)
        "musicxml" | "xml" | "mxl" => io::import_musicxml_bytes(&bytes)?,
        _ => return Err(format!("NovaScore no abre archivos «.{ext}».")),
    };
    Ok((r.score, r.warnings))
}

/// Open any score file.
#[tauri::command]
fn open_score(state: State<AppState>, path: String) -> Result<Imported, String> {
    let (score, warnings) = read_score(&path)?;
    let mut doc = lock(&state);
    doc.replace(score);
    Ok(Imported { score: doc.score.clone(), warnings })
}

#[tauri::command]
fn recent_files(app: tauri::AppHandle) -> Vec<String> {
    data_dir(&app).map(|d| recent::list(&d)).unwrap_or_default()
}

/// Remember a file and return the new list.
#[tauri::command]
fn add_recent(app: tauri::AppHandle, path: String) -> Result<Vec<String>, String> {
    let dir = data_dir(&app)?;
    recent::add(&dir, &path)?;
    Ok(recent::list(&dir))
}

#[tauri::command]
fn clear_recent(app: tauri::AppHandle) -> Result<(), String> {
    recent::clear(&data_dir(&app)?)
}

/// The score file given on the command line, when it could be read: it is the one on screen. Told only once: after a
/// reload of the web view another score may be on screen, and saving must not write it over that file.
#[tauri::command]
fn startup_file() -> Option<String> {
    static TOLD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if TOLD.swap(true, std::sync::atomic::Ordering::Relaxed) {
        return None;
    }
    let path = std::env::args().nth(1)?;
    read_score(&path).ok()?;
    Some(std::path::absolute(&path).ok()?.to_string_lossy().into_owned())
}

/// Score to show on start: the file given as first CLI argument (any score format or audio), or a blank one.
fn initial_score() -> Score {
    if let Some(path) = std::env::args().nth(1) {
        let read = if audio::is_audio_path(&path) {
            audio::audio_to_score(&path, &Default::default(), std::path::Path::new(".")).map(|r| r.score)
        } else {
            read_score(&path).map(|r| r.0)
        };
        match read {
            Ok(score) => return score,
            Err(e) => eprintln!("No se pudo abrir {path}: {e}"),
        }
    }
    Score::new_piano("Sin título", TimeSig { num: 4, den: 4 }, 0, 16)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState(Mutex::new(Document::new(initial_score()))))
        .manage(Clipboard(Mutex::new(None)))
        .manage(midi_in::Midi::default())
        .manage(Mutex::new(midi_in::Keys::default()))
        .manage(midi_out::Output::default())
        // closing the window while playing must not leave notes held on a device
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::Destroyed = event {
                window.state::<midi_out::Output>().silence();
            }
        })
        .setup(|app| {
            start_omr_from_args(app.handle());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_score, write_video, toggle_repeat, toggle_marker, set_jump, set_dynamic, set_text, set_fingering, set_figures, set_lyric, set_lyric_extend, set_string, toggle_articulation, toggle_spanner, remove_spanners, add_part, remove_part, update_part, new_score, enter_note, add_pitch, toggle_tie, get_sounds, export_pdf, export_mscz, startup_export, startup_export_part, quit, export_midi, export_musicxml, import_musicxml, import_midi, import_mscz, import_audio, omr_startup, omr_status, set_omr_path, import_omr, cancel_omr, piano_model_status, download_piano_model, cancel_piano_download, delete_piano_model, enter_rest, make_tuplet, clear_tuplet, delete_event, transpose_event, add_measures, insert_measures, delete_measures, copy_events, cut_events, paste_events, repeat_events, set_duration, enter_chord, midi_refresh, midi_select, midi_simulate, midi_out_refresh, midi_out_select, midi_out_start, midi_out_send, midi_out_stop, set_header, set_style, set_group, set_view, set_instrument_change, move_to_staff, move_instrument, set_frame, load_style, save_style, edit_pitch, remove_pitch, delete_events, transpose_events, toggle_articulation_events, toggle_hold, toggle_effect, toggle_guitar, set_page, toggle_break, set_part_layout, set_text_of, set_rehearsal, set_adjust, set_numbering, set_stem, set_beam, add_grace, edit_grace, remove_grace, toggle_grace_slur, set_dynamic_events, toggle_spanners, remove_spanners_spans,
            set_tech, set_time, set_measure_len, set_barline, set_fifths, set_key, transpose_range, set_tempo_at, remove_tempo, set_swing, set_guitar, read_soundfont, export_images, write_wav, set_joined, set_clef_at, remove_clef, detect_chords, set_chord, set_fret_diagram, add_accompaniment, continue_phrase, harmonize, review_score, clear_chords, undo, redo, save_score, startup_file, open_score, recent_files, add_recent, clear_recent, autosave, recovery_info, recover_score, discard_recovery
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod open_tests {
    use super::*;

    #[test]
    fn only_sound_banks_are_read_as_soundfonts() {
        let dir = std::env::temp_dir().join(format!("novascore-sf-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let write = |name: &str, bytes: &[u8]| {
            std::fs::write(dir.join(name), bytes).unwrap();
            dir.join(name).to_string_lossy().into_owned()
        };
        assert!(sound_bank(&write("a.SF2", b"RIFF\0\0\0\0sfbkmore")).is_ok());
        assert!(sound_bank(&write("b.sf2", b"not a sound bank")).is_err());
        assert!(sound_bank(&write("c.txt", b"RIFF\0\0\0\0sfbk")).is_err());
        assert!(sound_bank(&dir.join("missing.sf3").to_string_lossy()).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn saving_replaces_the_whole_file_and_a_failure_keeps_the_old_one() {
        let dir = std::env::temp_dir().join(format!("novascore-save-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.nova");
        write_whole(&file, b"primero, mas largo").unwrap();
        write_whole(&file, b"segundo").unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"segundo");
        // the temporary file cannot be created: the old content stays
        std::fs::create_dir(dir.join("a.nova.guardando")).unwrap();
        assert!(write_whole(&file, b"tercero").is_err());
        assert_eq!(std::fs::read(&file).unwrap(), b"segundo");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn reads_every_score_format_and_says_what_it_cannot() {
        let samples = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../samples");
        let xml = samples.join("duraciones.musicxml");
        let (score, _) = read_score(&xml.to_string_lossy()).unwrap();
        assert_eq!(score.title, "Duraciones");
        let dir = std::env::temp_dir().join(format!("novascore-open-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = |name: &str| dir.join(name).to_string_lossy().into_owned();
        std::fs::write(path("a.NOVA"), serde_json::to_string(&score).unwrap()).unwrap();
        std::fs::write(path("a.mid"), io::export_midi(&score)).unwrap();
        std::fs::write(path("a.mscz"), nova_core::mscx_write::export_mscz(&score, "a").unwrap()).unwrap();
        for name in ["a.NOVA", "a.mid", "a.mscz"] {
            assert_eq!(read_score(&path(name)).unwrap().0.parts.len(), score.parts.len(), "{name}");
        }
        std::fs::write(path("a.txt"), "hola").unwrap();
        assert!(read_score(&path("a.txt")).unwrap_err().contains(".txt"));
        assert!(read_score(&path("no-esta.nova")).unwrap_err().contains("No se pudo leer"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
