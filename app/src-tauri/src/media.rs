
use std::{
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
};

use tauri::http::{Request, Response, StatusCode, header};

use crate::access::{Identity, Purpose};

pub const WITHDRAWN: &str = "media-withdrawn";

/// Open tickets at most (one viewer per window plays one file; a few windows and quick switching).
const MOST_TICKETS: usize = 8;
/// Bytes served per range request at most; the media element asks for the next range as it plays.
const MOST_BYTES: u64 = 2 * 1024 * 1024;

struct Ticket {
    token: String,
    owner: String,
    path: PathBuf,
    identity: Identity,
}

#[derive(Default)]
pub struct Playing {
    tickets: Mutex<Vec<Ticket>>,
    #[cfg(test)]
    after_read: Mutex<Option<Box<dyn Fn() + Send>>>,
}

/// What a request was answered with (tests look at this rather than at the response).
#[derive(Debug, PartialEq, Eq)]
pub enum Served {
    Bytes { status: u16, start: u64, end: u64, total: u64 },
    NoTicket,
    Refused,
    OtherFile,
    BadRange,
    Failed,
}

pub fn kind_of(path: &Path) -> Option<&'static str> {
    let extension = path.extension()?.to_string_lossy().to_lowercase();
    Some(match extension.as_str() {
        "mp4" | "m4v" => "video/mp4",
        "mov" => "video/quicktime",
        "webm" => "video/webm",
        "mkv" => "video/x-matroska",
        "avi" => "video/x-msvideo",
        "mp3" => "audio/mpeg",
        "m4a" | "aac" => "audio/mp4",
        "wav" => "audio/wav",
        "ogg" | "oga" | "opus" => "audio/ogg",
        "flac" => "audio/flac",
        _ => return None,
    })
}

impl Playing {
    /// Admit `path` for `owner` (a window) and return the ticket's token.
    pub fn allow(&self, owner: &str, path: &Path) -> Result<String, String> {
        if kind_of(path).is_none() {
            return Err("这不是寻微可以播放的音频或视频。".into());
        }
        let pin = admit_for(owner, path).map_err(|refused| refused.says().to_owned())?;
        let identity = pin.identity().ok_or("SeekGrain couldn't tell which file that is.")?;
        let token = crate::embed::secret();
        let mut tickets = self.lock();
        // One ticket per window: showing another file ends the one before.
        tickets.retain(|ticket| ticket.owner != owner);
        if tickets.len() >= MOST_TICKETS {
            tickets.remove(0);
        }
        tickets.push(Ticket {
            token: token.clone(),
            owner: owner.to_owned(),
            path: path.to_path_buf(),
            identity,
        });
        Ok(token)
    }

    /// The page stopped playing `token` (viewer closed or another file shown).
    pub fn stop(&self, token: &str) {
        self.lock().retain(|ticket| ticket.token != token);
    }

    pub fn withdraw(&self) -> Vec<(String, String)> {
        let mut dropped = Vec::new();
        self.lock().retain(|ticket| {
            let kept = admit_for(&ticket.owner, &ticket.path).is_ok();
            if !kept {
                dropped.push((ticket.owner.clone(), ticket.token.clone()));
            }
            kept
        });
        dropped
    }

    #[cfg(test)]
    pub fn count(&self) -> usize {
        self.lock().len()
    }

