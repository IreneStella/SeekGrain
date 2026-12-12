
use std::{
    fs::File,
    io,
    path::{Component, Path, PathBuf},
    sync::{Arc, Mutex, PoisonError, Weak},
    time::{Duration, Instant},
};

/// How long a file picked or dropped for a query may be read at most.
pub const GRANT_FOR: Duration = Duration::from_secs(30 * 60);
const OFFER_FOR: Duration = Duration::from_secs(20);
/// Most files held by grants at once (a query takes at most `examples::MOST_FILES`).
const MOST_GRANTS: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Purpose {
    /// Reading to index it (the indexing reader): the file's type has to be one being indexed.
    Index,
    /// Reading to show it: previews, thumbnails, snippets, code views, playback.
    Show,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    Sensitive,
    NotChosen,
    ThroughLink,
    Gone,
    InUse,
}

impl Refusal {
    /// The reason in the English the rest of the back end uses; `failureText.ts` shows it in Chinese.
    pub fn says(self) -> &'static str {
        match self {
            Self::Sensitive => "it looks like a key, password or credential file, so SeekGrain doesn't open it",
            Self::NotChosen => "it isn't in a folder you chose to index",
            Self::ThroughLink => "the way to it goes through a link or junction out of the chosen folder",
            Self::Gone => "it was moved or deleted",
            Self::InUse => "another program has it open and doesn't let it be read",
        }
    }
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.says())
    }
}

/// A file held open so that it (and the folders above it) can't be renamed, moved or deleted. The handle
/// is only held (until the pin is dropped), never read through: readers open the path again, which still
/// names the same file while it is pinned.
#[derive(Debug)]
pub struct Pin {
    _held: File,
}

impl Pin {
    pub fn file(&self) -> &File {
        &self._held
    }

    /// The pinned file's volume and file id.
    pub fn identity(&self) -> Option<Identity> {
        os::identity(&self._held).ok()
    }
}

pub type Identity = os::Identity;

/// What may be read: implemented by the index.
pub trait Scope: Send + Sync {
    /// The chosen folder `path` would be read under for `purpose`, or `None` if it isn't covered.
    fn root_for(&self, path: &Path, purpose: Purpose) -> Option<PathBuf>;
    fn grants(&self) -> &Grants;
}

static SCOPES: Mutex<Vec<Weak<dyn Scope>>> = Mutex::new(Vec::new());

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Behalf {
    pub window: String,
    pub searching: bool,
}

impl Behalf {
    /// Showing a file in `window` (thumbnail, preview, playback).
    pub fn showing_in(window: &str) -> Self {
        Self { window: window.to_owned(), searching: false }
    }

    /// Searching with a file in `window`'s search box (reading it to make its vectors, and showing it).
    pub fn searching_in(window: &str) -> Self {
        Self { window: window.to_owned(), searching: true }
    }

    fn may_use_grant_for(&self, purpose: Purpose) -> bool {
        match purpose {
            Purpose::Show => true,
            Purpose::Index => self.searching,
        }
    }
}

thread_local! {
    static BEHALF: std::cell::RefCell<Option<Behalf>> = const { std::cell::RefCell::new(None) };
}

/// The behalf reads on this thread are made on, to take along to another thread.
pub fn behalf() -> Option<Behalf> {
    BEHALF.with(|now| now.borrow().clone())
}

/// Runs `work` with reads made on `behalf` (none: for no window), then puts back what was there.
pub fn on_behalf<T>(behalf: Option<Behalf>, work: impl FnOnce() -> T) -> T {
    struct Restore(Option<Behalf>);
    impl Drop for Restore {
        fn drop(&mut self) {
            let before = self.0.take();
            BEHALF.with(|now| *now.borrow_mut() = before);
        }
    }
    let before = BEHALF.with(|now| now.replace(behalf));
    let _restore = Restore(before);
    work()
}

/// Called when an index opens. (Tests open several at once; the app opens one.)
pub fn register(scope: Weak<dyn Scope>) {
    let mut scopes = SCOPES.lock().unwrap_or_else(PoisonError::into_inner);
    scopes.retain(|scope| scope.strong_count() > 0);
    scopes.push(scope);
}

fn scopes() -> Vec<Arc<dyn Scope>> {
    SCOPES
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .filter_map(Weak::upgrade)
        .collect()
}

