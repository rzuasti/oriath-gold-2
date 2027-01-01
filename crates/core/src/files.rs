// Ported from Kalandra priceService/price_service/files.py @ 32381f70 (AGPL-3.0).
//! Writes a file so that a reader or a power loss never sees half of it.

use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write as _};
use std::path::Path;

/// Writes `.<name>.tmp` next to the target, syncs it, renames it over the target, then syncs the folder.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut options = OpenOptions::new();
    write(path, bytes, options.write(true).create_new(true))
}

/// The same, for a secret: only the user can read the file.
#[cfg(unix)]
pub fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt as _;
    let mut options = OpenOptions::new();
    write(
        path,
        bytes,
        options.write(true).create_new(true).mode(0o600),
    )
}

fn write(path: &Path, bytes: &[u8], options: &OpenOptions) -> io::Result<()> {
    let (Some(dir), Some(name)) = (path.parent(), path.file_name()) else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "not a file path",
        ));
    };
    let dir = if dir.as_os_str().is_empty() {
        Path::new(".")
    } else {
        dir
    };
    fs::create_dir_all(dir)?;
    let mut temporary = OsString::from(".");
    temporary.push(name);
    temporary.push(".tmp");
    let temporary = dir.join(temporary);
    // A stale temp from a killed run; `create_new` then refuses a planted symlink.
    if let Err(error) = fs::remove_file(&temporary)
        && error.kind() != io::ErrorKind::NotFound
    {
        return Err(error);
    }
    let result = (|| {
        let mut file = options.open(&temporary)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        fs::rename(&temporary, path)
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
        write_atomic(&dir.path().join("a.json"), b"new").unwrap();
        assert_eq!(names(dir.path()), ["a.json"]);
        assert_eq!(
            fs::read_to_string(dir.path().join("a.json")).unwrap(),
            "new"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_private_file_is_for_the_user_alone() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("secret");
        fs::write(&path, "readable by all").unwrap();
        write_private(&path, b"new").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "new");
        let mode = fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[test]
    fn creates_a_missing_folder() {
        let dir = tempfile::tempdir().unwrap();
        let output = dir.path().join("missing/prices");
        write_atomic(&output.join("a.json"), b"new").unwrap();
        assert_eq!(names(&output), ["a.json"]);
    }

    #[test]
    fn a_failed_write_keeps_the_target_and_leaves_no_temporary_file() {
        let dir = tempfile::tempdir().unwrap();
        // A folder with a file in it cannot be renamed over.
        fs::create_dir(dir.path().join("a.json")).unwrap();
        fs::write(dir.path().join("a.json/old"), "old").unwrap();
        assert!(write_atomic(&dir.path().join("a.json"), b"new").is_err());
        assert_eq!(names(dir.path()), ["a.json"]);
        assert_eq!(
            fs::read_to_string(dir.path().join("a.json/old")).unwrap(),
            "old"
        );
    }

    #[test]
    fn files_with_one_stem_do_not_share_a_temporary_file() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join(".stash.jsonl.tmp"), "another writer").unwrap();
        write_atomic(&dir.path().join("stash.json"), b"new").unwrap();
        assert_eq!(names(dir.path()), [".stash.jsonl.tmp", "stash.json"]);
        assert!(write_atomic(Path::new("/"), b"new").is_err());
    }
}
