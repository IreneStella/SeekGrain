//! opening a result at the page or moment that matched, in the app that opens its kind.
//!
//! Adapted from DigUp `shell/src-tauri/src/moments.rs` (commit dc2651a; the same in DigUp-RS 47fcd20; MIT,
//! Copyright (c) 2026 Abdur Rahim): the system's default app for the file is looked up, and when it is one known
//! to take a page or a start time on its command line it is told where; any other app just opens the file
//! (the caller falls back to the plain open).
//!
//! Differences from DigUp: Windows only (no Evince/Okular/GIO); the program is started detached with nothing of
//! SeekGrain's console; the page goes to PDFs only (a browser's `#page=` and the readers' page switches are PDF
//! ones); and the arguments are checked not to begin like a switch.

use std::path::{Path, PathBuf};

/// Opens `path` at `page` (from 1) or at `seconds` in its default app, when that app can be told where; false when
/// it can't (the caller opens it plainly).
pub fn open_at(path: &Path, page: Option<u32>, seconds: Option<f64>) -> bool {
    let Some(program) = default_app(path) else { return false };
    let Some(args) = arguments(&program, path, page, seconds) else { return false };
    match start(&program, &args) {
        Ok(()) => true,
        Err(error) => {
            eprintln!("SeekGrain: the default app didn't start: {error}");
            false
        }
    }
}

/// What `program` is given to show `path` at the page or the moment, if it's an app known to take one.
fn arguments(program: &Path, path: &Path, page: Option<u32>, seconds: Option<f64>) -> Option<Vec<String>> {
    let name = program.file_stem()?.to_string_lossy().to_lowercase();
    let file = path.to_str()?.to_owned();
    if file.starts_with('-') || file.starts_with('/') {
        return None;
    }
    if let Some(page) = page {
        let pdf = path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("pdf"));
        if !pdf || page == 0 {
            return None;
        }
        return match name.as_str() {
            "sumatrapdf" => Some(vec!["-page".into(), page.to_string(), file]),
            "acrobat" | "acrord32" => Some(vec!["/A".into(), format!("page={page}"), file]),
            // Browsers show PDFs and go to `#page=N`: Edge is Windows' usual PDF app.
            "msedge" | "chrome" | "brave" | "firefox" => {
                let mut url = tauri::Url::from_file_path(path).ok()?;
                url.set_fragment(Some(&format!("page={page}")));
                Some(vec![url.to_string()])
            }
            _ => None,
        };
    }
    let seconds = seconds.filter(|seconds| seconds.is_finite() && *seconds > 0.0)?;
    match name.as_str() {
        "vlc" => Some(vec![format!("--start-time={seconds:.1}"), file]),
        "mpv" => Some(vec![format!("--start={seconds:.1}"), file]),
        "mpc-hc" | "mpc-hc64" | "mpc-be" | "mpc-be64" => {
            Some(vec![file, "/start".into(), ((seconds * 1000.0) as u64).to_string()])
        }
        _ => None,
    }
}

/// The program that opens `path` by default: the association for its extension.
#[cfg(windows)]
fn default_app(path: &Path) -> Option<PathBuf> {
    use windows::{
        Win32::UI::Shell::{ASSOCF_NONE, ASSOCSTR_EXECUTABLE, AssocQueryStringW},
        core::{PCWSTR, PWSTR},
    };
    let extension = path.extension()?.to_string_lossy().to_string();
    let wide: Vec<u16> = format!(".{extension}").encode_utf16().chain([0]).collect();
    let mut buffer = [0u16; 1024];
    let mut length = buffer.len() as u32;
    // SAFETY: the extension is NUL-terminated, the buffer holds `length` characters and gets the count written back.
    let result = unsafe {
        AssocQueryStringW(
            ASSOCF_NONE,
            ASSOCSTR_EXECUTABLE,
            PCWSTR(wide.as_ptr()),
            PCWSTR::null(),
            Some(PWSTR(buffer.as_mut_ptr())),
            &mut length,
        )
    };
    (result.is_ok() && length > 1).then(|| PathBuf::from(String::from_utf16_lossy(&buffer[..length as usize - 1])))
}

#[cfg(not(windows))]
fn default_app(_: &Path) -> Option<PathBuf> {
    None
}

/// Starts `program` with `args`, detached from SeekGrain (no console, not waited for).
fn start(program: &Path, args: &[String]) -> std::io::Result<()> {
    let mut command = std::process::Command::new(program);
    command
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        command.creation_flags(DETACHED_PROCESS);
    }
    command.spawn().map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_app_is_told_where_its_way() {
        let pdf = Path::new(r"C:\Users\me\My Papers\report.pdf");
        let page = |program: &str| arguments(Path::new(program), pdf, Some(3), None);
        let file = pdf.to_str().unwrap().to_owned();
        assert_eq!(page(r"C:\Tools\SumatraPDF.exe"), Some(vec!["-page".to_string(), "3".into(), file.clone()]));
        assert_eq!(page("Acrobat.exe"), Some(vec!["/A".to_string(), "page=3".into(), file.clone()]));
        let url = page("msedge.exe").unwrap();
        assert!(url[0].starts_with("file:///") && url[0].ends_with("My%20Papers/report.pdf#page=3"), "{url:?}");
        assert_eq!(page("notepad.exe"), None);
        assert_eq!(arguments(Path::new("SumatraPDF.exe"), Path::new(r"C:\a\b.docx"), Some(3), None), None, "PDFs only");
        let video = Path::new(r"D:\clips\clip.mp4");
        let moment = |program: &str| arguments(Path::new(program), video, None, Some(6.08));
        assert_eq!(moment("vlc.exe"), Some(vec!["--start-time=6.1".to_string(), r"D:\clips\clip.mp4".into()]));
        assert_eq!(moment("mpv.exe"), Some(vec!["--start=6.1".to_string(), r"D:\clips\clip.mp4".into()]));
        assert_eq!(
            moment("mpc-hc64.exe"),
            Some(vec![r"D:\clips\clip.mp4".to_string(), "/start".into(), "6080".into()])
        );
        assert_eq!(moment("Video.UI.exe"), None);
        assert_eq!(arguments(Path::new("vlc.exe"), video, None, None), None);
        assert_eq!(arguments(Path::new("vlc.exe"), video, None, Some(0.0)), None, "the start: a plain open");
    }

    /// Windows knows an app for text files: Notepad, unless the person chose another.
    #[cfg(windows)]
    #[test]
    fn finds_the_default_app() {
        let program = default_app(Path::new(r"C:\x\notes.txt")).expect("an app for .txt");
        assert!(program.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("exe")), "{program:?}");
    }
}