/// May `path`'s content be read for `purpose`? Yes comes with the pin to hold while reading.
pub fn admit(path: &Path, purpose: Purpose) -> Result<Pin, Refusal> {
    if crate::privacy::is_sensitive(path) {
        return Err(Refusal::Sensitive);
    }
    let mut refusal = Refusal::NotChosen;
    let behalf = behalf().filter(|behalf| behalf.may_use_grant_for(purpose));
    for scope in scopes() {
        if let Some(root) = scope.root_for(path, purpose) {
            match pin_below(path, &root) {
                Ok(pin) => return Ok(pin),
                Err(why) => refusal = why,
            }
        }
        if let Some(behalf) = &behalf
            && let Some(pin) = scope.grants().pin(path, &behalf.window)
        {
            return Ok(pin);
        }
    }
    Err(refusal)
}

/// Pin `path`, which must lie below the chosen folder `root`, after checking that the way there stays
/// inside it.
pub fn pin_below(path: &Path, root: &Path) -> Result<Pin, Refusal> {
    if crate::privacy::is_sensitive(path) {
        return Err(Refusal::Sensitive);
    }
    let Ok(below) = path.strip_prefix(root) else {
        return Err(Refusal::NotChosen);
    };
    if crate::privacy::leaves_the_root(path, root) {
        return Err(if path.exists() { Refusal::ThroughLink } else { Refusal::Gone });
    }
    let file = os::open_pinned(path).map_err(refusal_of)?;
    if file.metadata().is_ok_and(|metadata| metadata.file_type().is_symlink()) {
        return Err(Refusal::ThroughLink);
    }
    // Between `leaves_the_root` and the open, a folder on the way could have been swapped for a junction.
    // The handle knows where it really is: it has to be the chosen folder's real place plus `below`.
    let opened = os::final_path(&file).map_err(refusal_of)?;
    let root_now = os::final_path_of(root).map_err(refusal_of)?;
    let mut expected = root_now.trim_end_matches('\\').to_owned();
    for part in below.components() {
        let Component::Normal(name) = part else {
            return Err(Refusal::ThroughLink);
        };
        expected.push('\\');
        expected.push_str(&name.to_string_lossy());
    }
    if !same_path(&opened, &expected) {
        return Err(Refusal::ThroughLink);
    }
    Ok(Pin { _held: file })
}

fn lock_list<T>(list: &Mutex<Vec<T>>) -> std::sync::MutexGuard<'_, Vec<T>> {
    list.lock().unwrap_or_else(PoisonError::into_inner)
}

fn same_path(a: &str, b: &str) -> bool {
    a.trim_end_matches('\\').to_lowercase() == b.trim_end_matches('\\').to_lowercase()
}

fn refusal_of(error: io::Error) -> Refusal {
    match error.raw_os_error() {
        // ERROR_SHARING_VIOLATION, ERROR_LOCK_VIOLATION
        Some(32 | 33) => Refusal::InUse,
        _ => Refusal::Gone,
    }
}

/// Files the user handed over for a query, each readable while it is one of its window's search files
/// and for [`GRANT_FOR`] at most.
#[derive(Default)]
pub struct Grants {
    granted: Mutex<Vec<Grant>>,
    offered: Mutex<Vec<Offer>>,
}

struct Grant {
    /// The window (webview label) whose search box holds the file.
    owner: String,
    /// The path as the user handed it over (what the page names it by).
    given: PathBuf,
    final_path: String,
    identity: os::Identity,
    until: Instant,
}

/// Files dropped on a window, not yet granted.
struct Offer {
    owner: String,
    paths: Vec<PathBuf>,
    at: Instant,
}

impl Grants {
    /// The user picked `path` for `owner`'s search (the file dialog the back end itself opened).
    pub fn grant_for(&self, owner: &str, path: &Path) -> bool {
        self.grant_as(owner, path)
    }

    #[cfg(test)]
    pub fn grant(&self, path: &Path) -> bool {
        self.grant_as("", path)
    }

    pub fn offer(&self, owner: &str, paths: Vec<PathBuf>) {
        let mut offered = lock_list(&self.offered);
        let now = Instant::now();
        offered.retain(|offer| offer.owner != owner && now.duration_since(offer.at) < OFFER_FOR);
        offered.push(Offer {
            owner: owner.to_owned(),
            paths,
            at: now,
        });
    }