    pub fn respond(&self, request: &Request<Vec<u8>>) -> Response<Vec<u8>> {
        let token = request.uri().path().trim_start_matches('/');
        let range = request
            .headers()
            .get(header::RANGE)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned);
        let mut body = Vec::new();
        let (served, kind) = self.serve(token, range.as_deref(), &mut body);
        let builder = Response::builder()
            .header(header::CACHE_CONTROL, "no-store")
            .header("X-Content-Type-Options", "nosniff");
        let response = match served {
            Served::Bytes { status, start, end, total } => {
                let builder = builder
                    .status(status)
                    .header(header::CONTENT_TYPE, kind)
                    .header(header::ACCEPT_RANGES, "bytes")
                    .header(header::CONTENT_LENGTH, body.len());
                let builder = if status == 206 {
                    builder.header(header::CONTENT_RANGE, format!("bytes {start}-{end}/{total}"))
                } else {
                    builder
                };
                builder.body(body)
            }
            Served::BadRange => builder.status(StatusCode::RANGE_NOT_SATISFIABLE).body(Vec::new()),
            Served::NoTicket => builder.status(StatusCode::NOT_FOUND).body(Vec::new()),
            Served::Refused | Served::OtherFile => builder.status(StatusCode::FORBIDDEN).body(Vec::new()),
            Served::Failed => builder.status(StatusCode::INTERNAL_SERVER_ERROR).body(Vec::new()),
        };
        response.unwrap_or_else(|_| Response::new(Vec::new()))
    }

    /// Serve `range` of `token`'s file into `body`.
    pub fn serve(&self, token: &str, range: Option<&str>, body: &mut Vec<u8>) -> (Served, &'static str) {
        let Some((owner, path, identity)) = self
            .lock()
            .iter()
            .find(|ticket| ticket.token == token)
            .map(|ticket| (ticket.owner.clone(), ticket.path.clone(), ticket.identity))
        else {
            return (Served::NoTicket, "");
        };
        let kind = kind_of(&path).unwrap_or("application/octet-stream");
        let Ok(pin) = admit_for(&owner, &path) else {
            self.stop(token);
            return (Served::Refused, kind);
        };
        if pin.identity() != Some(identity) {
            self.stop(token);
            return (Served::OtherFile, kind);
        }
        let Ok(total) = pin.file().metadata().map(|metadata| metadata.len()) else {
            return (Served::Failed, kind);
        };
        let (status, start, end) = match range {
            None if total <= MOST_BYTES => (200, 0, total.saturating_sub(1)),
            None => (206, 0, MOST_BYTES - 1),
            Some(range) => match parse_range(range, total) {
                Some((start, end)) => (206, start, end.min(start + MOST_BYTES - 1)),
                None => return (Served::BadRange, kind),
            },
        };
        if total == 0 {
            return (Served::Bytes { status: 200, start: 0, end: 0, total }, kind);
        }
        body.resize((end - start + 1) as usize, 0);
        if read_at(pin.file(), start, body).is_err() {
            body.clear();
            return (Served::Failed, kind);
        }
        #[cfg(test)]
        if let Some(hook) = &*self.after_read.lock().unwrap_or_else(PoisonError::into_inner) {
            hook();
        }
        let still = self.lock().iter().any(|ticket| ticket.token == token) && admit_for(&owner, &path).is_ok();
        if !still {
            body.clear();
            self.stop(token);
            return (Served::Refused, kind);
        }
        (Served::Bytes { status, start, end, total }, kind)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Vec<Ticket>> {
        self.tickets.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn admit_for(owner: &str, path: &Path) -> Result<crate::access::Pin, crate::access::Refusal> {
    crate::access::on_behalf(Some(crate::access::Behalf::showing_in(owner)), || {
        crate::access::admit(path, Purpose::Show)
    })
}

/// The first range of a `Range: bytes=…` header, as inclusive `(start, end)` within `total` bytes.
pub fn parse_range(header: &str, total: u64) -> Option<(u64, u64)> {
    let spec = header.trim().strip_prefix("bytes=")?.split(',').next()?.trim();
    let (from, to) = spec.split_once('-')?;
    if total == 0 {
        return None;
    }
    let (start, end) = if from.is_empty() {
        let suffix: u64 = to.trim().parse().ok()?;
        if suffix == 0 {
            return None;
        }
        (total.saturating_sub(suffix), total - 1)
    } else {
        let start: u64 = from.trim().parse().ok()?;
        let end = if to.trim().is_empty() { total - 1 } else { to.trim().parse::<u64>().ok()?.min(total - 1) };
        (start, end)
    };
    (start <= end && start < total).then_some((start, end))
}

#[cfg(windows)]
fn read_at(file: &std::fs::File, start: u64, buffer: &mut [u8]) -> std::io::Result<()> {
    use std::os::windows::fs::FileExt;
    let mut done = 0;
    while done < buffer.len() {
        let read = file.seek_read(&mut buffer[done..], start + done as u64)?;
        if read == 0 {
            return Err(std::io::ErrorKind::UnexpectedEof.into());
        }
        done += read;
    }
    Ok(())
}

#[cfg(not(windows))]
fn read_at(file: &std::fs::File, start: u64, buffer: &mut [u8]) -> std::io::Result<()> {
    use std::os::unix::fs::FileExt;
    file.read_exact_at(buffer, start)
}

#[cfg(all(test, windows))]
mod tests {
    use std::{fs, sync::Arc};

    use super::*;
    use crate::access::{Grants, Scope};

    struct Chosen {
        root: PathBuf,
        grants: Grants,
        open: std::sync::atomic::AtomicBool,
    }

    impl Scope for Chosen {
        fn root_for(&self, path: &Path, _purpose: Purpose) -> Option<PathBuf> {
            (self.open.load(std::sync::atomic::Ordering::SeqCst) && path.starts_with(&self.root)).then(|| self.root.clone())
        }
        fn grants(&self) -> &Grants {
            &self.grants
        }
    }

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("seekgrain-media-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn chosen(root: &Path) -> Arc<Chosen> {
        let scope = Arc::new(Chosen {
            root: root.to_path_buf(),
            grants: Grants::default(),
            open: true.into(),
        });
        let weak: std::sync::Weak<dyn Scope> = Arc::downgrade(&(scope.clone() as Arc<dyn Scope>));
        crate::access::register(weak);
        scope
    }

    #[test]
    fn ranges_are_read_from_the_admitted_file() {
        let dir = folder("ranges");
        let file = dir.join("clip.mp4");
        let bytes: Vec<u8> = (0..=255u8).cycle().take(5000).collect();
        fs::write(&file, &bytes).unwrap();
        let _scope = chosen(&dir);
        let playing = Playing::default();
        let token = playing.allow("main", &file).unwrap();
        let mut body = Vec::new();
        let (served, kind) = playing.serve(&token, Some("bytes=100-199"), &mut body);
        assert_eq!(served, Served::Bytes { status: 206, start: 100, end: 199, total: 5000 });
        assert_eq!(kind, "video/mp4");
        assert_eq!(body, bytes[100..200]);
        let (served, _) = playing.serve(&token, Some("bytes=-10"), &mut body);
        assert_eq!(served, Served::Bytes { status: 206, start: 4990, end: 4999, total: 5000 });
        assert_eq!(playing.serve(&token, Some("bytes=6000-"), &mut body).0, Served::BadRange);
        assert_eq!(playing.serve("not-a-ticket", None, &mut body).0, Served::NoTicket);
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_file_swapped_in_at_the_same_path_is_not_served() {
        let dir = folder("swap");
        let file = dir.join("song.mp3");
        fs::write(&file, b"the song that was checked").unwrap();
        let _scope = chosen(&dir);
        let playing = Playing::default();
        let token = playing.allow("main", &file).unwrap();
        // Replaced between the check and playback: same path, another file.
        fs::remove_file(&file).unwrap();
        fs::write(&file, b"another file entirely").unwrap();
        let mut body = Vec::new();
        assert_eq!(playing.serve(&token, Some("bytes=0-"), &mut body).0, Served::OtherFile);
        assert!(body.is_empty());
        // The ticket is gone for good.
        assert_eq!(playing.serve(&token, Some("bytes=0-"), &mut body).0, Served::NoTicket);
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn playback_stops_when_the_folder_is_no_longer_chosen_or_the_viewer_stops() {
        let dir = folder("withdrawn");
        let file = dir.join("talk.wav");
        fs::write(&file, vec![7u8; 1000]).unwrap();
        let scope = chosen(&dir);
        let playing = Playing::default();
        let token = playing.allow("main", &file).unwrap();
        let mut body = Vec::new();
        assert!(matches!(playing.serve(&token, Some("bytes=0-99"), &mut body).0, Served::Bytes { .. }));
        // The folder is taken out of the index: the next read is refused, before withdraw runs.
        scope.open.store(false, std::sync::atomic::Ordering::SeqCst);
        assert_eq!(playing.serve(&token, Some("bytes=100-199"), &mut body).0, Served::Refused);
        scope.open.store(true, std::sync::atomic::Ordering::SeqCst);
        assert_eq!(playing.serve(&token, Some("bytes=100-199"), &mut body).0, Served::NoTicket);
        // A new ticket, then the viewer stops: gone.
        let token = playing.allow("main", &file).unwrap();
        playing.stop(&token);
        assert_eq!(playing.serve(&token, None, &mut body).0, Served::NoTicket);
        // One ticket per window: showing another file ends the one before.
        let first = playing.allow("main", &file).unwrap();
        let _second = playing.allow("main", &file).unwrap();
        assert_eq!(playing.serve(&first, None, &mut body).0, Served::NoTicket);
        assert_eq!(playing.count(), 1);
        // A withdraw after the folder goes drops what is left.
        scope.open.store(false, std::sync::atomic::Ordering::SeqCst);
        assert_eq!(playing.withdraw(), vec![("main".to_owned(), _second.clone())]);
        assert_eq!(playing.count(), 0);
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_grant_that_ends_stops_playback_of_a_handed_over_file() {
        let dir = folder("granted");
        let outside = dir.join("memo.m4a");
        fs::write(&outside, vec![1u8; 300]).unwrap();
        // A scope whose chosen folder is elsewhere: the file is readable only through the grant.
        let scope = chosen(&dir.join("chosen"));
        assert!(scope.grants.grant_for("main", &outside));
        let playing = Playing::default();
        let token = playing.allow("main", &outside).unwrap();
        let mut body = Vec::new();
        assert!(matches!(playing.serve(&token, Some("bytes=0-9"), &mut body).0, Served::Bytes { .. }));
        // The search box no longer holds it.
        scope.grants.keep("main", &[]);
        assert_eq!(playing.serve(&token, Some("bytes=10-19"), &mut body).0, Served::Refused);
        assert!(playing.allow("main", &outside).is_err());
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_read_in_flight_when_the_folder_goes_is_not_handed_over() {
        let dir = folder("in-flight");
        let file = dir.join("long.wav");
        fs::write(&file, vec![9u8; 4000]).unwrap();
        let scope = chosen(&dir);
        let playing = Playing::default();
        let token = playing.allow("main", &file).unwrap();
        let gone = scope.clone();
        *playing.after_read.lock().unwrap() = Some(Box::new(move || gone.open.store(false, std::sync::atomic::Ordering::SeqCst)));
        let mut body = Vec::new();
        assert_eq!(playing.serve(&token, Some("bytes=0-999"), &mut body).0, Served::Refused);
        assert!(body.is_empty(), "bytes read before the folder went were handed over");
        *playing.after_read.lock().unwrap() = None;
        scope.open.store(true, std::sync::atomic::Ordering::SeqCst);
        assert_eq!(playing.serve(&token, Some("bytes=0-9"), &mut body).0, Served::NoTicket);
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_grant_plays_only_in_its_own_window() {
        let dir = folder("window");
        let outside = dir.join("memo.mp3");
        fs::write(&outside, vec![1u8; 100]).unwrap();
        let scope = chosen(&dir.join("chosen"));
        assert!(scope.grants.grant_for("widget", &outside));
        let playing = Playing::default();
        assert!(playing.allow("main", &outside).is_err());
        assert!(playing.allow("widget", &outside).is_ok());
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn ranges_parse_as_browsers_send_them() {
        assert_eq!(parse_range("bytes=0-", 10), Some((0, 9)));
        assert_eq!(parse_range("bytes=2-5", 10), Some((2, 5)));
        assert_eq!(parse_range("bytes=2-50", 10), Some((2, 9)));
        assert_eq!(parse_range("bytes=-3", 10), Some((7, 9)));
        assert_eq!(parse_range("bytes=0-1, 4-5", 10), Some((0, 1)));
        assert_eq!(parse_range("bytes=10-", 10), None);
        assert_eq!(parse_range("bytes=5-2", 10), None);
        assert_eq!(parse_range("items=0-1", 10), None);
    }
}
