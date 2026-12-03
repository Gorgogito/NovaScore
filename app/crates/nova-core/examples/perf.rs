//! Cost of working with large scores. `cargo run --release --example perf [-- folder]`; with a folder it also writes
//! the test scores there as `.nova` files (the ones used to time the interface).
use nova_core::{io, mscx, mscx_write, Clef, Document, Pitch, Score, TimeSig};
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

struct Counting;
static LIVE: AtomicUsize = AtomicUsize::new(0);
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        LIVE.fetch_add(l.size(), Ordering::Relaxed);
        System.alloc(l)
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        LIVE.fetch_sub(l.size(), Ordering::Relaxed);
        System.dealloc(p, l)
    }
}
#[global_allocator]
static A: Counting = Counting;

/// `staves` staves (pairs form pianos) of `measures` bars of eighth notes, one chord in four.
fn score(staves: usize, measures: usize) -> Score {
    let mut s = Score::new_piano("Rendimiento", TimeSig { num: 4, den: 4 }, 1, measures);
    while s.parts.len() < staves {
        let i = s.add_part(&format!("Instrumento {}", s.parts.len()), Clef::Treble, 40, false);
        s.parts[i].volume = 90;
    }
    s.parts.truncate(staves);
    let note = |step: usize, octave: i8| Pitch { step: (step % 7) as u8, alter: 0, octave };
    for p in 0..staves {
        let octave = if s.parts[p].clef == Clef::Bass { 3 } else { 5 };
        for m in 0..measures {
            for k in 0..8usize {
                let mut chord = vec![note(k + m + p, octave)];
                if k % 4 == 0 {
                    chord.push(note(k + m + p + 2, octave));
                }
                s.put_note(p, 0, m, k as u32 * 240, 240, chord).unwrap();
            }
        }
    }
    // writing the last note appends an empty bar
    s
}

fn ms<T>(mut f: impl FnMut() -> T) -> (f64, T) {
    let mut best = f64::MAX;
    let mut out = None;
    for _ in 0..5 {
        let t = Instant::now();
        out = Some(f());
        best = best.min(t.elapsed().as_secs_f64() * 1000.0);
    }
    (best, out.unwrap())
}

fn main() {
    let dir = std::env::args().nth(1);
    println!("size            notes    clone   edit(Document)  to JSON    JSON MB  undo step MB  sounds  mscz write  mscz read  musicxml");
    for (name, staves, measures) in [("small 2x32", 2, 32), ("medium 2x200", 2, 200), ("large 12x200", 12, 200), ("orchestra 24x300", 24, 300)] {
        let s = score(staves, measures);
        let notes: usize = s.parts.iter().flat_map(|p| &p.measures).map(|m| m.events.len()).sum();
        let (clone, _) = ms(|| s.clone());
        let before = LIVE.load(Ordering::Relaxed);
        let copy = s.clone();
        let step = (LIVE.load(Ordering::Relaxed) - before) as f64 / 1e6;
        drop(copy);
        let mut doc = Document::new(s.clone());
        let mut k = 0u8;
        // what one command costs: the edit with its undo copy, and the copy it returns
        let (edit, _) = ms(|| {
            k += 1;
            doc.edit(|s| s.put_note(0, 0, 1, 0, 240, vec![Pitch { step: k % 7, alter: 0, octave: 4 }]).map(|_| ())).unwrap();
            doc.score.clone()
        });
        let (json, text) = ms(|| serde_json::to_string(&s).unwrap());
        let (sounds, _) = ms(|| io::audible_sounds(&s));
        let (write, bytes) = ms(|| mscx_write::export_mscz(&s, "p").unwrap());
        let (read, _) = ms(|| mscx::import_mscz(&bytes).unwrap());
        let (xml, _) = ms(|| io::export_musicxml(&s));
        println!("{name:<16}{notes:>6} {clone:>8.1} {edit:>10.1}      {json:>8.1}   {:>8.2}   {step:>10.2}   {sounds:>6.1}   {write:>8.1}   {read:>8.1}  {xml:>8.1}", text.len() as f64 / 1e6);
        if let Some(d) = &dir {
            std::fs::write(format!("{d}/perf_{staves}x{measures}.nova"), text).unwrap();
        }
    }
    println!("(times in milliseconds, best of 5; the undo history keeps up to 500 steps)");
}