    pub fn accept(&self, owner: &str, paths: &[PathBuf]) -> Vec<PathBuf> {
        let offer = {
            let mut offered = lock_list(&self.offered);
            let at = offered.iter().position(|offer| offer.owner == owner);
            at.map(|at| offered.remove(at))
        };
        let Some(offer) = offer.filter(|offer| offer.at.elapsed() < OFFER_FOR) else {
            return Vec::new();
        };
        paths
            .iter()
            .filter(|path| offer.paths.iter().any(|dropped| dropped == *path))
            .filter(|path| self.grant_as(owner, path))
            .cloned()
            .collect()
    }

    pub fn keep(&self, owner: &str, paths: &[PathBuf]) -> Vec<PathBuf> {
        let mut ended = Vec::new();
        let now = Instant::now();
        self.lock().retain(|grant| {
            let kept = grant.until > now && (grant.owner != owner || paths.iter().any(|path| *path == grant.given));
            if !kept {
                ended.push(grant.given.clone());
            }
            kept
        });
        if paths.is_empty() {
            lock_list(&self.offered).retain(|offer| offer.owner != owner);
        }
        ended
    }

    pub fn lapse(&self, now: Instant) -> Vec<PathBuf> {
        let mut ended = Vec::new();
        self.lock().retain(|grant| {
            let kept = grant.until > now;
            if !kept {
                ended.push(grant.given.clone());
            }
            kept
        });
        ended
    }

    /// The files granted now (tests).
    #[cfg(test)]
    pub fn count(&self) -> usize {
        self.lock().len()
    }

    /// The user picked or dropped `path`. Sensitive files, folders and links are not granted.
    fn grant_as(&self, owner: &str, path: &Path) -> bool {
        if crate::privacy::is_sensitive(path) {
            return false;
        }
        let Ok(metadata) = std::fs::symlink_metadata(path) else {
            return false;
        };
        if !metadata.is_file() {
            return false;
        }
        let Ok(file) = os::open_pinned(path) else {
            return false;
        };
        let (Ok(final_path), Ok(identity)) = (os::final_path(&file), os::identity(&file)) else {
            return false;
        };
        let mut granted = self.lock();
        let now = Instant::now();
        granted.retain(|grant| grant.until > now && !(grant.owner == owner && same_path(&grant.final_path, &final_path)));
        if granted.len() >= MOST_GRANTS {
            granted.remove(0);
        }
        granted.push(Grant {
            owner: owner.to_owned(),
            given: path.to_path_buf(),
            final_path,
            identity,
            until: now + GRANT_FOR,
        });
        true
    }

    pub fn held_by_any(&self, path: &Path) -> bool {
        let now = Instant::now();
        self.lock().iter().any(|grant| grant.until > now && grant.given == path)
    }

    pub fn pin(&self, path: &Path, owner: &str) -> Option<Pin> {
        if !self.lock().iter().any(|grant| grant.owner == owner) {
            return None;
        }
        if std::fs::symlink_metadata(path).is_ok_and(|metadata| metadata.file_type().is_symlink()) {
            return None;
        }
        let file = os::open_pinned(path).ok()?;
        let final_path = os::final_path(&file).ok()?;
        let identity = os::identity(&file).ok()?;
        let now = Instant::now();
        let granted = self.lock();
        granted
            .iter()
            .any(|grant| {
                grant.owner == owner
                    && grant.until > now
                    && grant.identity == identity
                    && same_path(&grant.final_path, &final_path)
            })
            .then_some(Pin { _held: file })
    }

