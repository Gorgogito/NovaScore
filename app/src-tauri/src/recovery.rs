//! Autosave: a copy of the unsaved score kept in the app data folder, offered on the next start
//! when the app closed without saving (crash, power cut).

use nova_core::Score;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

const FILE: &str = "recuperacion.nova";

#[derive(Debug, Serialize)]
pub struct RecoveryInfo {
    pub title: String,
    /// Seconds since the copy was written.
    pub age_secs: u64,
}

fn path(dir: &Path) -> PathBuf {
    dir.join(FILE)
}

/// Write the copy. It goes to a temporary file first so a cut write never destroys the previous one.
pub fn write(dir: &Path, score: &Score) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let json = serde_json::to_string(score).map_err(|e| e.to_string())?;
    let tmp = dir.join(format!("{FILE}.tmp"));
    std::fs::write(&tmp, json).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path(dir)).map_err(|e| e.to_string())
}

/// The saved copy, if there is a readable one.
pub fn read(dir: &Path) -> Option<Score> {
    serde_json::from_str(&std::fs::read_to_string(path(dir)).ok()?).ok()
}

pub fn info(dir: &Path) -> Option<RecoveryInfo> {
    let score = read(dir)?;
    let modified = std::fs::metadata(path(dir)).and_then(|m| m.modified()).ok()?;
    let age_secs = SystemTime::now().duration_since(modified).map(|d| d.as_secs()).unwrap_or(0);
    Some(RecoveryInfo { title: score.title, age_secs })
}

pub fn discard(dir: &Path) -> Result<(), String> {
    match std::fs::remove_file(path(dir)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nova_core::TimeSig;

    fn temp_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("novascore-recovery-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn a_copy_is_written_replaced_read_and_discarded() {
        let dir = temp_dir("cycle");
        assert!(info(&dir).is_none());
        discard(&dir).unwrap(); // nothing to discard is not an error

        let first = Score::new("Primera", TimeSig { num: 4, den: 4 }, 0, 2);
        write(&dir, &first).unwrap();
        let second = Score::new("Segunda", TimeSig { num: 3, den: 4 }, 2, 4);
        write(&dir, &second).unwrap();
        assert_eq!(read(&dir), Some(second));
        assert_eq!(info(&dir).unwrap().title, "Segunda");

        discard(&dir).unwrap();
        assert!(read(&dir).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_damaged_copy_is_not_offered() {
        let dir = temp_dir("damaged");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(path(&dir), "{ \"title\": ").unwrap();
        assert!(info(&dir).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
