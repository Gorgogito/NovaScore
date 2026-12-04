//! The files opened or saved lately, newest first, kept in the data folder of the app.

use std::path::Path;

const FILE: &str = "recientes.json";
const MAX: usize = 10;

fn same(a: &str, b: &str) -> bool {
    // Windows does not tell case or the two kinds of separator apart
    if cfg!(windows) {
        a.replace('\\', "/").to_lowercase() == b.replace('\\', "/").to_lowercase()
    } else {
        a == b
    }
}

fn stored(dir: &Path) -> Vec<String> {
    std::fs::read_to_string(dir.join(FILE)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn store(dir: &Path, list: &[String]) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let text = serde_json::to_string_pretty(list).map_err(|e| e.to_string())?;
    std::fs::write(dir.join(FILE), text).map_err(|e| e.to_string())
}

/// The list to offer: files that are not there now (a removed drive) are left out but not forgotten.
pub fn list(dir: &Path) -> Vec<String> {
    stored(dir).into_iter().filter(|p| Path::new(p).is_file()).collect()
}

pub fn add(dir: &Path, path: &str) -> Result<(), String> {
    let mut all = stored(dir);
    all.retain(|p| !same(p, path));
    all.insert(0, path.to_string());
    all.truncate(MAX);
    store(dir, &all)
}

pub fn clear(dir: &Path) -> Result<(), String> {
    store(dir, &[])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newest_first_without_repeats_and_only_what_exists() {
        let dir = std::env::temp_dir().join(format!("novascore-recent-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert!(list(&dir).is_empty());
        let paths: Vec<String> = (0..12).map(|i| dir.join(format!("{i}.nova")).to_string_lossy().into_owned()).collect();
        for p in &paths {
            std::fs::write(p, "").unwrap();
            add(&dir, p).unwrap();
        }
        assert_eq!((list(&dir).len(), &list(&dir)[0]), (MAX, &paths[11]));
        add(&dir, &paths[5]).unwrap();
        assert_eq!((list(&dir).len(), &list(&dir)[0]), (MAX, &paths[5]));
        std::fs::remove_file(&paths[5]).unwrap();
        assert_eq!(list(&dir)[0], paths[11]);
        std::fs::write(&paths[5], "").unwrap();
        assert_eq!(list(&dir)[0], paths[5]);
        clear(&dir).unwrap();
        assert!(list(&dir).is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