    /// Forget every grant and offer (clearing the index data, or a test).
    pub fn clear(&self) {
        self.lock().clear();
        lock_list(&self.offered).clear();
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Vec<Grant>> {
        self.granted.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Test builds only: let the reader read below `root` (a temporary folder a test made) for the rest of the
/// test run, as if the user had chosen it. Every test that reads real files says so with this.
#[cfg(test)]
pub fn allow_folder_in_tests(root: &Path) {
    struct Chosen(PathBuf, Grants);
    impl Scope for Chosen {
        fn root_for(&self, path: &Path, _purpose: Purpose) -> Option<PathBuf> {
            path.starts_with(&self.0).then(|| self.0.clone())
        }
        fn grants(&self) -> &Grants {
            &self.1
        }
    }
    static KEPT: Mutex<Vec<Arc<dyn Scope>>> = Mutex::new(Vec::new());
    let scope: Arc<dyn Scope> = Arc::new(Chosen(root.to_path_buf(), Grants::default()));
    register(Arc::downgrade(&scope));
    KEPT.lock().unwrap_or_else(PoisonError::into_inner).push(scope);
}

#[cfg(windows)]
mod os {
    use std::{
        fs::{File, OpenOptions},
        io,
        os::windows::{fs::OpenOptionsExt, io::AsRawHandle},
        path::Path,
    };

    use windows::Win32::{
        Foundation::HANDLE,
        Storage::FileSystem::{
            BY_HANDLE_FILE_INFORMATION, FILE_FLAG_BACKUP_SEMANTICS, GETFINALPATHNAMEBYHANDLE_FLAGS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_NAME_NORMALIZED,
            FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, GetFileInformationByHandle,
            GetFinalPathNameByHandleW, VOLUME_NAME_DOS,
        },
    };

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct Identity {
        volume: u32,
        index: u64,
    }

    /// Open for reading, sharing reads and writes but not deletes (which also covers renames), and
    /// without following a link at the last step (a link there is reported, not followed).
    pub fn open_pinned(path: &Path) -> io::Result<File> {
        OpenOptions::new()
            .read(true)
            .share_mode((FILE_SHARE_READ | FILE_SHARE_WRITE).0)
            .custom_flags((FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT).0)
            .open(path)
    }

    /// Where `path` really is (following links), without holding anything.
    pub fn final_path_of(path: &Path) -> io::Result<String> {
        let file = OpenOptions::new()
            .access_mode(0)
            .share_mode((FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE).0)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0)
            .open(path)?;
        final_path(&file)
    }

    pub fn final_path(file: &File) -> io::Result<String> {
        let handle = HANDLE(file.as_raw_handle());
        let mut buffer = vec![0u16; 1024];
        loop {
            // SAFETY: the handle is open for the whole call and the buffer is as long as said.
            let written = unsafe { GetFinalPathNameByHandleW(handle, &mut buffer, GETFINALPATHNAMEBYHANDLE_FLAGS(FILE_NAME_NORMALIZED.0 | VOLUME_NAME_DOS.0)) };
            let written = written as usize;
            if written == 0 {
                return Err(io::Error::last_os_error());
            }
            if written < buffer.len() {
                return Ok(String::from_utf16_lossy(&buffer[..written]));
            }
            buffer.resize(written + 1, 0);
        }
    }

    pub fn identity(file: &File) -> io::Result<Identity> {
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        // SAFETY: the handle is open and `info` is a valid out pointer.
        unsafe { GetFileInformationByHandle(HANDLE(file.as_raw_handle()), &mut info) }.map_err(io::Error::other)?;
        Ok(Identity {
            volume: info.dwVolumeSerialNumber,
            index: (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow),
        })
    }
}

#[cfg(not(windows))]
mod os {
    //! SeekGrain targets Windows only; this keeps the crate compiling elsewhere without the pin.
    use std::{fs::File, io, path::Path};

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct Identity(u64, u64);

    pub fn open_pinned(path: &Path) -> io::Result<File> {
        File::open(path)
    }

    pub fn final_path_of(path: &Path) -> io::Result<String> {
        Ok(std::fs::canonicalize(path)?.to_string_lossy().into_owned())
    }

    pub fn final_path(_file: &File) -> io::Result<String> {
        Err(io::Error::other("no final path here"))
    }

    pub fn identity(_file: &File) -> io::Result<Identity> {
        Err(io::Error::other("no file identity here"))
    }
}

#[cfg(all(test, windows))]
mod tests {
    use std::{
        fs,
        path::{Path, PathBuf},
        process::Command,
        sync::Arc,
    };

    use super::*;

    struct Folder(PathBuf);

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = Command::new("cmd").args(["/C", "rmdir", "/S", "/Q"]).arg(&self.0).output();
        }
    }

