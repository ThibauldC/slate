//! Filesystem helpers. Only `write_text` writes, and only on an explicit save.
use std::{
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
    time::SystemTime,
};

#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
}

/// One directory level. Skips symlinks and special files; directories first, then
/// case-insensitive alphabetical. Unreadable single entries are skipped, the directory itself errors.
pub fn list_dir(dir: &Path) -> io::Result<Vec<Entry>> {
    let mut out = Vec::new();
    for e in fs::read_dir(dir)? {
        let Ok(e) = e else { continue };
        let Ok(ft) = e.file_type() else { continue }; // file_type() does not follow symlinks
        if !(ft.is_dir() || ft.is_file()) {
            continue;
        }
        out.push(Entry {
            name: e.file_name().to_string_lossy().into_owned(),
            path: e.path(),
            is_dir: ft.is_dir(),
        });
    }
    out.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a.name.cmp(&b.name))
    });
    Ok(out)
}

/// Decode a regular file as UTF-8. NUL bytes and invalid UTF-8 are unsupported.
pub fn read_text(path: &Path) -> Result<String, String> {
    let meta = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if !meta.is_file() {
        return Err("not a regular file".into());
    }
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    fs::File::open(path)
        .and_then(|mut f| f.read_to_end(&mut bytes))
        .map_err(|e| e.to_string())?;
    decode(bytes)
}

/// Modification time and size: a cheap sign that a file changed.
pub type Stamp = (SystemTime, u64);

/// The file's text and new stamp if its stamp differs from `seen`. `None` if unchanged or unreadable.
pub fn read_if_changed(path: &Path, seen: Option<Stamp>) -> Option<(Stamp, String)> {
    let meta = fs::symlink_metadata(path).ok()?;
    // Stamped before reading, so a write during the read is caught by the next check.
    let stamp = (meta.modified().ok()?, meta.len());
    if seen == Some(stamp) {
        return None;
    }
    Some((stamp, read_text(path).ok()?))
}

/// Replace a regular file's contents atomically: write a sibling temp file with the same
/// permissions, then rename it over the original. A failed save leaves the original intact.
pub fn write_text(path: &Path, text: &str) -> io::Result<()> {
    use std::io::Write;
    let meta = fs::symlink_metadata(path)?;
    if !meta.is_file() {
        return Err(io::Error::other("not a regular file"));
    }
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::other("no file name"))?;
    let tmp = path.with_file_name(format!(".{}.slate-save", name.to_string_lossy()));
    let result = (|| {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(text.as_bytes())?;
        f.sync_all()?;
        fs::set_permissions(&tmp, meta.permissions())?;
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

pub fn decode(bytes: Vec<u8>) -> Result<String, String> {
    if bytes.contains(&0) {
        return Err("binary file (contains NUL bytes)".into());
    }
    String::from_utf8(bytes).map_err(|_| "not valid UTF-8".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("slate-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn sorts_dirs_first_then_alpha_and_skips_symlinks() {
        let d = tmp("sort");
        for f in ["b.sql", "A.sql", ".hidden"] {
            fs::write(d.join(f), "x").unwrap();
        }
        fs::create_dir(d.join("zdir")).unwrap();
        fs::create_dir(d.join("models")).unwrap();
        fs::write(d.join("models/inner.sql"), "x").unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(d.join("b.sql"), d.join("link.sql")).unwrap();
            std::os::unix::fs::symlink(d.join("models"), d.join("linkdir")).unwrap();
        }
        let names: Vec<_> = list_dir(&d).unwrap().into_iter().map(|e| e.name).collect();
        assert_eq!(names, ["models", "zdir", ".hidden", "A.sql", "b.sql"]);
    }

    #[test]
    fn list_is_one_level_and_missing_dir_errors() {
        let d = tmp("lazy");
        fs::create_dir_all(d.join("a/b")).unwrap();
        assert_eq!(list_dir(&d).unwrap().len(), 1);
        assert!(list_dir(&d.join("nope")).is_err());
    }

    #[test]
    fn reads_utf8_incl_empty_and_rejects_bad_input() {
        let d = tmp("read");
        fs::write(d.join("ok.sql"), "select 1 -- é").unwrap();
        fs::write(d.join("empty"), "").unwrap();
        fs::write(d.join("nul"), b"a\0b").unwrap();
        fs::write(d.join("bad"), [0xff, 0xfe, b'a']).unwrap();
        assert_eq!(read_text(&d.join("ok.sql")).unwrap(), "select 1 -- é");
        assert_eq!(read_text(&d.join("empty")).unwrap(), "");
        assert!(read_text(&d.join("nul")).is_err());
        assert!(read_text(&d.join("bad")).is_err());
        assert!(read_text(&d.join("missing")).is_err());
        assert!(read_text(&d).is_err());
    }

    #[test]
    fn read_if_changed_reports_each_change_once() {
        let d = tmp("changed");
        let f = d.join("m.sql");
        fs::write(&f, "old").unwrap();
        let (stamp, text) = read_if_changed(&f, None).unwrap();
        assert_eq!(text, "old");
        assert!(read_if_changed(&f, Some(stamp)).is_none());
        fs::write(&f, "newer").unwrap();
        let (stamp, text) = read_if_changed(&f, Some(stamp)).unwrap();
        assert_eq!(text, "newer");
        fs::remove_file(&f).unwrap();
        assert!(read_if_changed(&f, Some(stamp)).is_none()); // deleted: keep the buffer
    }

    #[test]
    fn write_replaces_contents_keeps_mode_and_leaves_no_temp() {
        use std::os::unix::fs::PermissionsExt;
        let d = tmp("write");
        let f = d.join("m.sql");
        fs::write(&f, "old").unwrap();
        fs::set_permissions(&f, fs::Permissions::from_mode(0o640)).unwrap();
        write_text(&f, "new é").unwrap();
        assert_eq!(read_text(&f).unwrap(), "new é");
        assert_eq!(
            fs::metadata(&f).unwrap().permissions().mode() & 0o777,
            0o640
        );
        assert_eq!(list_dir(&d).unwrap().len(), 1); // temp file renamed away
        assert!(write_text(&d.join("missing"), "x").is_err()); // never creates files
        assert!(write_text(&d, "x").is_err());
    }
}
