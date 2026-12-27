// Ported from Kalandra priceService/price_service/files.py @ 32381f70 (AGPL-3.0).
//! Writes a file so that a reader or a power loss never sees half of it.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write as _};
use std::path::Path;

/// Writes `.<name>.tmp` next to the target, syncs it, renames it over the target, then syncs the folder.
pub fn write_atomic(dir: &Path, name: &str, bytes: &[u8]) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let temporary = dir.join(format!(".{name}.tmp"));
    // A stale temp from a killed run; `create_new` then refuses a planted symlink.
    if let Err(error) = fs::remove_file(&temporary)
        && error.kind() != io::ErrorKind::NotFound
    {
        return Err(error);
    }
    let result = (|| {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        fs::rename(&temporary, dir.join(name))
    })();
    if let Err(error) = result {
        let _ = fs::remove_file(&temporary);
        return Err(error);
    }
    File::open(dir)?.sync_all()
}

#[cfg(test)]
mod tests {
    // Ported from Kalandra priceService/tests/test_files.py @ 32381f70 (AGPL-3.0).
    use super::*;

    fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn replaces_the_target_and_leaves_no_temporary_file() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("a.json"), "old").unwrap();
        fs::write(dir.path().join(".a.json.tmp"), "stale").unwrap();
        write_atomic(dir.path(), "a.json", b"new").unwrap();
        assert_eq!(names(dir.path()), ["a.json"]);
        assert_eq!(
            fs::read_to_string(dir.path().join("a.json")).unwrap(),
            "new"
        );
    }

    #[test]
    fn creates_a_missing_folder() {
        let dir = tempfile::tempdir().unwrap();
        let output = dir.path().join("missing/prices");
        write_atomic(&output, "a.json", b"new").unwrap();
        assert_eq!(names(&output), ["a.json"]);
    }

    #[test]
    fn a_failed_write_keeps_the_target_and_leaves_no_temporary_file() {
        let dir = tempfile::tempdir().unwrap();
        // A folder with a file in it cannot be renamed over.
        fs::create_dir(dir.path().join("a.json")).unwrap();
        fs::write(dir.path().join("a.json/old"), "old").unwrap();
        assert!(write_atomic(dir.path(), "a.json", b"new").is_err());
        assert_eq!(names(dir.path()), ["a.json"]);
        assert_eq!(
            fs::read_to_string(dir.path().join("a.json/old")).unwrap(),
            "old"
        );
    }
}