    fn folder(name: &str) -> Folder {
        let dir = std::env::temp_dir().join(format!("seekgrain-access-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Folder(dir)
    }

    fn junction(link: &Path, target: &Path) {
        let made = Command::new("cmd").args(["/C", "mklink", "/J"]).arg(link).arg(target).output().unwrap();
        assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));
    }

    struct Only {
        root: PathBuf,
        grants: Grants,
    }

    impl Scope for Only {
        fn root_for(&self, path: &Path, _purpose: Purpose) -> Option<PathBuf> {
            path.starts_with(&self.root).then(|| self.root.clone())
        }
        fn grants(&self) -> &Grants {
            &self.grants
        }
    }

    #[test]
    fn a_file_below_the_chosen_folder_is_pinned() {
        let dir = folder("inside");
        let root = dir.0.join("root");
        fs::create_dir_all(root.join("sub")).unwrap();
        fs::write(root.join("sub").join("a.txt"), "hello").unwrap();
        let pin = pin_below(&root.join("sub").join("a.txt"), &root).unwrap();
        assert!(pin._held.metadata().unwrap().is_file());
    }

    #[test]
    fn while_pinned_the_file_and_its_folders_cannot_be_moved() {
        let dir = folder("held");
        let root = dir.0.join("root");
        fs::create_dir_all(root.join("sub")).unwrap();
        let file = root.join("sub").join("a.txt");
        fs::write(&file, "hello").unwrap();
        let pin = pin_below(&file, &root).unwrap();
        assert!(fs::rename(&file, root.join("sub").join("b.txt")).is_err(), "the file was renamed");
        assert!(fs::rename(root.join("sub"), root.join("other")).is_err(), "its folder was renamed");
        assert!(fs::remove_file(&file).is_err(), "the file was deleted");
        // Reading it (as the reader process does, with the default sharing) still works.
        assert_eq!(fs::read_to_string(&file).unwrap(), "hello");
        drop(pin);
        fs::rename(root.join("sub"), root.join("other")).unwrap();
    }

