
use std::{
    fs,
    path::{Component, Path, PathBuf, Prefix},
};

/// `path` written the one way, on its letters alone: `/` as `\`, no `\\?\` prefix, `.` and `..` resolved, no
/// separator or trailing dot/space after the last name (Windows drops those), an upper-case drive letter.
pub fn lexical(path: &Path) -> PathBuf {
    let text = path.to_string_lossy().replace('/', "\\");
    let text = if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = text.strip_prefix(r"\\?\") {
        rest.to_owned()
    } else {
        text
    };
    let mut out = PathBuf::new();
    let mut names = 0usize;
    for part in Path::new(&text).components() {
        match part {
            Component::Prefix(prefix) => match prefix.kind() {
                Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => {
                    out.push(format!("{}:", char::from(letter).to_ascii_uppercase()));
                }
                _ => out.push(prefix.as_os_str()),
            },
            Component::RootDir => out.push("\\"),
            Component::CurDir => {}
            Component::ParentDir => {
                if names > 0 {
                    out.pop();
                    names -= 1;
                }
            }
            Component::Normal(name) => {
                let name = name.to_string_lossy();
                let trimmed = name.trim_end_matches(['.', ' ']);
                out.push(if trimmed.is_empty() { name.as_ref() } else { trimmed });
                names += 1;
            }
        }
    }
    out
}

pub fn is_whole(path: &Path) -> bool {
    lexical(path).is_absolute()
}

/// The real place of `path` when it is there (see the module's note), else its [`lexical`] spelling.
pub fn chosen(path: &Path) -> PathBuf {
    let written = lexical(path);
    match fs::canonicalize(&written) {
        Ok(real) => {
            let real = lexical(&real);
            let unc = |path: &Path| path.to_string_lossy().starts_with(r"\\");
            if unc(&real) && !unc(&written) { written } else { real }
        }
        Err(_) => written,
    }
}

/// What two paths are compared by: the [`chosen`] spelling, without regard to case.
pub fn key(path: &Path) -> String {
    let text = chosen(path).to_string_lossy().to_lowercase();
    let trimmed = text.trim_end_matches('\\');
    if trimmed.ends_with(':') { format!("{trimmed}\\") } else { trimmed.to_owned() }
}

/// `inner` lies inside `outer` (not `outer` itself), both given as [`key`]s.
pub fn key_is_inside(inner: &str, outer: &str) -> bool {
    inner.len() > outer.len()
        && inner.starts_with(outer)
        && (outer.ends_with('\\') || inner.as_bytes()[outer.len()] == b'\\')
}

/// The part of `inner` below `outer` (keys as [`key`] makes them), with `inner`'s own letters: the
/// [`chosen`] spelling of `inner` past as many characters as `outer`'s key has. None when it isn't inside.
pub fn below(inner: &Path, outer: &Path) -> Option<PathBuf> {
    let (inner_key, outer_key) = (key(inner), key(outer));
    if !key_is_inside(&inner_key, &outer_key) {
        return None;
    }
    let spelled = chosen(inner).to_string_lossy().into_owned();
    // Lower-casing keeps the length of the text Windows paths are made of; if it didn't, say no rather than cut
    // the name in the wrong place.
    if spelled.len() != inner_key.len() && spelled.trim_end_matches('\\').len() != inner_key.len() {
        return None;
    }
    let rest = spelled.get(outer_key.len()..)?.trim_start_matches('\\');
    (!rest.is_empty()).then(|| PathBuf::from(rest))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spellings_on_the_letters() {
        let same = |a: &str, b: &str| assert_eq!(lexical(Path::new(a)), PathBuf::from(b), "{a}");
        same(r"D:\Photos", r"D:\Photos");
        same(r"d:\Photos\", r"D:\Photos");
        same("d:/Photos/2024/", r"D:\Photos\2024");
        same(r"\\?\D:\Photos", r"D:\Photos");
        same(r"D:\Photos\2024\..\.\", r"D:\Photos");
        same(r"D:\Photos\..\..\..", r"D:\");
        same(r"D:\Photos.\2024 ", r"D:\Photos\2024");
        same(r"\\?\UNC\server\share\x", r"\\server\share\x");
        same("d:", "D:");
        same(r"d:\", r"D:\");
        assert!(is_whole(Path::new(r"D:\Photos")) && is_whole(Path::new(r"\\server\share\x")) && is_whole(Path::new(r"\\?\D:\x")));
        assert!(!is_whole(Path::new("photos")) && !is_whole(Path::new("D:photos")) && !is_whole(Path::new(r"\photos")));
    }

    #[test]
    fn keys_and_insides() {
        assert_eq!(key(Path::new(r"Q:\No Such\Folder\")), r"q:\no such\folder");
        assert_eq!(key(Path::new("q:")), r"q:\");
        assert!(key_is_inside(r"q:\a\b", r"q:\a"));
        assert!(key_is_inside(r"q:\a", r"q:\"));
        assert!(!key_is_inside(r"q:\ab", r"q:\a"));
        assert!(!key_is_inside(r"q:\a", r"q:\a"));
        assert_eq!(below(Path::new(r"Q:\A\b\C"), Path::new(r"q:\a")), Some(PathBuf::from(r"b\C")));
        assert_eq!(below(Path::new(r"Q:\A"), Path::new(r"q:\a")), None);
        assert_eq!(below(Path::new(r"Q:\AB"), Path::new(r"q:\a")), None);
    }

    fn fresh(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("seekgrain-identity-{tag}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        chosen(&dir)
    }

    /// The real place: case as it is on disk, and a junction leading to a folder names that folder.
    #[cfg(windows)]
    #[test]
    fn real_places() {
        let dir = fresh("real");
        let real = dir.join("Real Photos");
        fs::create_dir_all(real.join("2024")).unwrap();
        let upper = PathBuf::from(real.to_string_lossy().to_uppercase());
        assert_eq!(chosen(&upper), real, "case as on disk");
        let link = dir.join("link");
        let made = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&link)
            .arg(&real)
            .output()
            .unwrap();
        assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));
        assert_eq!(chosen(&link), real, "a junction names the folder it leads to");
        assert_eq!(key(&link.join("2024")), key(&real.join("2024")));
        assert_eq!(below(&link.join("2024"), &real), Some(PathBuf::from("2024")));
        // Removing the junction leaves the folder it led to.
        fs::remove_dir(&link).unwrap();
        assert!(real.join("2024").exists());
    }

    /// A short (8.3) name names the folder of the long one, where the volume makes short names.
    #[cfg(windows)]
    #[test]
    fn short_names() {
        use std::os::windows::ffi::{OsStrExt, OsStringExt};
        let dir = fresh("short");
        let long = dir.join("A long folder name");
        fs::create_dir_all(&long).unwrap();
        let wide: Vec<u16> = long.as_os_str().encode_wide().chain([0]).collect();
        let mut buffer = vec![0u16; 1024];
        // SAFETY: both buffers are NUL-terminated or sized as told.
        let length = unsafe {
            windows::Win32::Storage::FileSystem::GetShortPathNameW(
                windows::core::PCWSTR(wide.as_ptr()),
                Some(&mut buffer),
            )
        } as usize;
        let short = PathBuf::from(std::ffi::OsString::from_wide(&buffer[..length.min(buffer.len())]));
        if length == 0 || short == long {
            eprintln!("this volume makes no short names; nothing to compare");
            return;
        }
        assert_eq!(chosen(&short), long);
        assert_eq!(key(&short), key(&long));
    }
}
