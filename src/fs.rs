//! Read-only filesystem helpers. Nothing here ever opens a file for writing.
use std::{
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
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
}