    #[test]
    fn a_junction_on_the_way_is_refused() {
        let dir = folder("junction");
        let root = dir.0.join("root");
        let outside = dir.0.join("outside");
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("canary.txt"), "secret").unwrap();
        junction(&root.join("way"), &outside);
        assert_eq!(
            pin_below(&root.join("way").join("canary.txt"), &root).unwrap_err(),
            Refusal::ThroughLink
        );
    }

    #[test]
    fn a_chosen_folder_that_is_itself_a_junction_is_fine() {
        let dir = folder("rootjunction");
        let real = dir.0.join("real");
        fs::create_dir_all(&real).unwrap();
        fs::write(real.join("a.txt"), "hello").unwrap();
        let root = dir.0.join("chosen");
        junction(&root, &real);
        assert!(pin_below(&root.join("a.txt"), &root).is_ok());
    }

    #[test]
    fn sensitive_and_missing_files_are_refused() {
        let dir = folder("refused");
        fs::write(dir.0.join("id_rsa"), "key").unwrap();
        assert_eq!(pin_below(&dir.0.join("id_rsa"), &dir.0).unwrap_err(), Refusal::Sensitive);
        assert_eq!(pin_below(&dir.0.join("nothing.txt"), &dir.0).unwrap_err(), Refusal::Gone);
        assert_eq!(pin_below(Path::new(r"C:\Windows\win.ini"), &dir.0).unwrap_err(), Refusal::NotChosen);
    }

    #[test]
    fn a_grant_covers_only_the_file_that_was_handed_over() {
        let dir = folder("grant");
        let picked = dir.0.join("photo.txt");
        fs::write(&picked, "one").unwrap();
        let grants = Grants::default();
        assert!(grants.grant(&picked));
        assert!(grants.pin(&picked, "").is_some());
        // Another file put in its place (a new file id) is not covered.
        fs::remove_file(&picked).unwrap();
        fs::write(&picked, "two").unwrap();
        assert!(grants.pin(&picked, "").is_none());
        // Nor is a sensitive file, nor a folder.
        fs::write(dir.0.join("secrets.txt"), "x").unwrap();
        assert!(!grants.grant(&dir.0.join("secrets.txt")));
        assert!(!grants.grant(&dir.0));
        grants.clear();
    }

    #[test]
    fn a_drop_is_granted_only_when_the_page_takes_it_and_only_its_own_files() {
        let dir = folder("drop");
        let dropped = dir.0.join("dropped.txt");
        let other = dir.0.join("other.txt");
        fs::write(&dropped, "one").unwrap();
        fs::write(&other, "two").unwrap();
        let grants = Grants::default();
        // Dropped on the window: offered, not readable yet.
        grants.offer("main", vec![dropped.clone()]);
        assert!(grants.pin(&dropped, "main").is_none(), "an offered file is readable before the page took it");
        // Another window can't take it, and a file that wasn't dropped is never granted.
        assert!(grants.accept("widget", std::slice::from_ref(&dropped)).is_empty());
        assert_eq!(grants.accept("main", &[dropped.clone(), other.clone()]), vec![dropped.clone()]);
        assert!(grants.pin(&dropped, "main").is_some());
        assert!(grants.pin(&dropped, "widget").is_none(), "another window reads a file only main's box holds");
        assert!(grants.pin(&other, "main").is_none());
        // The offer is used up: taking it again grants nothing more.
        assert!(grants.accept("main", std::slice::from_ref(&other)).is_empty());
        grants.clear();
    }

    #[test]
    fn a_grant_ends_when_its_search_box_no_longer_holds_the_file() {
        let dir = folder("keep");
        let a = dir.0.join("a.txt");
        let b = dir.0.join("b.txt");
        fs::write(&a, "a").unwrap();
        fs::write(&b, "b").unwrap();
        let grants = Grants::default();
        assert!(grants.grant_for("main", &a));
        assert!(grants.grant_for("main", &b));
        assert!(grants.grant_for("widget", &a));
        // The main window's box now holds only b: a's grant for main ends, the widget's stays.
        assert_eq!(grants.keep("main", std::slice::from_ref(&b)), vec![a.clone()]);
        assert_eq!(grants.count(), 2);
        assert!(grants.pin(&a, "widget").is_some(), "the widget still searches with a");
        assert!(grants.pin(&a, "main").is_none(), "main's grant of a ended");
        assert!(grants.held_by_any(&a));
        assert_eq!(grants.keep("widget", &[]), vec![a.clone()]);
        assert!(grants.pin(&a, "widget").is_none());
        assert!(!grants.held_by_any(&a));
        assert!(grants.pin(&b, "main").is_some());
        assert_eq!(grants.keep("main", &[]), vec![b.clone()]);
        assert!(grants.pin(&b, "main").is_none());
    }

    #[test]
    fn admit_uses_the_registered_scopes() {
        let dir = folder("admit");
        let root = dir.0.join("root");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("a.txt"), "a").unwrap();
        let elsewhere = dir.0.join("elsewhere.txt");
        fs::write(&elsewhere, "b").unwrap();
        let scope: Arc<dyn Scope> = Arc::new(Only {
            root: root.clone(),
            grants: Grants::default(),
        });
        register(Arc::downgrade(&scope));
        assert!(admit(&root.join("a.txt"), Purpose::Show).is_ok());
        assert!(admit(&elsewhere, Purpose::Show).is_err());
        assert!(scope.grants().grant_for("main", &elsewhere));
        assert!(admit(&elsewhere, Purpose::Show).is_err(), "a read for no window used a grant");
        assert!(on_behalf(Some(Behalf::showing_in("main")), || admit(&elsewhere, Purpose::Show)).is_ok());
        assert!(on_behalf(Some(Behalf::showing_in("widget")), || admit(&elsewhere, Purpose::Show)).is_err());
        assert!(on_behalf(Some(Behalf::showing_in("main")), || admit(&elsewhere, Purpose::Index)).is_err());
        assert!(on_behalf(Some(Behalf::searching_in("main")), || admit(&elsewhere, Purpose::Index)).is_ok());
        assert!(on_behalf(Some(Behalf::searching_in("widget")), || admit(&elsewhere, Purpose::Index)).is_err());
        // The behalf ends with its work, also when the work panics.
        assert_eq!(behalf(), None);
        let _ = std::panic::catch_unwind(|| on_behalf(Some(Behalf::showing_in("main")), || panic!("x")));
        assert_eq!(behalf(), None);
        drop(scope);
        assert!(admit(&root.join("a.txt"), Purpose::Show).is_err(), "a closed index still lets reads through");
    }
}
