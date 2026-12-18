use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque},
    ffi::{OsStr, OsString},
    ops::Bound,
    path::{Path, PathBuf},
    sync::{
        Arc, Condvar, Mutex, MutexGuard,
        atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering},
        mpsc::{self, Sender},
    },
    thread,
    time::Duration,
};

use serde::Serialize;

use crate::{
    browse::{self, Categories},
    crawl,
    embed::{Device, Embedder, ModelStatus},
    examples::path_key,
    folder_identity as identity,
    indexer,
    progress::{Progress, ProgressState},
    relevance::Ranked,
    rules::{self, Rules, covered, effective},
    store::{self, CloudOnly, Counts, Filter, Hit, Store},
    unindexable,
};

pub const SEARCH_RESULTS: usize = 24;

struct Ranking {
    id: u64,
    ranked: Vec<(i64, f32)>,
    close: usize,
    default_end: usize,
    excluded: Vec<String>,
    reasons: HashMap<i64, crate::relevance::Reason>,
    by_words: HashMap<i64, crate::store::WordsMatch>,
    at: HashMap<i64, u64>,
    /// SeekGrain: the words searched for, to place exact-text hits on the page that has the text.
    text: String,
    query: Option<crate::vectors::Record>,
    next: Mutex<usize>,
    copied: Mutex<HashSet<i64>>,
}

impl Ranking {
    fn why(&self, file: i64) -> crate::store::Why {
        crate::store::Why {
            reason: self.reasons.get(&file).copied(),
            by_words: self.by_words.get(&file).copied(),
            at: self.at.get(&file).copied(),
        }
    }
}

#[derive(Debug)]
pub struct Page {
    pub id: u64,
    pub hits: Vec<Hit>,
    pub more: bool,
    pub close: bool,
    /// First reference hit within this page, after exclusions and deduplication.
    pub weak_from: Option<usize>,
    /// More default results can be read without opening the tail.
    pub more_close: bool,
}

#[derive(Serialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub enum IndexStatus {
    NotIndexed,
    Indexing,
    Paused,
    Waiting,
    Indexed,
    PartlyIndexed,
    Unindexable,
    Excluded,
    TypeNotIndexed,
    CloudOnly,
    PartlyCloudOnly,
    Failed,
}

#[derive(Serialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct IndexState {
    pub status: IndexStatus,
    pub queued: bool,
    pub excluded_here: bool,
    pub removable: bool,
}

pub struct Job {
    pub id: i64,
    pub root: PathBuf,
    pub ticket: u64,
}

#[derive(Default)]
pub struct Quiet {
    order: VecDeque<PathBuf>,
    queued: HashSet<PathBuf>,
}

impl Quiet {
    pub fn add(&mut self, path: PathBuf) -> bool {
        if path.ancestors().any(|above| self.queued.contains(above)) {
            return false;
        }
        self.queued.insert(path.clone());
        self.order.push_back(path);
        true
    }

    pub fn again(&mut self, path: PathBuf) {
        if self.queued.insert(path.clone()) {
            self.order.push_front(path);
        }
    }

    pub fn next(&mut self) -> Option<PathBuf> {
        let path = self.order.pop_front()?;
        self.queued.remove(&path);
        Some(path)
    }

    fn withdraw(&mut self, paths: &Rules) {
        self.queued.retain(|path| !effective(paths, path));
        self.order.retain(|path| !effective(paths, path));
    }

    pub fn is_empty(&self) -> bool {
        self.order.is_empty()
    }
}

pub const QUERY_PIECES: usize = 64;
pub const DEFAULT_TYPES: [browse::Category; 2] = [browse::Category::Document, browse::Category::Image];

pub struct Shared {
    pub store: Mutex<Store>,
    pub rules: Mutex<Rules>,
    pub excluded: Mutex<BTreeSet<PathBuf>>,
    pub pending: Mutex<Pending>,
    pub progress: Mutex<ProgressState>,
    pub control: Control,
    pub quiet: Mutex<Quiet>,
    pub embedder: Arc<dyn Embedder>,
    pub counts: Arc<Counts>,
    pub indexed_types: AtomicU8,
    pub always_full_speed: AtomicBool,
    pub asked_checks: AtomicBool,
    pub breadth_first: AtomicBool,
    pub refining: Mutex<Refining>,
    // Only one worker walks or deepens at a time. A new grant cannot revive
    // results from its current pass, even if it names exactly the same folder.
    pub withdrawn: Mutex<Rules>,
    pub attachments: crate::access::Grants,
    pub storage: Mutex<Storage>,
    pub index_hours: Mutex<Option<crate::hours::Hours>>,
}

pub const STORAGE_MARGIN: u64 = 256 * 1024 * 1024;
const AUTO_RETRIES: u32 = 3;

const MOMENT_PIECE: f64 = 5.0;
const MOST_MOMENTS: usize = 256;

#[derive(Default)]
struct Moments {
    wanted: HashMap<String, (u64, i64)>,
    found: HashMap<(String, u64, i64), u64>,
}

#[derive(Debug)]
pub struct Storage {
    dir: Option<PathBuf>,
    full: bool,
    free_then: u64,
    auto_left: u32,
    #[cfg(test)]
    free_in_tests: Option<u64>,
    #[cfg(test)]
    fail_listing_in_tests: bool,
}

impl Default for Storage {
    fn default() -> Self {
        Self {
            dir: None,
            full: false,
            free_then: 0,
            auto_left: AUTO_RETRIES,
            #[cfg(test)]
            free_in_tests: None,
            #[cfg(test)]
            fail_listing_in_tests: false,
        }
    }
}

impl Storage {
    fn free(&self) -> Option<u64> {
        #[cfg(test)]
        if self.free_in_tests.is_some() {
            return self.free_in_tests;
        }
        free_space(self.dir.as_deref()?)
    }

    fn ran_out(&mut self) {
        if !self.full {
            self.full = true;
            self.free_then = self.free().unwrap_or(0);
            eprintln!(
                "SeekGrain: the data folder's drive is full ({} MB free), so indexing waits for room",
                self.free_then / 1_000_000
            );
        }
    }

    /// Room enough to write again; `auto` also wants more room than there was when it ran out.
    fn room_again(&self, auto: bool) -> Result<(), u64> {
        let Some(free) = self.free() else { return Ok(()) };
        let wanted = if auto { STORAGE_MARGIN.max(self.free_then.saturating_add(STORAGE_MARGIN)) } else { STORAGE_MARGIN };
        if free >= wanted { Ok(()) } else { Err(free) }
    }
}

/// What the app shows while indexing waits for room.
#[derive(serde::Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct StorageProblem {
    pub free_bytes: u64,
    pub need_bytes: u64,
    pub auto_left: u32,
}

#[cfg(windows)]
pub fn free_space(dir: &Path) -> Option<u64> {
    use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let mut free = 0u64;
    let name = windows::core::HSTRING::from(dir.as_os_str());
    // SAFETY: `name` lives through the call and `free` is a valid out pointer.
    unsafe { GetDiskFreeSpaceExW(&name, Some(&mut free as *mut u64), None, None) }.ok()?;
    Some(free)
}

#[cfg(not(windows))]
pub fn free_space(_dir: &Path) -> Option<u64> {
    None
}

impl Shared {
    pub fn store_failed(&self, error: &store::Error) {
        if error.is_storage_full() {
            lock(&self.storage).ran_out();
        }
    }
}

#[derive(Clone, Copy, Default)]
pub struct Refining {
    pub left: u64,
    pub total: u64,
}

pub struct Control {
    state: Mutex<ControlState>,
    changed: Condvar,
}

struct ControlState {
    paused: bool,
    held: bool,
    epoch: u64,
    turbo: bool,
    work: u64,
    shut: bool,
}

impl Control {
    pub fn with_turbo(paused: bool, turbo: bool) -> Self {
        Self {
            state: Mutex::new(ControlState {
                paused,
                held: false,
                epoch: 0,
                turbo,
                work: 0,
                shut: false,
            }),
            changed: Condvar::new(),
        }
    }

    pub fn is_paused(&self) -> bool {
        lock(&self.state).paused
    }

    pub fn set_paused(&self, paused: bool) {
        let mut state = lock(&self.state);
        state.paused = paused;
        state.epoch += 1;
        self.changed.notify_all();
    }

    pub fn is_turbo(&self) -> bool {
        lock(&self.state).turbo
    }

    pub fn set_held(&self, held: bool) -> bool {
        let mut state = lock(&self.state);
        if state.held == held {
            return false;
        }
        state.held = held;
        state.epoch += 1;
        state.work += 1;
        self.changed.notify_all();
        true
    }

    pub fn is_held(&self) -> bool {
        lock(&self.state).held
    }

    pub fn set_turbo(&self, turbo: bool) {
        lock(&self.state).turbo = turbo;
    }

    pub fn epoch(&self) -> u64 {
        lock(&self.state).epoch
    }

    pub fn changed_since(&self, epoch: u64) -> bool {
        let state = lock(&self.state);
        state.paused || state.held || state.epoch != epoch
    }

    pub fn poke(&self) {
        lock(&self.state).epoch += 1;
        self.changed.notify_all();
    }

    pub fn more_work(&self) {
        lock(&self.state).work += 1;
        self.changed.notify_all();
    }

    pub fn work_seen(&self) -> u64 {
        lock(&self.state).work
    }

    pub fn wait_for_work(&self, seen: u64) -> bool {
        let state = lock(&self.state);
        let state = self
            .changed
            .wait_while(state, |state| state.work == seen && !state.shut)
            .unwrap_or_else(|e| e.into_inner());
        state.shut
    }

    pub fn is_shut(&self) -> bool {
        lock(&self.state).shut
    }

    pub fn shut_down(&self) {
        lock(&self.state).shut = true;
        self.changed.notify_all();
    }

    pub fn wait_while_paused(&self) {
        let mut state = lock(&self.state);
        while state.paused || state.held {
            state = self.changed.wait(state).unwrap_or_else(|e| e.into_inner());
        }
    }

    pub fn wait_while_paused_unless(&self, gone: impl Fn() -> bool) {
        loop {
            let epoch = {
                let state = lock(&self.state);
                if !state.paused && !state.held {
                    return;
                }
                state.epoch
            };
            if gone() {
                return;
            }
            let state = lock(&self.state);
            drop(
                self.changed
                    .wait_while(state, |state| (state.paused || state.held) && state.epoch == epoch)
                    .unwrap_or_else(|e| e.into_inner()),
            );
        }
    }
}

impl Shared {
    pub fn types(&self) -> Categories {
        Categories::from_bits(self.indexed_types.load(Ordering::Relaxed))
    }

    pub fn is_gentle(&self) -> bool {
        !self.control.is_turbo()
    }

    pub fn is_breadth_first(&self) -> bool {
        self.breadth_first.load(Ordering::Relaxed)
    }

    pub fn set_turbo(&self, turbo: bool) {
        if self.control.is_turbo() != turbo {
            self.embedder.set_eco(!turbo);
            self.control.set_turbo(turbo);
        }
    }

    pub fn is_busy(&self) -> bool {
        lock(&self.progress).is_active() || self.refining().left > 0
    }

    pub fn refining(&self) -> Refining {
        *lock(&self.refining)
    }

    // All work transitions and writes are serialized by the store lock.
    pub fn recount_refining(&self, store: &Store) {
        match store.refinement_counts() {
            Ok((left, total)) => *lock(&self.refining) = Refining { left, total },
            Err(e) => eprintln!("SeekGrain: couldn't count pending refinement: {e}"),
        }
    }

    pub fn finish_if_idle(&self, store: &Store) -> store::Result<()> {
        if !self.is_busy() {
            if self.control.is_paused() {
                self.set_paused(store, false)?;
            }
            if !self.asked_checks.load(Ordering::SeqCst) || lock(&self.quiet).is_empty() {
                self.asked_checks.store(false, Ordering::SeqCst);
                self.set_turbo(false);
            }
        }
        Ok(())
    }

    fn withdraw(&self, paths: &[PathBuf]) {
        let paths_set = paths.iter().cloned().collect();
        lock(&self.quiet).withdraw(&paths_set);
        lock(&self.withdrawn).extend(paths_set);
        lock(&self.progress).withdraw(paths);
        self.control.poke();
        self.control.more_work();
    }

    pub fn withdrawn(&self, path: &Path) -> bool {
        let paths = lock(&self.withdrawn);
        !paths.is_empty() && effective(&paths, path)
    }

    fn generation(&self) -> u64 {
        lock(&self.progress).generation() + self.control.epoch()
    }

    pub fn wait_while_paused_for(&self, ticket: Option<u64>) {
        match ticket {
            Some(ticket) => self
                .control
                .wait_while_paused_unless(|| !lock(&self.progress).has(ticket)),
            None => self.control.wait_while_paused(),
        }
    }

    pub fn crawl_threads(&self) -> usize {
        if self.is_gentle() {
            crawl::GENTLE_THREADS
        } else {
            crawl::threads()
        }
    }

    pub fn is_indexed(&self, path: &Path) -> bool {
        !unindexable::is_unindexable(path) && !self.is_excluded(path) && effective(&lock(&self.rules), path)
    }

    pub fn wants(&self, path: &Path) -> bool {
        let kind = path
            .file_name()
            .and_then(|name| browse::category_of(&name.to_string_lossy()));
        kind.is_none_or(|kind| self.types().contains(kind)) && self.is_indexed(path)
    }

    /// `wants`, plus the checks that need the disk: SeekGrain reads a file's content only after this says
    /// yes (`privacy.rs`). A sensitive name or a link/junction below the chosen folder refuses it. The
    /// reader checks again, and pins the file, when it reads it (`access.rs`).
    pub fn may_read(&self, path: &Path) -> bool {
        if !self.wants(path) || crate::privacy::is_sensitive(path) {
            return false;
        }
        self.chosen_folder_of(path)
            .is_some_and(|root| !crate::privacy::leaves_the_root(path, &root))
    }

    /// The nearest folder the user chose that holds `path`.
    fn chosen_folder_of(&self, path: &Path) -> Option<PathBuf> {
        let rules = lock(&self.rules);
        path.ancestors().find(|above| rules.contains(*above)).map(Path::to_path_buf)
    }

    pub fn has_inclusion_below(&self, path: &Path) -> bool {
        let rules = lock(&self.rules);
        inside(&rules, path).any(|below| !unindexable::is_unindexable(below) && !self.is_excluded(below))
    }

    pub fn is_excluded(&self, path: &Path) -> bool {
        let excluded = lock(&self.excluded);
        !excluded.is_empty() && path.ancestors().any(|above| excluded.contains(above))
    }

    pub fn set_paused(&self, store: &Store, paused: bool) -> store::Result<()> {
        store.set_paused(paused)?;
        self.control.set_paused(paused);
        Ok(())
    }
}

impl crate::access::Scope for Shared {
    fn root_for(&self, path: &Path, purpose: crate::access::Purpose) -> Option<PathBuf> {
        let covered = match purpose {
            crate::access::Purpose::Index => self.wants(path),
            crate::access::Purpose::Show => self.is_indexed(path),
        };
        if !covered {
            return None;
        }
        self.chosen_folder_of(path)
    }

    fn grants(&self) -> &crate::access::Grants {
        &self.attachments
    }
}

fn incomplete_path() -> &'static str { crate::locale::text("这不是完整的文件夹路径（应包含盘符或网络位置）。", "Enter a full folder path including the drive or network location.", "ドライブまたはネットワークの場所を含む完全なフォルダーパスを指定してください。", "這不是完整的資料夾路徑（應包含磁碟機代號或網絡位置）。", "這不是完整的資料夾路徑（應包含磁碟機代號或網路位置）。") }

pub struct Index {
    shared: Arc<Shared>,
    counter: Mutex<Sender<()>>,
    latest_search: Mutex<HashMap<String, Arc<Ranking>>>,
    search_ids: AtomicU64,
    moments: Mutex<Moments>,
    watching: Mutex<Option<crate::watch::Watching>>,
    examples: crate::examples::Examples,
    lists_version: AtomicU64,
    roots: Mutex<Option<(u64, Arc<Vec<PathBuf>>)>>,
    folder_changes: Mutex<()>,
}

#[derive(Serialize, Debug, PartialEq, Eq, Clone, Copy)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    pub files: u64,
    pub bytes: u64,
    pub failed: u64,
}

impl Index {
    #[cfg(test)]
    pub fn open(dir: &Path, embedder: Arc<dyn Embedder>) -> store::Result<Self> {
        Self::open_with(dir, embedder, true, Some(Categories::ALL))
    }

    /// Tests open the index with no hours (the app uses `open_held`).
    #[cfg(test)]
    pub fn open_with(
        dir: &Path,
        embedder: Arc<dyn Embedder>,
        turbo: bool,
        chosen: Option<Categories>,
    ) -> store::Result<Self> {
        Self::open_held(dir, embedder, turbo, chosen, None)
    }

    pub fn open_held(
        dir: &Path,
        embedder: Arc<dyn Embedder>,
        turbo: bool,
        chosen: Option<Categories>,
        hours: Option<crate::hours::Hours>,
    ) -> store::Result<Self> {
        let mut store = Store::open(dir)?;
        let reader = embedder.clone();
        store.read_pictures_if(move || reader.reads_text());
        let rules = store.load_rules()?;
        let types = match store.indexed_types()? {
            Some(kept) => kept,
            None => {
                let types = chosen.unwrap_or(if rules.is_empty() {
                    Categories::of(&DEFAULT_TYPES)
                } else {
                    Categories::BEFORE_CODE
                });
                store.set_indexed_types(types)?;
                types
            }
        };
        let excluded = store.load_exclusions()?;
        let mut unfinished = store.unfinished_jobs()?;
        if store.recover_lost_vectors()? {
            eprintln!(
                "SeekGrain: the index has files and no vectors for them (the vectors were lost), so they are indexed again"
            );
        }
        if store.has_stale_files()? {
            for root in &rules {
                if !unfinished.iter().any(|(_, queued)| queued == root) {
                    unfinished.push((store.add_job(root)?, root.clone()));
                }
            }
        }
        let roots: Vec<PathBuf> = unfinished.iter().map(|(_, root)| root.clone()).collect();
        let already = store.files_under_each(&roots).unwrap_or_else(|_| vec![0; roots.len()]);
        let paused = store.is_paused()?;
        let (left, total) = store.refinement_counts()?;
        let resuming = !unfinished.is_empty() || left > 0;
        let full_speed = turbo && resuming;
        embedder.set_eco(!full_speed);
        if paused && !resuming {
            store.set_paused(false)?;
        }
        let mut storage = Storage { dir: Some(dir.to_owned()), ..Storage::default() };
        let waits_for_room = !unfinished.is_empty() && storage.free().is_some_and(|free| free < STORAGE_MARGIN);
        if waits_for_room {
            storage.ran_out();
        }
        let counts = store.counts();
        let shared = Arc::new(Shared {
            store: Mutex::new(store),
            rules: Mutex::new(rules),
            excluded: Mutex::new(excluded),
            pending: Mutex::new(Pending::default()),
            progress: Mutex::new(ProgressState::default()),
            control: Control::with_turbo(paused && resuming, full_speed),
            quiet: Mutex::default(),
            embedder,
            counts,
            indexed_types: AtomicU8::new(types.bits()),
            always_full_speed: AtomicBool::new(turbo),
            asked_checks: AtomicBool::new(false),
            breadth_first: AtomicBool::new(false),
            refining: Mutex::new(Refining { left, total }),
            withdrawn: Mutex::default(),
            attachments: crate::access::Grants::default(),
            storage: Mutex::new(storage),
            index_hours: Mutex::new(hours),
        });
        shared.control.set_held(hours.is_some_and(|hours| !hours.contains(crate::hours::now())));
        let scope: Arc<dyn crate::access::Scope> = shared.clone();
        crate::access::register(Arc::downgrade(&scope));

        crate::reclaim::spawn(Arc::downgrade(&shared), dir.to_owned()).map_err(store::Error::Io)?;
        let (wake, woken) = mpsc::channel();
        let counter = shared.clone();
        thread::Builder::new()
            .name("counter".into())
            .spawn(move || indexer::count_ahead(&counter, woken))
            .map_err(store::Error::Io)?;

        let index = Self {
            shared,
            counter: Mutex::new(wake),
            latest_search: Mutex::default(),
            moments: Mutex::default(),
            search_ids: AtomicU64::new(0),
            watching: Mutex::new(None),
            examples: Default::default(),
            lists_version: AtomicU64::new(0),
            roots: Mutex::new(None),
            folder_changes: Mutex::new(()),
        };
        if !waits_for_room {
            for ((id, root), already) in unfinished.into_iter().zip(already) {
                index.queue_job_having_done(id, root, already);
            }
        }
        let worker = index.shared.clone();
        thread::Builder::new()
            .name("indexer".into())
            .spawn(move || indexer::work(&worker))
            .map_err(store::Error::Io)?;
        Ok(index)
    }

    pub fn storage_problem(&self) -> Option<StorageProblem> {
        let storage = lock(&self.shared.storage);
        storage.full.then(|| StorageProblem {
            free_bytes: storage.free().unwrap_or(0),
            need_bytes: STORAGE_MARGIN,
            auto_left: storage.auto_left,
        })
    }

    pub fn retry_storage(&self) -> Result<(), String> {
        let storage = lock(&self.shared.storage);
        if !storage.full {
            return Ok(());
        }
        if let Err(free) = storage.room_again(false) {
            return Err(format!(
                "the drive still has only {} MB free; SeekGrain needs {} MB",
                free / 1_000_000,
                STORAGE_MARGIN / 1_000_000
            ));
        }
        drop(storage);
        self.run_unfinished_jobs(false)
    }

    pub fn check_storage(&self) -> bool {
        let mut storage = lock(&self.shared.storage);
        if !storage.full || storage.auto_left == 0 || storage.room_again(true).is_err() {
            return false;
        }
        // An attempt counts even if it fails below, so a database that can't be read isn't tried forever.
        storage.auto_left -= 1;
        drop(storage);
        eprintln!("SeekGrain: there is room on the data folder's drive again, so indexing goes on");
        self.run_unfinished_jobs(true).is_ok()
    }

    fn run_unfinished_jobs(&self, auto: bool) -> Result<(), String> {
        let store = lock(&self.shared.store);
        let listed = {
            #[cfg(test)]
            let failing = lock(&self.shared.storage).fail_listing_in_tests;
            #[cfg(not(test))]
            let failing = false;
            if failing {
                Err("the unfinished jobs couldn't be read (test)".to_owned())
            } else {
                store.unfinished_jobs().map_err(String::from)
            }
        };
        let unfinished = match listed {
            Ok(unfinished) => unfinished,
            Err(why) => {
                eprintln!(
                    "SeekGrain: indexing can't go on yet ({why}); the full drive is still shown{}",
                    if auto { "" } else { " and can be retried" }
                );
                return Err(format!("the unfinished indexing couldn't be read: {why}"));
            }
        };
        let waiting: Vec<(i64, PathBuf)> = {
            let progress = lock(&self.shared.progress);
            unfinished.into_iter().filter(|(id, _)| !progress.has_job(*id)).collect()
        };
        let roots: Vec<PathBuf> = waiting.iter().map(|(_, root)| root.clone()).collect();
        let already = store.files_under_each(&roots).unwrap_or_else(|_| vec![0; roots.len()]);
        lock(&self.shared.storage).full = false;
        if !waiting.is_empty() {
            self.shared.set_turbo(self.shared.always_full_speed.load(Ordering::SeqCst));
        }
        for ((id, root), already) in waiting.into_iter().zip(already) {
            self.queue_job_having_done(id, root, already);
        }
        Ok(())
    }

    #[cfg(test)]
    pub fn fail_listing_unfinished_jobs(&self, fail: bool) {
        lock(&self.shared.storage).fail_listing_in_tests = fail;
    }

    #[cfg(test)]
    pub fn pretend_free_space(&self, free: Option<u64>) {
        lock(&self.shared.storage).free_in_tests = free;
    }

    pub fn shut_down(&self) {
        self.shared.embedder.release();
    }

    pub fn release_if_idle(&self, idle: std::time::Duration) -> (bool, bool) {
        self.shared.embedder.release_if_idle(idle)
    }

    #[cfg(test)]
    pub fn limit_database_growth(&self, pages: Option<i64>) -> i64 {
        lock(&self.shared.store).limit_growth(pages).expect("limit set")
    }

    #[cfg(test)]
    pub fn soundness(&self) -> (String, i64, i64, i64) {
        lock(&self.shared.store).soundness().expect("checked")
    }

    pub fn resources(&self) -> (bool, bool) {
        self.shared.embedder.resources()
    }

    #[cfg(test)]
    pub fn model_process(&self) -> Option<u32> {
        self.shared.embedder.model_process()
    }

    pub fn status(&self, path: &Path) -> IndexStatus {
        status_of(&Asked(&self.shared), path, None)
    }

    pub fn state(&self, path: &Path) -> IndexState {
        state_of(&Asked(&self.shared), path, None)
    }

    pub fn states_of(&self, paths: &[(&Path, Option<bool>)]) -> Vec<IndexState> {
        let mut states: Vec<Option<IndexState>> = vec![None; paths.len()];
        let mut folders: HashMap<&Path, Vec<usize>> = HashMap::new();
        for (at, (path, _)) in paths.iter().enumerate() {
            match (path.parent(), path.file_name()) {
                (Some(folder), Some(_)) => folders.entry(folder).or_default().push(at),
                _ => states[at] = Some(self.state(path)),
            }
        }
        for (folder, members) in folders {
            if members.len() < CHILDREN_TOGETHER {
                for at in members {
                    states[at] = Some(self.state(paths[at].0));
                }
                continue;
            }
            let children = Children::of(self, folder);
            for at in members {
                states[at] = Some(state_of(&children, paths[at].0, paths[at].1));
            }
        }
        states
            .into_iter()
            .map(|state| state.expect("every path is looked at"))
            .collect()
    }

    pub fn folder_states(&self, folder: &Path) -> FolderStates {
        FolderStates(Children::of(self, folder))
    }

    fn drop_jobs_under(&self, store: &Store, paths: &[PathBuf]) -> store::Result<bool> {
        // A job awaiting storage recovery may only exist in SQLite.
        let removed: Rules = paths.iter().cloned().collect();
        let ids: Vec<_> = store.unfinished_jobs()?.into_iter()
            .filter_map(|(id, root)| effective(&removed, &root).then_some(id))
            .collect();
        store.finish_jobs(&ids)?;
        let mut pending = lock(&self.shared.pending);
        let mut progress = lock(&self.shared.progress);
        let roots: Vec<PathBuf> = paths.iter().flat_map(|path| progress.roots_under(path)).collect();
        let dropped = progress.drop_jobs(&roots);
        drop(progress);
        dropped
            .iter()
            .filter(|job| !job.started)
            .for_each(|job| pending.release(&job.root));
        Ok(!ids.is_empty() || !dropped.is_empty())
    }

    #[cfg(test)]
    pub fn set(&self, path: &Path, indexed: bool) -> Result<(), String> {
        let paths = std::slice::from_ref(&path.to_path_buf()).to_vec();
        if indexed {
            self.add_many(&paths)
        } else {
            self.remove_many(&paths)
        }
    }

    pub fn add_many(&self, paths: &[PathBuf]) -> Result<(), String> {
        self.refuse_to_add(&paths.iter().map(PathBuf::as_path).collect::<Vec<_>>())?;
        let mut store = lock(&self.shared.store);
        let mut rules = lock(&self.shared.rules).clone();
        rules::add(&mut rules, paths);
        self.replace_rules(&mut store, rules)?;
        self.shared.control.poke();
        self.start_jobs(&store, paths)
    }

    pub fn add_folders(&self, paths: &[PathBuf]) -> Result<AddedFolders, String> {
        let _one_at_a_time = lock(&self.folder_changes);
        let roots: Vec<(PathBuf, String)> =
            lock(&self.shared.rules).iter().map(|root| (root.clone(), identity::key(root))).collect();
        let mut said = AddedFolders::default();
        let mut wanted: Vec<(PathBuf, String)> = Vec::new();
        let mut refused: HashSet<String> = HashSet::new();
        for path in paths {
            let shown = path.display().to_string();
            if !identity::is_whole(path) {
                said.refused.push((shown, incomplete_path().into()));
                continue;
            }
            let real = identity::chosen(path);
            let key = identity::key(&real);
            if wanted.iter().any(|(_, each)| *each == key) || refused.contains(&key) {
                continue;
            }
            if let Err(why) = self.refuse_to_add(&[real.as_path()]) {
                said.refused.push((shown, why));
                refused.insert(key);
            } else if let Some((root, _)) = roots.iter().find(|(_, each)| *each == key) {
                // The same folder again (whatever its spelling): only checked for changes.
                said.rescanned.push(root.display().to_string());
                wanted.push((root.clone(), key));
            } else if let Some((root, _)) = roots.iter().find(|(_, each)| identity::key_is_inside(&key, each)) {
                said.covered.push((shown, root.display().to_string()));
            } else {
                if real != identity::lexical(path) && identity::lexical(path).to_string_lossy().to_lowercase() != real.to_string_lossy().to_lowercase() {
                    said.aliased.push((shown, real.display().to_string()));
                }
                wanted.push((real, key));
            }
        }
        // A chosen folder inside another chosen one is covered by it (an indexed folder among them is taken in).
        let is_root = |key: &str| roots.iter().any(|(_, each)| each == key);
        let new: Vec<(PathBuf, String)> = wanted.iter().filter(|(_, key)| !is_root(key)).cloned().collect();
        let mut taken = Vec::new();
        for (path, key) in wanted {
            if let Some((holder, _)) = new.iter().find(|(_, each)| identity::key_is_inside(&key, each)) {
                said.rescanned.retain(|each| *each != path.display().to_string());
                said.covered.push((path.display().to_string(), holder.display().to_string()));
                continue;
            }
            if !is_root(&key) {
                for (root, _) in roots.iter().filter(|(_, each)| identity::key_is_inside(each, &key)) {
                    said.absorbed.push((root.display().to_string(), path.display().to_string()));
                }
                said.added.push(path.display().to_string());
            }
            taken.push(path);
        }
        if !taken.is_empty() {
            self.add_many(&taken)?;
        }
        Ok(said)
    }

    pub fn exclude_within(&self, root: &Path, paths: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
        let _one_at_a_time = lock(&self.folder_changes);
        if let Some(path) = std::iter::once(root).chain(paths.iter().map(PathBuf::as_path)).find(|path| !identity::is_whole(path)) {
            return Err(crate::locale::message!("无法排除 {}：{}", "Cannot exclude {}: {}", "{} を除外できません：{}", "無法排除 {}：{}", "無法排除 {}：{}", path.display(), incomplete_path()));
        }
        let roots: Vec<PathBuf> = self.indexed_roots();
        let root_key = identity::key(root);
        let Some(owner) = roots.iter().find(|each| identity::key(each) == root_key).cloned() else {
            return Err(crate::locale::message!("“{}”已不在索引中。", "“{}” is no longer indexed.", "「{}」はインデックスにありません。", "「{}」已不在索引中。", "「{}」已不在索引中。", root.display()));
        };
        let mut kept = Vec::new();
        for path in paths {
            let Some(rest) = identity::below(path, &owner) else {
                let key = identity::key(path);
                let why = if key == root_key {
                    crate::locale::text("这是已索引的文件夹本身；如不再需要，请从列表中移除它。", "This is the indexed folder itself. Remove it from the list instead.", "インデックス対象のフォルダー自体です。不要なら一覧から削除してください。", "這是已索引的資料夾本身；如不再需要，請從列表中移除它。", "這是已索引的資料夾本身；如不再需要，請從清單中移除它。").to_owned()
                } else if let Some(other) = roots.iter().find(|each| identity::key(each) == key) {
                    crate::locale::message!("这是另一个已索引的文件夹“{}”，不在“{}”中。", "This is another indexed folder, “{}”, outside “{}”.", "別のインデックス対象「{}」です。「{}」内にはありません。", "這是另一個已索引的資料夾「{}」，不在「{}」中。", "這是另一個已索引的資料夾「{}」，不在「{}」中。", other.display(), owner.display())
                } else if let Some(other) = roots.iter().find(|each| identity::key_is_inside(&key, &identity::key(each))) {
                    crate::locale::message!("它属于已索引的“{}”，不在“{}”中。请在“{}”一行中排除它。", "It belongs to “{0}”, outside “{1}”. Exclude it from the row for “{2}”.", "「{0}」内の項目です。「{1}」内にはありません。「{2}」の行で除外してください。", "它屬於已索引的「{}」，不在「{}」中。請在「{}」一行中排除它。", "它屬於已索引的「{}」，不在「{}」中。請在「{}」一行中排除它。", other.display(), owner.display(), other.display())
                } else {
                    crate::locale::message!("它不在“{}”中。", "Outside “{}”.", "「{}」内にはありません。", "它不在「{}」中。", "它不在「{}」中。", owner.display())
                };
                return Err(crate::locale::message!("无法排除 {}：{why}", "Cannot exclude {}: {why}", "{} を除外できません：{why}", "無法排除 {}：{why}", "無法排除 {}：{why}", path.display()));
            };
            kept.push(owner.join(rest));
        }
        self.exclude_many(&kept)?;
        Ok(kept)
    }

    fn as_stored(list: impl IntoIterator<Item = PathBuf>, path: &Path) -> Option<PathBuf> {
        let key = identity::key(path);
        list.into_iter().find(|each| identity::key(each) == key)
    }

    pub fn remove_many(&self, paths: &[PathBuf]) -> Result<(), String> {
        let mut store = lock(&self.shared.store);
        self.remove_locked(&mut store, paths)
    }

    fn remove_locked(&self, store: &mut Store, paths: &[PathBuf]) -> Result<(), String> {
        let ended = self.drop_jobs_under(store, paths)?;
        let (outside, mut rules): (Vec<PathBuf>, Rules) = {
            let rules = lock(&self.shared.rules);
            (
                paths.iter().filter(|path| !covered(&rules, path)).cloned().collect(),
                rules.clone(),
            )
        };
        if !ended && outside.is_empty() {
            return Ok(());
        }
        rules::drop_under(&mut rules, &outside);
        self.replace_rules(store, rules)?;
        self.shared.withdraw(&outside);
        let removed = store.remove_paths(&outside);
        self.shared.recount_refining(store);
        self.shared.finish_if_idle(store)?;
        Ok(removed?)
    }

    pub fn stop_indexing(&self) -> Result<(), String> {
        self.remove_many(&self.queued_roots())
    }

    /// SeekGrain: "Clear all index data". Every chosen folder leaves the index (its jobs stop), then
    /// everything learned from files is purged: files, folders, passages, OCR text, words, names and
    /// vectors, with the database vacuumed. The user's exclusions and settings stay. Files themselves are
    /// never touched: nothing here opens, moves or deletes anything outside the data folder.
    pub fn clear_all_data(&self) -> Result<(), String> {
        let mut store = lock(&self.shared.store);
        let roots: Vec<PathBuf> = lock(&self.shared.rules).iter().cloned().collect();
        self.remove_locked(&mut store, &roots)?;
        store.purge_everything()?;
        *lock(&self.shared.rules) = Rules::default();
        self.shared.attachments.clear();
        self.examples.clear();
        self.lists_changed();
        self.shared.recount_refining(&store);
        self.shared.finish_if_idle(&store)?;
        Ok(())
    }

    fn refuse_to_add(&self, paths: &[&Path]) -> Result<(), String> {
        if paths.iter().any(|path| unindexable::is_unindexable(path)) {
            return Err(crate::locale::text("无法索引：这是系统、程序或敏感数据所在的位置。", "Cannot index a system, program or sensitive data location.", "システム、プログラム、または機密データの場所はインデックスに追加できません。", "無法索引：這是系統、程式或敏感資料所在的位置。", "無法索引：這是系統、程式或敏感資料所在的位置。").into());
        }
        if paths.iter().any(|path| self.shared.is_excluded(path)) {
            return Err(crate::locale::text("它已被排除。请先在“已排除”中取消排除。", "Excluded. Remove the exclusion first.", "除外済みです。先に除外を解除してください。", "它已被排除。請先在「已排除」中取消排除。", "它已被排除。請先在「已排除」中取消排除。").into());
        }
        if paths
            .iter()
            .any(|path| self.status(path) == IndexStatus::TypeNotIndexed)
        {
            return Err(crate::locale::text("这类文件目前不索引。请先勾选它的类型。", "This file type is excluded. Enable it first.", "この種類は対象外です。まず有効にしてください。", "這類檔案目前不索引。請先勾選它的類型。", "這類檔案目前不索引。請先勾選它的類型。").into());
        }
        Ok(())
    }

    pub fn add_completing(&self, paths: &[PathBuf], folder: &Path) -> Result<(), String> {
        let mut everything: Vec<&Path> = paths.iter().map(PathBuf::as_path).collect();
        everything.push(folder);
        self.refuse_to_add(&everything)?;

        let mut store = lock(&self.shared.store);
        let mut rules = lock(&self.shared.rules).clone();
        rules::add(&mut rules, paths);
        rules::add(&mut rules, std::slice::from_ref(&folder.to_path_buf()));
        self.replace_rules(&mut store, rules)?;
        self.shared.control.poke();
        self.start_jobs(&store, paths)
    }

    pub fn exclude_many(&self, paths: &[PathBuf]) -> Result<(), String> {
        let mut store = lock(&self.shared.store);
        self.drop_jobs_under(&store, paths)?;
        let mut rules = lock(&self.shared.rules).clone();
        let before = lock(&self.shared.excluded).clone();
        let mut excluded = before.clone();
        rules::drop_under(&mut rules, paths);
        let covered: HashSet<&Path> = paths.iter().map(PathBuf::as_path).collect();
        excluded.retain(|e| !e.ancestors().any(|above| covered.contains(above)));
        for path in rules::outermost(paths) {
            if !path.ancestors().skip(1).any(|above| excluded.contains(above)) {
                excluded.insert(path.clone());
            }
        }
        store.save_exclusions_changes(&before, &excluded)?;
        *lock(&self.shared.excluded) = excluded;
        self.lists_changed();
        self.replace_rules(&mut store, rules)?;
        self.shared.withdraw(paths);
        let removed = store.remove_paths(paths);
        self.shared.recount_refining(&store);
        self.shared.finish_if_idle(&store)?;
        Ok(removed?)
    }

    pub fn stop_excluding_many(&self, paths: &[PathBuf]) -> Result<(), String> {
        let stored: Vec<PathBuf> = {
            let excluded = lock(&self.shared.excluded);
            paths
                .iter()
                .map(|path| Self::as_stored(excluded.iter().cloned(), path).unwrap_or_else(|| path.clone()))
                .collect()
        };
        let paths = &stored;
        let mut store = lock(&self.shared.store);
        let rules = lock(&self.shared.rules).clone();
        let before = lock(&self.shared.excluded).clone();
        let mut excluded = before.clone();
        let ended: Vec<&PathBuf> = paths.iter().filter(|path| excluded.remove(*path)).collect();
        if ended.is_empty() {
            return Ok(());
        }
        store.save_exclusions_changes(&before, &excluded)?;
        *lock(&self.shared.excluded) = excluded;
        self.lists_changed();
        self.shared.control.poke();
        let to_index: Vec<PathBuf> = ended
            .into_iter()
            .filter(|path| {
                effective(&rules, path) && !self.shared.is_excluded(path) && !unindexable::is_unindexable(path)
            })
            .cloned()
            .collect();
        self.start_jobs(&store, &to_index)
    }

    pub fn count_with_data(&self, paths: &[PathBuf]) -> usize {
        let rules = lock(&self.shared.rules);
        paths
            .iter()
            .filter(|path| !self.shared.is_excluded(path))
            .filter(|path| effective(&rules, path) || inside(&rules, path).next().is_some())
            .count()
    }

    pub fn is_excluded(&self, path: &Path) -> bool {
        self.shared.is_excluded(path)
    }

    pub fn indexed_roots(&self) -> Vec<PathBuf> {
        let rules = lock(&self.shared.rules);
        rules
            .iter()
            .filter(|path| {
                !covered(&rules, path) && !unindexable::is_unindexable(path) && !self.shared.is_excluded(path)
            })
            .cloned()
            .collect()
    }

    fn lists_changed(&self) {
        self.lists_version.fetch_add(1, Ordering::SeqCst);
    }

    pub fn lists_version(&self) -> u64 {
        self.lists_version.load(Ordering::SeqCst)
    }

    pub fn indexed_states(&self) -> Vec<IndexState> {
        let roots = self.indexed_roots_of_now();
        self.states_of(&roots.iter().map(|root| (root.as_path(), None)).collect::<Vec<_>>())
    }

    pub fn indexed_roots_of_now(&self) -> Arc<Vec<PathBuf>> {
        let version = self.lists_version();
        if let Some((kept, roots)) = &*lock(&self.roots)
            && *kept == version
        {
            return Arc::clone(roots);
        }
        let roots = Arc::new(self.indexed_roots());
        *lock(&self.roots) = Some((version, Arc::clone(&roots)));
        roots
    }

    pub fn queued_roots(&self) -> Vec<PathBuf> {
        lock(&self.shared.progress).job_roots()
    }

    pub fn excluded_paths(&self) -> Vec<PathBuf> {
        lock(&self.shared.excluded).iter().cloned().collect()
    }

    #[cfg(test)]
    pub fn search(&self, text: &str, filter: Filter) -> Result<Page, String> {
        self.search_like(text, &[], filter)
    }

    #[cfg(test)]
    pub fn search_like(&self, text: &str, files: &[PathBuf], filter: Filter) -> Result<Page, String> {
        self.search_for("", text, files, filter)
    }

    pub fn search_for(&self, window: &str, text: &str, files: &[PathBuf], filter: Filter) -> Result<Page, String> {
        self.search_where(window, text, files, filter, browse::is_file_like)
    }

    pub fn grant_attachment_for(&self, window: &str, path: &Path) -> bool {
        self.shared.attachments.grant_for(window, path)
    }

    pub fn offer_drop(&self, window: &str, paths: Vec<PathBuf>) {
        self.shared.attachments.offer(window, paths);
    }

    pub fn accept_drop(&self, window: &str, paths: &[PathBuf]) -> Vec<PathBuf> {
        self.shared.attachments.accept(window, paths)
    }

    pub fn keep_attachments(&self, window: &str, paths: &[PathBuf]) {
        let ended = self.shared.attachments.keep(window, paths);
        self.forget_attachments(ended);
    }

    pub fn let_lapsed_attachments_go(&self, now: std::time::Instant) -> bool {
        let ended = self.shared.attachments.lapse(now);
        let any = !ended.is_empty();
        self.forget_attachments(ended);
        any
    }

    fn forget_attachments(&self, ended: Vec<PathBuf>) {
        for ended in ended {
            if crate::access::admit(&ended, crate::access::Purpose::Show).is_err()
                && !self.shared.attachments.held_by_any(&ended)
            {
                self.examples.forget(&ended);
            }
        }
    }

    pub fn prepare_example(&self, window: &str, path: &Path) -> Result<(), String> {
        crate::access::on_behalf(Some(crate::access::Behalf::searching_in(window)), || {
            // Fail early with the reason; the reader checks again (and pins the file) when it reads it.
            drop(crate::access::admit(path, crate::access::Purpose::Index).map_err(|refused| refused.says().to_owned())?);
            let read_text = lock(&self.shared.store).picture_text(path).ok().flatten().is_none()
                && self.shared.embedder.reads_text();
            self.examples.add_reading(&self.shared.embedder, path, read_text)
        })
    }

    pub fn example_progress(&self, paths: &[PathBuf]) -> Vec<Option<crate::examples::Progress>> {
        self.examples.progress(paths)
    }

    fn query_vector(&self, window: &str, text: &str, files: &[PathBuf]) -> Result<Option<crate::vectors::Record>, String> {
        crate::access::on_behalf(Some(crate::access::Behalf::searching_in(window)), || {
            self.query_vector_here(text, files)
        })
    }

    fn query_vector_here(&self, text: &str, files: &[PathBuf]) -> Result<Option<crate::vectors::Record>, String> {
        let mut parts = Vec::new();
        if !text.trim().is_empty() {
            parts.push((self.shared.embedder.embed_query(text).map_err(|e| e.to_string())?, 1.0));
        }
        let most = crate::examples::MOST_FILES;
        if files.len() > most {
            return Err(format!("At most {most} files can be searched with at once."));
        }
        for file in files {
            if let Err(refused) = crate::access::admit(file, crate::access::Purpose::Show) {
                self.examples.forget(file);
                return Err(format!("{}: {}", file.file_name().unwrap_or_default().to_string_lossy(), refused.says()));
            }
        }
        let kept = files
            .iter()
            .map(|file| self.examples.vectors(&self.shared.embedder, file))
            .collect::<Result<Vec<_>, _>>()?;
        let shares = crate::examples::shares(&kept.iter().map(|(_, slots)| *slots).collect::<Vec<_>>(), QUERY_PIECES);
        let mut made = Vec::new();
        for ((vectors, _), share) in kept.into_iter().zip(shares) {
            let weighted: Vec<_> = vectors.into_iter().take(share).map(|record| (record, 1.0)).collect();
            made.extend(crate::vectors::blend(&weighted).map(|record| (record, 1.0)));
        }
        if let Some(files) = crate::vectors::blend(&made) {
            parts.push((files, 1.0));
        }
        Ok(match parts.as_slice() {
            [] => None,
            [(only, _)] => Some(*only),
            _ => crate::vectors::blend(&parts),
        })
    }

    fn search_where(
        &self,
        window: &str,
        text: &str,
        files: &[PathBuf],
        filter: Filter,
        exists: impl Fn(&Path) -> bool,
    ) -> Result<Page, String> {
        #[cfg(test)]
        phases::begin();
        // A slower, earlier request must not take over the newer search's paging or preview.
        let id = self.search_ids.fetch_add(1, Ordering::SeqCst) + 1;
        let query = self.query_vector(window, text, files)?;
        #[cfg(test)]
        phases::mark("query_vector");
        let mut by_words = HashMap::new();
        let ranked = if let Some(query) = query {
            // Finish both encodes before taking the store lock. Content matches
            // and vector candidates must describe the same index.
            let sound = if filter.category.is_none() && files.is_empty() && crate::sound_words::asks_for_a_sound(text) {
                Some(self.shared.embedder.embed_sound_query(text).map_err(|e| e.to_string())?)
            } else {
                None
            };
            #[cfg(test)]
            phases::mark("sound_query");
            let mut store = lock(&self.shared.store);
            let mut exact = store.exact(text, filter)?;
            let in_content: HashSet<i64> = exact.iter().map(|&(file, _)| file).collect();
            let name_only: Vec<i64> = store
                .named(text, filter)?
                .into_iter()
                .filter(|file| !in_content.contains(file))
                .collect();
            exact.extend(name_only.iter().map(|&file| (file, false)));
            let terms = crate::words::terms(text).len();
            let phrase = match terms {
                _ if exact.is_empty() => Vec::new(),
                1 => exact.iter().map(|&(file, _)| file).collect(),
                _ => store.phrase(text, filter)?,
            };
            let mut margins = store.word_margins(&exact, &phrase, filter)?;
            // Document frequency is a ranking signal, not a veto on a literal occurrence.
            // Keep the frequency penalty (including its floor) for fusion. Include files
            // without vectors as well. A filename alone is not a content match.
            let literal = if files.is_empty() {
                phrase.iter().copied().filter(|file| in_content.contains(file)).collect::<HashSet<_>>()
            } else {
                HashSet::new()
            };
            for &file in &literal {
                margins.entry(file).or_insert(crate::words::FLOOR);
            }
            let in_order: HashSet<i64> = if terms > 1 {
                phrase.iter().copied().collect()
            } else {
                HashSet::new()
            };
            by_words = margins
                .keys()
                .map(|&file| {
                    (
                        file,
                        if in_order.contains(&file) {
                            crate::store::WordsMatch::Phrase
                        } else {
                            crate::store::WordsMatch::Words
                        },
                    )
                })
                .collect();
            for file in &name_only {
                if by_words.contains_key(file) {
                    by_words.insert(*file, crate::store::WordsMatch::Name);
                }
            }
            #[cfg(test)]
            if crate::relevance::coverage_ab::on() {
                let terms = crate::words::terms(text);
                let mut shares: HashMap<i64, f64> = HashMap::new();
                for term in &terms {
                    for (file, _) in store.exact(term, filter)? {
                        *shares.entry(file).or_default() += 1.0 / terms.len() as f64;
                    }
                }
                crate::relevance::coverage_ab::SHARES.with(|all| *all.borrow_mut() = shares);
            }
            #[cfg(test)]
            phases::mark("words");
            #[cfg(test)]
            phases::SOUND.with(|seen| seen.set(sound.is_some()));
            let mut ranked = store.rank_for(&query, sound.as_ref(), filter, &margins, files.is_empty().then_some(&literal))?;
            #[cfg(test)]
            phases::mark("rank");
            if !files.is_empty() || text.contains('.') {
                let read: Vec<(PathBuf, Option<String>)> = files
                    .iter()
                    .map(|file| {
                        let indexed = store.picture_text(file).ok().flatten();
                        (file.clone(), indexed.or_else(|| self.examples.text(file)))
                    })
                    .collect();
                let clued = crate::clues::code_by_clues(&store, text, &read, filter)?;
                if !clued.is_empty() {
                    put_first(&mut ranked, &clued, &store, &mut by_words)?;
                }
            }
            if looks_like_a_name(text) {
                let named = store.named_exactly(text, filter)?;
                if !named.is_empty() {
                    put_named_first(&mut ranked, &named, &mut by_words);
                }
            }
            ranked.split_references();
            ranked
        } else if filter != Filter::default() {
            Ranked::all_close(lock(&self.shared.store).newest(filter)?)
        } else {
            return Ok(Page {
                id: 0,
                hits: Vec::new(),
                more: false,
                close: true,
                weak_from: None,
                more_close: false,
            });
        };
        #[cfg(test)]
        phases::mark("clues_and_names");
        let ranking = Arc::new(Ranking {
            id,
            ranked: ranked.files,
            close: ranked.close,
            default_end: ranked.close + ranked.nearest,
            excluded: files.iter().map(|file| path_key(file)).collect(),
            reasons: ranked.reasons,
            by_words,
            at: ranked.at,
            text: text.to_owned(),
            query,
            next: Mutex::new(0),
            copied: Mutex::default(),
        });
        {
            let mut latest = lock(&self.latest_search);
            if latest.get(window).is_none_or(|current| current.id < id) {
                latest.insert(window.to_owned(), ranking.clone());
            }
        }
        if ranking.default_end == 0 {
            return Ok(Page {
                id,
                hits: Vec::new(),
                more: !ranking.ranked.is_empty(),
                close: true,
                weak_from: None,
                more_close: false,
            });
        }
        self.next_page(&ranking, exists)
    }

    #[cfg(test)]
    pub fn phases(&self) -> Vec<(&'static str, u64)> {
        phases::take()
    }

    #[cfg(test)]
    pub fn sounded(&self) -> bool {
        phases::sounded()
    }

    #[cfg(test)]
    pub fn z_of(&self, path: &Path) -> Option<f64> {
        let (file, _) = lock(&self.shared.store).file_at(path).ok().flatten()?;
        crate::relevance::measured_z(file)
    }

    #[cfg(test)]
    pub fn latest_search_id(&self, window: &str) -> Option<u64> {
        lock(&self.latest_search).get(window).map(|ranking| ranking.id)
    }

    fn page_with_the_words(&self, hit: &Hit, text: &str) -> Option<u64> {
        let by_words = matches!(
            hit.why.by_words,
            Some(crate::store::WordsMatch::Words | crate::store::WordsMatch::Phrase)
        );
        if !by_words
            || hit.why.reason != Some(crate::relevance::Reason::Words)
            || hit.category != browse::Category::Document
            || !crate::matches::is_paged(&hit.path)
            || text.trim().is_empty()
        {
            return None;
        }
        let details = self.match_details(&hit.path, text, None).ok()?;
        details.snippets.iter().find_map(|snippet| snippet.page)
    }

    pub fn failure(&self, path: &Path) -> Option<String> {
        lock(&self.shared.store).failure(path).ok().flatten()
    }

    pub fn failures(&self, most: usize) -> Result<(Vec<(PathBuf, String)>, u64), String> {
        lock(&self.shared.store).failures(most).map_err(|e| e.to_string())
    }

    pub fn match_details(&self, path: &Path, query: &str, at: Option<u64>) -> Result<crate::matches::Details, String> {
        if crate::embed::code::is_code_path(path) {
            return crate::matches::of_code(path, query, at);
        }
        let (text, scanned) = {
            let store = lock(&self.shared.store);
            (store.picture_text(path)?, store.page_texts(path)?)
        };
        Ok(match text {
            Some(text) => crate::matches::of_picture(&text, query),
            None => crate::matches::of_document(path, query, at, &scanned).unwrap_or_default(),
        })
    }

    pub fn stop_refining(&self, window: &str, search: u64, path: &Path) -> Result<(), String> {
        let Some((file, _)) = lock(&self.shared.store).file_at(path)? else { return Ok(()) };
        let mut moments = lock(&self.moments);
        if moments.wanted.get(window) == Some(&(search, file)) {
            moments.wanted.remove(window);
        }
        Ok(())
    }

    pub fn refine_moment(&self, window: &str, search: u64, path: &Path) -> Result<Option<u64>, String> {
        let Some(ranking) = lock(&self.latest_search).get(window).filter(|r| r.id == search).cloned() else {
            return Ok(None);
        };
        let Some(query) = ranking.query else { return Ok(None) };
        let Some((file, browse::Category::Audio)) = lock(&self.shared.store).file_at(path)? else {
            return Ok(None);
        };
        let Some(&clip) = ranking.at.get(&file) else { return Ok(None) };
        let key = (window.to_owned(), search, file);
        let _pin = crate::access::on_behalf(Some(crate::access::Behalf::showing_in(window)), || {
            crate::access::admit(path, crate::access::Purpose::Show)
        })
        .map_err(|refused| {
            lock(&self.moments).found.retain(|key, _| key.2 != file);
            refused.says().to_owned()
        })?;
        {
            let mut moments = lock(&self.moments);
            if let Some(&found) = moments.found.get(&key) {
                return Ok(Some(found));
            }
            moments.wanted.insert(window.to_owned(), (search, file));
        }
        let still_wanted = || {
            lock(&self.moments).wanted.get(window) == Some(&(search, file))
                && lock(&self.latest_search).get(window).is_some_and(|r| r.id == search)
        };
        let pieces = self
            .shared
            .embedder
            .embed_sound_pieces(path, clip as f64 / 1000.0, MOMENT_PIECE, MOMENT_PIECE / 2.0, &|| !still_wanted())
            .map_err(|e| e.to_string())?;
        if !still_wanted() {
            return Ok(None);
        }
        let query = crate::vectors::to_floats(&query);
        let best = pieces
            .iter()
            .map(|(at, record)| (*at, crate::vectors::similarity(&query, record)))
            .max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0)))
            .map(|(at, _)| at);
        if let Some(at) = best {
            let mut moments = lock(&self.moments);
            if moments.found.len() >= MOST_MOMENTS {
                moments.found.clear();
            }
            moments.found.insert(key, at);
        }
        Ok(best)
    }

    pub fn search_more(&self, id: u64) -> Result<Page, String> {
        let ranking = lock(&self.latest_search)
            .values()
            .find(|ranking| ranking.id == id)
            .cloned();
        let ranking = ranking.ok_or_else(|| "That search has been replaced by a newer one.".to_owned())?;
        self.next_page(&ranking, browse::is_file_like)
    }

    fn next_page(&self, ranking: &Ranking, exists: impl Fn(&Path) -> bool) -> Result<Page, String> {
        let mut next = lock(&ranking.next);
        let end_of_part = if *next < ranking.default_end { ranking.default_end } else { ranking.ranked.len() };
        let mut weak_from = None;
        let mut found = Vec::with_capacity(SEARCH_RESULTS);
        while *next < end_of_part && found.len() < SEARCH_RESULTS {
            let strong = *next < ranking.close;
            let end = (*next + SEARCH_RESULTS).min(if strong { ranking.close } else { end_of_part });
            let batch = &ranking.ranked[*next..end];
            let hits = lock(&self.shared.store).hits(batch)?;
            #[cfg(test)]
            phases::mark("hits");
            let mut used = batch.len();
            for mut hit in hits {
                if !exists(&hit.path)
                    || (!ranking.excluded.is_empty() && ranking.excluded.contains(&path_key(&hit.path)))
                {
                    continue;
                }
                let file = hit.file;
                if hit.category == browse::Category::Code {
                    if lock(&ranking.copied).contains(&file) {
                        continue;
                    }
                    let copies = self.copies_of(&hit)?;
                    lock(&ranking.copied).extend(copies.iter().map(|(id, _)| *id));
                    hit.copies = copies.into_iter().map(|(_, path)| path).collect();
                    #[cfg(test)]
                    phases::mark("copies");
                }
                hit.why = ranking.why(file);
                if let Some(page) = self.page_with_the_words(&hit, &ranking.text) {
                    hit.why.at = Some(page);
                    #[cfg(test)]
                    phases::mark("page_with_the_words");
                }
                if !strong {
                    weak_from.get_or_insert(found.len());
                }
                found.push(hit);
                if found.len() == SEARCH_RESULTS {
                    used = batch
                        .iter()
                        .position(|(id, _)| *id == file)
                        .map_or(batch.len(), |at| at + 1);
                    break;
                }
            }
            *next += used;
        }
        Ok(Page {
            id: ranking.id,
            hits: found,
            more: *next < ranking.ranked.len(),
            close: weak_from != Some(0),
            weak_from,
            more_close: *next < ranking.default_end,
        })
    }

    pub fn code_projects(&self) -> Result<Vec<(String, PathBuf)>, String> {
        let folders = lock(&self.shared.store).code_folders()?;
        let mut roots: HashMap<PathBuf, usize> = HashMap::new();
        for folder in folders {
            if let Some(root) = crate::embed::code::project_root(&folder.join("_")) {
                *roots.entry(root).or_default() += 1;
            }
        }
        let mut by_name: HashMap<String, (PathBuf, usize)> = HashMap::new();
        for (root, count) in roots {
            let name = root
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            if name.is_empty() {
                continue;
            }
            let entry = by_name.entry(name).or_insert((root.clone(), 0));
            if count > entry.1 {
                *entry = (root, count);
            }
        }
        let mut out: Vec<(String, PathBuf)> = by_name.into_iter().map(|(name, (root, _))| (name, root)).collect();
        out.sort();
        Ok(out)
    }

    pub fn code_project_folder(&self, name: &str) -> Result<Option<i64>, String> {
        let Some((_, root)) = self
            .code_projects()?
            .into_iter()
            .find(|(known, _)| known.eq_ignore_ascii_case(name))
        else {
            return Ok(None);
        };
        Ok(lock(&self.shared.store).folder_id(&root)?)
    }

    fn copies_of(&self, hit: &crate::store::Hit) -> Result<Vec<(i64, PathBuf)>, String> {
        let candidates = lock(&self.shared.store).code_of_size(hit.size, hit.file)?;
        if candidates.is_empty() {
            return Ok(Vec::new());
        }
        let Ok(this) = std::fs::read(&hit.path) else {
            return Ok(Vec::new());
        };
        Ok(candidates
            .into_iter()
            .filter(|(_, path)| std::fs::read(path).is_ok_and(|other| other == this))
            .collect())
    }

    pub fn also_in(&self, path: &Path, line: u64) -> Result<Vec<AlsoIn>, String> {
        let found = lock(&self.shared.store).like_code(path, line, ALSO_IN, 5)?;
        Ok(found
            .into_iter()
            .map(|(other, at, score)| {
                let symbol = crate::embed::code::chunks_of(&other)
                    .ok()
                    .and_then(|chunks| {
                        chunks
                            .into_iter()
                            .find(|chunk| u64::from(chunk.start) == at)
                            .map(|chunk| chunk.symbol)
                    })
                    .unwrap_or_default();
                AlsoIn {
                    path: other.to_string_lossy().into_owned(),
                    line: at,
                    symbol,
                    similarity: score,
                }
            })
            .collect())
    }

    pub fn gpu(&self) -> Option<String> {
        self.shared.embedder.gpu()
    }

    pub fn shared_gpu(&self) -> Option<String> {
        self.shared.embedder.shared_gpu()
    }

    pub fn gpu_check(&self) -> Option<String> {
        self.shared.embedder.gpu_check()
    }

    pub fn model_status(&self) -> ModelStatus {
        self.shared.embedder.model_status()
    }

    pub fn retry_model_setup(&self) {
        self.shared.embedder.retry_model_setup();
    }

    pub fn set_device(&self, device: Device) -> Result<(), String> {
        self.shared.embedder.set_device(device).map_err(|e| e.to_string())
    }

    pub fn index_breadth_first(&self) {
        self.shared.breadth_first.store(true, Ordering::Relaxed);
        self.shared.control.more_work();
    }

    pub fn stats(&self) -> Stats {
        let failed = lock(&self.shared.store).failure_count().unwrap_or(0);
        Stats {
            files: self.shared.counts.files().saturating_sub(failed),
            bytes: self.shared.counts.bytes(),
            failed,
        }
    }

    pub fn is_empty(&self) -> bool {
        lock(&self.shared.rules).is_empty()
    }

    pub fn set_index_hours(&self, hours: Option<crate::hours::Hours>) {
        *lock(&self.shared.index_hours) = hours;
        self.follow_the_clock(crate::hours::now());
    }

    pub fn follow_the_clock(&self, minute: u32) {
        let held = lock(&self.shared.index_hours).is_some_and(|hours| !hours.contains(minute));
        if self.shared.control.set_held(held) && !held {
            self.look_soon();
        }
    }

    pub fn held_until(&self) -> Option<String> {
        if !self.shared.control.is_held() {
            return None;
        }
        lock(&self.shared.index_hours).map(|hours| crate::hours::clock(hours.start))
    }

    pub fn queue_models(&self,pair:&crate::embed::profiles::Pair)->Result<(),String>{
        if self.shared.is_busy(){return Err("Index busy".into())}
        lock(&self.shared.store).queue_models(pair).map_err(String::from)
    }

    pub fn progress(&self) -> Option<Progress> {
        let _store = lock(&self.shared.store);
        let generation = self.shared.generation();
        let paused = self.shared.control.is_paused();
        let turbo = self.shared.control.is_turbo();
        let held_until = self.held_until();
        let indexing = lock(&self.shared.progress).snapshot(paused);
        indexing.map(|progress| Progress { generation, turbo, held_until: held_until.clone(), ..progress }).or_else(|| {
            let Refining { left, total } = self.shared.refining();
            (left > 0).then(|| Progress {
                generation,
                name: "Refining index".into(),
                queued: 0,
                counting: false,
                found: total,
                done: total - left,
                total,
                paused,
                updating: false,
                refining: true,
                folders: Vec::new(),
                turbo,
                held_until,
            })
        })
    }

    pub fn set_turbo(&self, turbo: bool, generation: Option<u64>) {
        let _store = lock(&self.shared.store);
        if !self.shared.is_busy() || generation.is_some_and(|g| g != self.shared.generation()) {
            return;
        }
        self.shared.set_turbo(turbo);
    }

    pub fn indexed_types(&self) -> Categories {
        self.shared.types()
    }

    pub fn set_indexed_types(&self, types: Categories) -> Result<(), String> {
        let before = self.shared.types();
        lock(&self.shared.store)
            .set_indexed_types(types)
            .map_err(|e| format!("Couldn't save the setting. {e}"))?;
        self.shared.indexed_types.store(types.bits(), Ordering::Relaxed);
        let dropped: Vec<browse::Category> = browse::CATEGORIES
            .iter()
            .copied()
            .filter(|&kind| before.contains(kind) && !types.contains(kind))
            .collect();
        if dropped.is_empty() {
            return Ok(());
        }
        let gone: Vec<PathBuf> = self
            .indexed_roots()
            .into_iter()
            .filter(|root| {
                let kind = root
                    .file_name()
                    .and_then(|name| browse::category_of(&name.to_string_lossy()));
                types.is_empty() || (kind.is_some_and(|kind| dropped.contains(&kind)) && !root.is_dir())
            })
            .collect();
        if !gone.is_empty() {
            self.remove_many(&gone)?;
        }
        self.shared.control.poke();
        let mut store = lock(&self.shared.store);
        let removed = store.remove_categories(&dropped);
        self.shared.recount_refining(&store);
        self.shared.finish_if_idle(&store)?;
        Ok(removed?)
    }

    pub fn count_of_type(&self, kind: browse::Category) -> Result<u64, String> {
        Ok(lock(&self.shared.store).count_of(kind)?)
    }

    pub fn count_indexed_in(&self, path: &Path) -> Result<u64, String> {
        let counts = lock(&self.shared.store).files_under_each(&[path.to_path_buf()])?;
        Ok(counts.into_iter().next().unwrap_or(0))
    }

    pub fn check_for_changes(&self) {
        self.chores().check_everything();
    }

    pub fn check_for_added_types(&self) {
        let _store = lock(&self.shared.store);
        if !lock(&self.shared.rules).is_empty() {
            self.shared.asked_checks.store(true, Ordering::SeqCst);
            self.shared.set_turbo(self.shared.always_full_speed.load(Ordering::SeqCst));
            self.check_for_changes();
        }
    }

    pub fn set_always_full_speed(&self, on: bool) {
        let _store = lock(&self.shared.store);
        self.shared.always_full_speed.store(on, Ordering::SeqCst);
        self.shared.set_turbo(on && (self.shared.is_busy() || self.shared.asked_checks.load(Ordering::SeqCst)));
    }

    pub fn start_watching(&self) {
        #[cfg(target_os = "linux")]
        {
            use crate::watch::{LOOK_AFTER_OPENING, LOOK_AT_MOST_EVERY, LOOK_EVERY};
            self.start_looking_with(LOOK_EVERY, LOOK_AFTER_OPENING, LOOK_AT_MOST_EVERY);
        }
        #[cfg(not(target_os = "linux"))]
        self.start_watching_with(crate::watch::SETTLE);
    }

    #[cfg_attr(all(target_os = "linux", not(test)), allow(dead_code))]
    pub fn start_watching_with(&self, settle: Duration) {
        *lock(&self.watching) = Some(crate::watch::start(self.chores(), settle));
    }

    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub fn start_looking_with(&self, every: Duration, after_asking: Duration, at_most_every: Duration) {
        *lock(&self.watching) = Some(crate::watch::poll(self.chores(), every, after_asking, at_most_every));
    }

    pub fn look_soon(&self) {
        if let Some(watching) = lock(&self.watching).as_ref() {
            watching.look_soon();
        }
    }

    pub fn set_paused(&self, paused: bool) -> Result<(), String> {
        self.pause_current(paused, None)
    }

    pub fn pause_current(&self, paused: bool, generation: Option<u64>) -> Result<(), String> {
        let store = lock(&self.shared.store);
        if generation.is_some_and(|g| g != self.shared.generation()) || (paused && !self.shared.is_busy()) {
            return Ok(());
        }
        self.shared.set_paused(&store, paused)?;
        if !paused {
            self.shared.control.more_work();
        }
        Ok(())
    }

    #[allow(dead_code)] // SeekGrain: its caller (`index_everything`) is gone
    pub fn set_everything_counted(
        &self,
        roots: &[PathBuf],
        counted: impl Fn(&Path) -> Option<Vec<(PathBuf, u64)>>,
    ) -> Result<(), String> {
        let mut store = lock(&self.shared.store);
        let mut rules = lock(&self.shared.rules).clone();
        let roots: Vec<PathBuf> = roots
            .iter()
            .filter(|root| self.is_left_to_index(&rules, root))
            .cloned()
            .collect();
        rules::add(&mut rules, &roots);
        self.replace_rules(&mut store, rules)?;
        self.shared.control.poke();
        self.start_jobs_counted(&store, &roots, counted)
    }

    fn is_left_to_index(&self, rules: &Rules, root: &Path) -> bool {
        !unindexable::is_unindexable(root) && !self.shared.is_excluded(root) && !effective(rules, root)
    }

    fn replace_rules(&self, store: &mut Store, rules: Rules) -> Result<(), String> {
        let (gone, new): (Vec<PathBuf>, Vec<PathBuf>) = {
            let current = lock(&self.shared.rules);
            (
                current.difference(&rules).cloned().collect(),
                rules.difference(&current).cloned().collect(),
            )
        };
        if gone.is_empty() && new.is_empty() {
            return Ok(());
        }
        store.save_rules_diff(gone.iter(), new.iter())?;
        *lock(&self.shared.rules) = rules;
        self.lists_changed();
        Ok(())
    }

    fn start_jobs(&self, store: &Store, roots: &[PathBuf]) -> Result<(), String> {
        self.start_jobs_counted(store, roots, |_| None)
    }

    fn start_jobs_counted(
        &self,
        store: &Store,
        roots: &[PathBuf],
        counted: impl Fn(&Path) -> Option<Vec<(PathBuf, u64)>>,
    ) -> Result<(), String> {
        if roots.is_empty() {
            return Ok(());
        }
        let ids = store.add_jobs(roots)?;
        if !self.shared.is_busy() && self.shared.control.is_paused() {
            self.shared.set_paused(store, false)?;
        }
        // Explicit submissions take the current preference before either worker wakes.
        self.shared.set_turbo(self.shared.always_full_speed.load(Ordering::SeqCst));
        let already = store.files_under_each(roots).unwrap_or_else(|_| vec![0; roots.len()]);
        for ((id, root), already) in ids.into_iter().zip(roots).zip(already) {
            self.queue_job_counted(id, root.clone(), already, counted(root));
        }
        Ok(())
    }

    fn queue_job_having_done(&self, id: i64, root: PathBuf, already: u64) {
        self.queue_job_counted(id, root, already, None);
    }

    fn queue_job_counted(&self, id: i64, root: PathBuf, already: u64, counted: Option<Vec<(PathBuf, u64)>>) {
        {
            let mut pending = lock(&self.shared.pending);
            let mut progress = lock(&self.shared.progress);
            pending.add(root.clone());
            let (ticket, _) = progress.add_job_having_done(id, root, already);
            if let Some(folders) = counted {
                progress.counted_already(ticket, &folders);
            }
        }
        self.shared.control.more_work();
        let _ = lock(&self.counter).send(());
    }

    pub(crate) fn chores(&self) -> Chores {
        Chores {
            shared: self.shared.clone(),
        }
    }
}

#[derive(Clone)]
pub struct Chores {
    shared: Arc<Shared>,
}

impl Chores {
    pub fn check_later(&self, paths: impl IntoIterator<Item = PathBuf>) {
        let added = {
            let mut quiet = lock(&self.shared.quiet);
            paths.into_iter().fold(false, |added, path| quiet.add(path) | added)
        };
        if added {
            self.shared.control.more_work();
        }
    }

    pub fn forget(&self, paths: impl IntoIterator<Item = PathBuf>) {
        let gone: Vec<PathBuf> = paths
            .into_iter()
            .filter(|path| self.shared.is_indexed(path) && indexer::is_gone(path))
            .collect();
        if gone.is_empty() {
            return;
        }
        let mut store = lock(&self.shared.store);
        if let Err(e) = store.remove_paths(&gone) {
            eprintln!("SeekGrain: couldn't forget what has been deleted: {e}");
        }
        self.shared.recount_refining(&store);
        let _ = self.shared.finish_if_idle(&store);
    }

    pub fn moved(&self, from: &Path, to: &Path) {
        let wanted = self.shared.is_indexed(to);
        let mut store = lock(&self.shared.store);
        let followed = wanted
            && match store.rename_path(from, to) {
                Ok(followed) => followed,
                Err(e) => {
                    eprintln!("SeekGrain: couldn't follow {} to {}: {e}", from.display(), to.display());
                    false
                }
            };
        if !followed && let Err(e) = store.remove_paths(&[from.to_owned()]) {
            eprintln!("SeekGrain: couldn't forget {}, which has been moved: {e}", from.display());
        }
        self.shared.recount_refining(&store);
        let _ = self.shared.finish_if_idle(&store);
        drop(store);
        if wanted {
            self.check_later([to.to_owned()]);
        }
    }

    pub fn roots(&self) -> BTreeSet<PathBuf> {
        lock(&self.shared.rules).clone()
    }

    pub fn check_everything(&self) {
        crate::code_scope::forget();
        self.check_later(self.roots());
    }

    pub fn is_indexed(&self, path: &Path) -> bool {
        self.shared.is_indexed(path)
    }
}

impl Drop for Index {
    fn drop(&mut self) {
        self.shared.control.shut_down();
        self.shared.embedder.release();
    }
}

const CHILDREN_TOGETHER: usize = 32;

trait Facts {
    fn unindexable(&self, path: &Path) -> bool;
    fn excluded(&self, path: &Path) -> bool;
    fn excluded_here(&self, path: &Path) -> bool;
    fn types(&self) -> Categories;
    fn indexed(&self, path: &Path) -> bool;
    fn covered(&self, path: &Path) -> bool;
    fn root_below(&self, path: &Path) -> bool;
    fn pending(&self, path: &Path) -> bool;
    fn queued(&self, path: &Path) -> bool;
    fn paused(&self) -> bool;
    fn held(&self) -> bool;
    fn cloud(&self, path: &Path) -> CloudOnly;
    fn failed(&self, path: &Path) -> bool;
}

fn looks_like_a_name(text: &str) -> bool {
    let words: Vec<&str> = text.split_whitespace().collect();
    match words.len() {
        0 => false,
        1 => true,
        2..=4 => words
            .iter()
            .any(|word| word.contains(['.', '_', '-']) || word.chars().any(|c| c.is_ascii_digit())),
        _ => false,
    }
}

fn put_named_first(ranked: &mut Ranked, named: &[i64], by_words: &mut HashMap<i64, crate::store::WordsMatch>) {
    let first: HashSet<i64> = named.iter().copied().collect();
    ranked.remove_promoted_references(&first);
    let was_close: HashSet<i64> = ranked.files[..ranked.close].iter().map(|&(file, _)| file).collect();
    let scores: HashMap<i64, f32> = ranked.files.iter().copied().collect();
    let rest: Vec<(i64, f32)> = ranked
        .files
        .iter()
        .copied()
        .filter(|(file, _)| !first.contains(file))
        .collect();
    let still_close = rest.iter().filter(|(file, _)| was_close.contains(file)).count();
    let mut files: Vec<(i64, f32)> = named
        .iter()
        .map(|&file| (file, scores.get(&file).copied().unwrap_or(0.0)))
        .collect();
    for &file in named {
        ranked.reasons.insert(file, crate::relevance::Reason::Words);
        by_words.insert(file, crate::store::WordsMatch::Name);
    }
    ranked.close = files.len() + still_close;
    files.extend(rest);
    ranked.files = files;
}

fn put_first(
    ranked: &mut Ranked,
    clued: &[crate::clues::Found],
    store: &crate::store::Store,
    by_words: &mut HashMap<i64, crate::store::WordsMatch>,
) -> Result<(), String> {
    for found in clued {
        by_words.remove(&found.file);
    }
    let first: HashSet<i64> = clued.iter().map(|found| found.file).collect();
    ranked.remove_promoted_references(&first);
    let was_close: HashSet<i64> = ranked.files[..ranked.close].iter().map(|&(file, _)| file).collect();
    let scores: HashMap<i64, f32> = ranked.files.iter().copied().collect();
    let rest: Vec<(i64, f32)> = ranked
        .files
        .iter()
        .copied()
        .filter(|(file, _)| !first.contains(file))
        .collect();
    let still_close = rest.iter().filter(|(file, _)| was_close.contains(file)).count();
    let mut files: Vec<(i64, f32)> = clued
        .iter()
        .map(|found| (found.file, scores.get(&found.file).copied().unwrap_or(0.0)))
        .collect();
    let paths = store.hits(&files).map_err(|e| e.to_string())?;
    for hit in &paths {
        let Some(found) = clued.iter().find(|found| found.file == hit.file) else {
            continue;
        };
        ranked.reasons.insert(found.file, crate::relevance::Reason::Clues);
        if let Some(line) = crate::clues::best_line(&hit.path, &found.phrases) {
            ranked.at.insert(found.file, line);
        }
    }
    ranked.close = files.len() + still_close;
    files.extend(rest);
    ranked.files = files;
    Ok(())
}

const ALSO_IN: f32 = 0.97;

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AlsoIn {
    pub path: String,
    pub line: u64,
    pub symbol: String,
    pub similarity: f32,
}

fn status_of(facts: &impl Facts, path: &Path, is_file: Option<bool>) -> IndexStatus {
    if facts.unindexable(path) {
        return IndexStatus::Unindexable;
    }
    if facts.excluded(path) {
        return IndexStatus::Excluded;
    }
    let types = facts.types();
    if types.is_empty() {
        return IndexStatus::TypeNotIndexed;
    }
    let kind = path
        .file_name()
        .and_then(|name| browse::category_of(&name.to_string_lossy()));
    if kind.is_some_and(|kind| !types.contains(kind)) && is_file.unwrap_or_else(|| browse::is_file_like(path)) {
        return IndexStatus::TypeNotIndexed;
    }
    if !facts.indexed(path) {
        return if facts.root_below(path) {
            IndexStatus::PartlyIndexed
        } else {
            IndexStatus::NotIndexed
        };
    }
    if !facts.pending(path) {
        if is_file.unwrap_or_else(|| browse::is_file_like(path)) && facts.failed(path) {
            return IndexStatus::Failed;
        }
        match facts.cloud(path) {
            CloudOnly::Not => IndexStatus::Indexed,
            CloudOnly::Partly => IndexStatus::PartlyCloudOnly,
            CloudOnly::Wholly => IndexStatus::CloudOnly,
        }
    } else if facts.paused() {
        IndexStatus::Paused
    } else if facts.held() {
        IndexStatus::Waiting
    } else {
        IndexStatus::Indexing
    }
}

fn state_of(facts: &impl Facts, path: &Path, is_file: Option<bool>) -> IndexState {
    let status = status_of(facts, path, is_file);
    let queued = facts.queued(path);
    let removable = match status {
        IndexStatus::Indexed
        | IndexStatus::CloudOnly
        | IndexStatus::PartlyCloudOnly
        | IndexStatus::Indexing
        | IndexStatus::Failed
        | IndexStatus::Paused
        | IndexStatus::Waiting => queued || !facts.covered(path),
        IndexStatus::PartlyIndexed => true,
        _ => false,
    };
    IndexState {
        status,
        queued,
        excluded_here: facts.excluded_here(path),
        removable,
    }
}

struct Asked<'a>(&'a Shared);

impl Facts for Asked<'_> {
    fn unindexable(&self, path: &Path) -> bool {
        unindexable::is_unindexable(path)
    }
    fn excluded(&self, path: &Path) -> bool {
        self.0.is_excluded(path)
    }
    fn excluded_here(&self, path: &Path) -> bool {
        lock(&self.0.excluded).contains(path)
    }
    fn types(&self) -> Categories {
        self.0.types()
    }
    fn indexed(&self, path: &Path) -> bool {
        effective(&lock(&self.0.rules), path)
    }
    fn covered(&self, path: &Path) -> bool {
        covered(&lock(&self.0.rules), path)
    }
    fn root_below(&self, path: &Path) -> bool {
        self.0.has_inclusion_below(path)
    }
    fn pending(&self, path: &Path) -> bool {
        lock(&self.0.pending).touches(path)
    }
    fn queued(&self, path: &Path) -> bool {
        lock(&self.0.progress).is_job_root(path)
    }
    fn paused(&self) -> bool {
        self.0.control.is_paused()
    }
    fn held(&self) -> bool {
        self.0.control.is_held()
    }
    fn cloud(&self, path: &Path) -> CloudOnly {
        if crate::cloud::is_remote(path) {
            return CloudOnly::Wholly;
        }
        let mut store = lock(&self.0.store);
        if !crate::cloud::remote_mounts_below(path).is_empty() {
            return remote_below(&store, path);
        }
        store.cloud_of(path).unwrap_or(CloudOnly::Not)
    }
    fn failed(&self, path: &Path) -> bool {
        lock(&self.0.store).failure(path).ok().flatten().is_some()
    }
}

fn remote_below(store: &Store, path: &Path) -> CloudOnly {
    if store.files_below(path).unwrap_or(true) {
        CloudOnly::Partly
    } else {
        CloudOnly::Wholly
    }
}

#[derive(PartialEq)]
struct Children {
    unindexable: bool,
    each_may_be_unindexable: bool,
    excluded_above: bool,
    excluded: HashSet<OsString>,
    types: Categories,
    indexed_above: bool,
    roots: HashSet<OsString>,
    roots_below: HashSet<OsString>,
    pending_above: bool,
    pending: HashSet<OsString>,
    job_roots: HashSet<OsString>,
    paused: bool,
    held: bool,
    cloud: HashMap<OsString, CloudOnly>,
    failed: HashSet<OsString>,
}

#[derive(PartialEq)]
pub struct FolderStates(Children);

impl FolderStates {
    pub fn state(&self, path: &Path, is_file: Option<bool>) -> IndexState {
        state_of(&self.0, path, is_file)
    }
}

impl Children {
    fn of(index: &Index, folder: &Path) -> Self {
        let shared = &index.shared;
        let failed: HashSet<OsString> =
            lock(&shared.store).failed_in(folder).unwrap_or_default().into_iter().map(OsString::from).collect();
        let cloud = {
            let mut store = lock(&shared.store);
            let mut cloud: HashMap<OsString, CloudOnly> = store
                .cloud_in(folder)
                .unwrap_or_default()
                .into_iter()
                .map(|(name, cloud)| (OsString::from(name), cloud))
                .collect();
            for mount in crate::cloud::remote_mounts_below(folder) {
                let Some(first) = mount
                    .strip_prefix(folder)
                    .ok()
                    .and_then(|rest| rest.components().next())
                else {
                    continue;
                };
                let child = folder.join(first);
                let state = if child == mount {
                    CloudOnly::Wholly
                } else {
                    remote_below(&store, &child)
                };
                cloud.insert(first.as_os_str().to_owned(), state);
            }
            cloud
        };
        let may_differ = unindexable::children_may_differ(folder);
        let unindexable = unindexable::is_unindexable(folder) && !may_differ;
        let excluded_above = shared.is_excluded(folder);
        let excluded = names_in(inside(&lock(&shared.excluded), folder), folder);
        let (indexed_above, roots, roots_below) = {
            let rules = lock(&shared.rules);
            let excluded = lock(&shared.excluded);
            let is_excluded =
                |path: &Path| !excluded.is_empty() && path.ancestors().any(|above| excluded.contains(above));
            let deeper = inside(&rules, folder)
                .filter(|path| path.parent() != Some(folder))
                .filter(|path| !unindexable::is_unindexable(path) && !is_excluded(path));
            (
                effective(&rules, folder),
                names_in(inside(&rules, folder), folder),
                children_with_something(deeper, folder),
            )
        };
        let (pending_above, pending) = lock(&shared.pending).touching_children(folder);
        let job_roots = lock(&shared.progress).job_root_children(folder);
        Self {
            unindexable,
            each_may_be_unindexable: may_differ,
            excluded_above,
            excluded,
            types: shared.types(),
            indexed_above,
            roots,
            roots_below,
            pending_above,
            pending,
            job_roots,
            paused: shared.control.is_paused(),
            held: shared.control.is_held(),
            cloud,
            failed,
        }
    }

    fn name(path: &Path) -> &OsStr {
        path.file_name().expect("an entry of a folder has a name")
    }
}

impl Facts for Children {
    fn unindexable(&self, path: &Path) -> bool {
        self.unindexable || (self.each_may_be_unindexable && unindexable::is_unindexable(path))
    }
    fn excluded(&self, path: &Path) -> bool {
        self.excluded_above || self.excluded.contains(Self::name(path))
    }
    fn excluded_here(&self, path: &Path) -> bool {
        self.excluded.contains(Self::name(path))
    }
    fn types(&self) -> Categories {
        self.types
    }
    fn indexed(&self, path: &Path) -> bool {
        self.indexed_above || self.roots.contains(Self::name(path))
    }
    fn covered(&self, _path: &Path) -> bool {
        self.indexed_above
    }
    fn root_below(&self, path: &Path) -> bool {
        self.roots_below.contains(Self::name(path))
    }
    fn pending(&self, path: &Path) -> bool {
        self.pending_above || self.pending.contains(Self::name(path))
    }
    fn queued(&self, path: &Path) -> bool {
        self.job_roots.contains(Self::name(path))
    }
    fn paused(&self) -> bool {
        self.paused
    }
    fn held(&self) -> bool {
        self.held
    }
    fn cloud(&self, path: &Path) -> CloudOnly {
        self.cloud.get(Self::name(path)).copied().unwrap_or(CloudOnly::Not)
    }
    fn failed(&self, path: &Path) -> bool {
        self.failed.contains(Self::name(path))
    }
}

pub(crate) fn inside<'a>(set: &'a BTreeSet<PathBuf>, folder: &'a Path) -> impl Iterator<Item = &'a PathBuf> + 'a {
    set.range::<Path, _>((Bound::Excluded(folder), Bound::Unbounded))
        .take_while(move |path| path.starts_with(folder))
}

fn names_in<'a>(paths: impl Iterator<Item = &'a PathBuf>, folder: &Path) -> HashSet<OsString> {
    paths
        .filter(|path| path.parent() == Some(folder))
        .filter_map(|path| path.file_name().map(OsStr::to_owned))
        .collect()
}

pub(crate) fn strictly_below<'a, V>(
    map: &'a BTreeMap<PathBuf, V>,
    folder: &'a Path,
) -> impl Iterator<Item = &'a PathBuf> + 'a {
    map.range::<Path, _>((Bound::Excluded(folder), Bound::Unbounded))
        .take_while(move |(path, _)| path.starts_with(folder))
        .map(|(path, _)| path)
}

pub(crate) fn children_with_something<'a>(
    below: impl Iterator<Item = &'a PathBuf>,
    folder: &Path,
) -> HashSet<OsString> {
    below
        .filter_map(|path| {
            Some(
                path.strip_prefix(folder)
                    .ok()?
                    .components()
                    .next()?
                    .as_os_str()
                    .to_owned(),
            )
        })
        .collect()
}

pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Default)]
pub struct Pending {
    paths: BTreeMap<PathBuf, u32>,
}

impl Pending {
    pub fn add(&mut self, path: PathBuf) {
        *self.paths.entry(path).or_insert(0) += 1;
    }

    pub fn release(&mut self, path: &Path) {
        if let Some(count) = self.paths.get_mut(path) {
            *count -= 1;
            if *count == 0 {
                self.paths.remove(path);
            }
        }
    }

    pub fn touches(&self, path: &Path) -> bool {
        path.ancestors().any(|above| self.paths.contains_key(above))
            || self
                .paths
                .range::<Path, _>((Bound::Included(path), Bound::Unbounded))
                .next()
                .is_some_and(|(below, _)| below.starts_with(path))
    }

    pub fn touching_children(&self, folder: &Path) -> (bool, HashSet<OsString>) {
        let above = folder.ancestors().any(|above| self.paths.contains_key(above));
        (
            above,
            children_with_something(strictly_below(&self.paths, folder), folder),
        )
    }

    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.paths.is_empty()
    }
}

#[cfg(test)]
mod phases {
    use std::cell::RefCell;
    use std::time::Instant;

    thread_local! {
        static MARKS: RefCell<(Option<Instant>, Vec<(&'static str, u64)>)> = const { RefCell::new((None, Vec::new())) };
        pub static SOUND: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    pub fn sounded() -> bool {
        SOUND.with(|seen| seen.get())
    }

    pub fn begin() {
        MARKS.with(|marks| *marks.borrow_mut() = (Some(Instant::now()), Vec::new()));
    }

    pub fn mark(name: &'static str) {
        MARKS.with(|marks| {
            let mut marks = marks.borrow_mut();
            if let Some(start) = marks.0 {
                let micros = start.elapsed().as_micros() as u64;
                marks.1.push((name, micros));
            }
        });
    }

    pub fn take() -> Vec<(&'static str, u64)> {
        MARKS.with(|marks| std::mem::take(&mut marks.borrow_mut().1))
    }
}


#[derive(Debug, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AddedFolders {
    pub added: Vec<String>,
    /// Folders already indexed, chosen again: checked for changes.
    pub rescanned: Vec<String>,
    /// (folder, the indexed folder it lies in)
    pub covered: Vec<(String, String)>,
    /// (indexed folder, the added folder that now holds it)
    pub absorbed: Vec<(String, String)>,
    /// (folder, why)
    pub refused: Vec<(String, String)>,
    pub aliased: Vec<(String, String)>,
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        time::{Duration, Instant},
    };

    use super::*;
    use crate::browse;

    fn embedder() -> Arc<dyn Embedder> {
        Arc::new(crate::embed::testing::Everything)
    }

    struct Fixture {
        data: PathBuf,
        photos: PathBuf,
        index: Index,
        _root: PathBuf,
    }

    fn make_photos(tag: &str) -> (PathBuf, PathBuf) {
        let root = std::env::temp_dir().join(format!("mesa-index-{tag}"));
        let _ = fs::remove_dir_all(&root);
        let photos = root.join("photos");
        fs::create_dir_all(photos.join("sub")).unwrap();
        for name in ["a.jpg", "b.png", "notes.txt", "setup.exe", ".hidden.jpg", "sub/c.jpg"] {
            fs::write(photos.join(name), "x").unwrap();
        }
        (root, photos)
    }

    impl Fixture {
        fn new(tag: &str) -> Self {
            Self::with_embedder(tag, embedder())
        }

        fn with_embedder(tag: &str, embedder: Arc<dyn Embedder>) -> Self {
            let (root, photos) = make_photos(tag);
            let data = root.join("data");
            let index = Index::open(&data, embedder).unwrap();
            Self {
                data,
                photos,
                index,
                _root: root,
            }
        }

        fn settle(&self) {
            let started = Instant::now();
            loop {
                let busy = !lock(&self.index.shared.pending).is_empty()
                    || !lock(&self.index.shared.store).unfinished_jobs().unwrap().is_empty();
                if !busy {
                    return;
                }
                assert!(started.elapsed() < Duration::from_secs(20));
                thread::sleep(Duration::from_millis(5));
            }
        }

        fn count(&self, table: &str) -> i64 {
            lock(&self.index.shared.store).count_rows(table)
        }

        fn wait_for(&self, what: &str, done: impl Fn() -> bool) {
            let started = Instant::now();
            while !done() {
                assert!(started.elapsed() < Duration::from_secs(20), "waited 20 s for {what}");
                thread::sleep(Duration::from_millis(5));
            }
        }
    }

    #[test]
    fn a_late_reply_cannot_index_a_readded_path() {
        use crate::embed::{Error, Item, Outcome, testing::{Everything, Held}};

        #[derive(Default)]
        struct Delayed {
            gate: Held,
            calls: AtomicU64,
            block: u64,
        }

        impl Embedder for Delayed {
            fn embed(&self, items: &[Item], stop: &(dyn Fn() -> bool + Sync),
                     done: &mut dyn FnMut(usize, Outcome)) -> Result<(), Error> {
                if self.calls.fetch_add(1, Ordering::SeqCst) == self.block {
                    self.gate.embed(items, stop, done)
                } else {
                    Everything.embed(items, stop, done)
                }
            }
        }

        for block in [0, 1] {
            let delayed = Arc::new(Delayed { block, ..Delayed::default() });
            let f = Fixture::with_embedder(&format!("late-{block}"), delayed.clone());
            let path = f.photos.join("notes.txt");
            f.index.index_breadth_first();
            f.index.set(&path, true).unwrap();
            delayed.gate.wait_until_embedding();
            let previous = f.index.progress().unwrap();
            assert_eq!(previous.refining, block == 1);
            f.index.set_paused(true).unwrap();
            f.index.set(&path, false).unwrap();
            assert!(f.index.progress().is_none());
            assert!(!f.index.shared.control.is_paused());
            assert!(!f.index.shared.control.is_turbo());
            f.index.set_always_full_speed(false);
            f.index.set(&path, true).unwrap();
            f.index.set_turbo(true, Some(previous.generation));
            f.index.pause_current(true, Some(previous.generation)).unwrap();
            let current = f.index.progress().unwrap();
            assert!(!current.turbo && !current.paused && current.generation != previous.generation);
            delayed.gate.let_go();
            f.wait_for("both passes", || f.index.progress().is_none());
            f.settle();
            assert_eq!(delayed.calls.load(Ordering::SeqCst), block + 3);
            assert_eq!((f.count("files"), f.count("embeddings"), f.count("jobs")), (1, 2, 0));
            assert_eq!(fs::read_to_string(&path).unwrap(), "x");
        }
    }

    #[test]
    fn removing_a_folder_also_cancels_its_waiting_storage_retry() {
        let f = Fixture::new("waiting-removal");
        f.index.set(&f.photos, true).unwrap();
        f.settle();
        lock(&f.index.shared.store).add_job(&f.photos).unwrap();
        assert_eq!(f.count("jobs"), 1);
        f.index.set(&f.photos, false).unwrap();
        assert_eq!(f.count("jobs"), 0);
        assert!(f.index.progress().is_none());
        assert_eq!(f.count("files"), 0);
    }

    #[test]
    fn indexes_folder_recursively() {
        let f = Fixture::new("folder");
        f.index.set(&f.photos, true).unwrap();
        f.settle();

        assert_eq!(f.count("files"), 4);
        assert_eq!(f.count("embeddings"), 4);
        assert_eq!(f.index.status(&f.photos), IndexStatus::Indexed);
        assert_eq!(
            f.index.status(&f.photos.join("sub").join("c.jpg")),
            IndexStatus::Indexed
        );
        assert_eq!(
            f.index.status(&f.photos.parent().unwrap().join("elsewhere")),
            IndexStatus::NotIndexed
        );
    }

    fn every_page(index: &Index, first: Page) -> Vec<Page> {
        let mut pages = vec![first];
        while pages.last().unwrap().more {
            pages.push(index.search_more(pages[0].id).unwrap());
        }
        pages
    }

    fn assert_well_paged(pages: &[Page]) {
        assert!(pages[0].close);
        let parts = pages.iter().position(|page| !page.close).unwrap_or(pages.len());
        assert!(pages[parts..].iter().all(|page| !page.close));
        for (at, page) in pages.iter().enumerate() {
            assert_eq!(
                page.more_close,
                at + 1 < parts,
                "page {at} of {}, {parts} close",
                pages.len()
            );
        }
        for part in [&pages[..parts], &pages[parts..]] {
            assert!(part.iter().all(|page| page.hits.len() <= SEARCH_RESULTS));
            if let Some((_, full)) = part.split_last() {
                assert!(full.iter().all(|page| page.hits.len() == SEARCH_RESULTS));
            }
        }
    }

    #[test]
    fn a_reference_can_share_a_page_and_continue_without_opening_the_tail() {
        let f = Fixture::new("reference-pages");
        for i in 0..30 {
            fs::write(f.photos.join(format!("item-{i}.jpg")), "x").unwrap();
        }
        f.index.set(&f.photos, true).unwrap();
        f.settle();
        let ranked = (0..30)
            .map(|i| {
                let path = f.photos.join(format!("item-{i}.jpg"));
                (lock(&f.index.shared.store).file_at(&path).unwrap().unwrap().0, 0.7)
            })
            .collect();
        let ranking = Ranking {
            id: 1,
            ranked,
            close: 23,
            default_end: 27,
            excluded: Vec::new(),
            reasons: HashMap::new(),
            by_words: HashMap::new(),
            at: HashMap::new(),
            text: String::new(),
            query: None,
            next: Mutex::new(0),
            copied: Mutex::default(),
        };
        let next = || f.index.next_page(&ranking, |p| !p.ends_with("item-2.jpg")).unwrap();
        let first = next();
        assert_eq!((first.hits.len(), first.weak_from, first.more_close), (24, Some(22), true));
        let second = next();
        assert_eq!((second.hits.len(), second.weak_from, second.more_close, second.more), (2, Some(0), false, true));
        let tail = next();
        assert_eq!((tail.hits.len(), tail.weak_from, tail.more), (3, Some(0), false));
        let files: Vec<_> = [first, second, tail].into_iter().flat_map(|page| page.hits).map(|hit| hit.file).collect();
        assert_eq!(files, ranking.ranked.iter().enumerate().filter_map(|(i, h)| (i != 2).then_some(h.0)).collect::<Vec<_>>());
    }

    #[test]
    fn common_content_pages_once_per_file_and_survives_a_late_response() {
        struct Texts {
            blocked: Sender<()>,
            resume: Mutex<mpsc::Receiver<()>>,
        }
        impl Embedder for Texts {
            fn embed(
                &self,
                items: &[crate::embed::Item],
                _: &(dyn Fn() -> bool + Sync),
                done: &mut dyn FnMut(usize, crate::embed::Outcome),
            ) -> Result<(), crate::embed::Error> {
                for (i, _) in items.iter().enumerate() {
                    done(i, crate::embed::Outcome::Vectors(
                        vec![crate::vectors::Located { locator: 0, record: crate::vectors::random_record() }],
                        Some("巡检记录 巡检记录".into()), Vec::new(),
                    ));
                }
                Ok(())
            }

            fn embed_query(&self, text: &str) -> Result<crate::vectors::Record, crate::embed::Error> {
                if text == "earlier" {
                    self.blocked.send(()).unwrap();
                    self.resume.lock().unwrap().recv_timeout(Duration::from_secs(15)).unwrap();
                }
                Ok(crate::vectors::random_record())
            }
        }
        let (blocked, wait) = mpsc::channel();
        let (resume, rx) = mpsc::channel();
        let f = Fixture::with_embedder("common-content", Arc::new(Texts { blocked, resume: Mutex::new(rx) }));
        let docs = f.photos.join("docs");
        fs::create_dir_all(&docs).unwrap();
        for i in 0..128 {
            fs::write(docs.join(format!("note-{i}.txt")), "巡检记录 巡检记录").unwrap();
        }
        f.index.set(&docs, true).unwrap();
        f.settle();
        thread::scope(|scope| {
            let early = scope.spawn(|| f.index.search_for("main", "earlier", &[], Filter::default()).unwrap());
            wait.recv_timeout(Duration::from_secs(5)).unwrap();
            let first = f.index.search_for("main", "巡检记录", &[], Filter::default()).unwrap();
            resume.send(()).unwrap();
            assert!(early.join().unwrap().id < first.id);
            assert_eq!(f.index.latest_search_id("main"), Some(first.id));
            assert_eq!(first.hits.len(), SEARCH_RESULTS);
            let pages = every_page(&f.index, first);
            assert!(pages.iter().all(|p| p.close));
            let paths: HashSet<_> = pages.iter().flat_map(|p| p.hits.iter()).map(|hit| {
                assert_eq!(hit.why.reason, Some(crate::relevance::Reason::Words));
                &hit.path
            }).collect();
            assert_eq!(paths.len(), 128);
            assert_eq!(pages.iter().map(|p| p.hits.len()).sum::<usize>(), 128);
        });
        let images = Filter { category: Some(browse::Category::Image), ..Filter::default() };
        assert!(f.index.search("巡检记录", images).unwrap().hits.is_empty());
        let miss = f.index.search("巡检记录 演奏", Filter::default()).unwrap();
        assert!(every_page(&f.index, miss).iter().flat_map(|page| &page.hits).all(|hit| hit.why.by_words.is_none()));
    }

    #[test]
    fn search_pages_through_results() {
        let f = Fixture::new("search");
        let many = f.photos.join("many");
        fs::create_dir_all(&many).unwrap();
        for n in 0..SEARCH_RESULTS + 10 {
            fs::write(many.join(format!("{n}.jpg")), "x").unwrap();
        }
        f.index.set(&f.photos, true).unwrap();
        f.settle();

        let everything = Filter::default();
        let pages = every_page(&f.index, f.index.search("a dog on a beach", everything).unwrap());
        assert_well_paged(&pages);
        let hits: Vec<_> = pages.iter().flat_map(|page| page.hits.iter()).collect();
        assert_eq!(hits.len(), SEARCH_RESULTS + 10 + 4);
        assert!(hits.iter().all(|hit| hit.path.starts_with(&f.photos)));

        let documents = Filter {
            category: Some(browse::Category::Document),
            ..everything
        };
        let only: Vec<_> = every_page(&f.index, f.index.search("a dog on a beach", documents).unwrap())
            .into_iter()
            .flat_map(|page| page.hits)
            .map(|hit| hit.path)
            .collect();
        assert_eq!(only, [f.photos.join("notes.txt")]);

        let before_any = Filter {
            to_ms: Some(1),
            ..everything
        };
        assert!(f.index.search("a dog on a beach", before_any).unwrap().hits.is_empty());
        assert!(f.index.search("   ", everything).unwrap().hits.is_empty());
    }

    #[test]
    fn a_moment_is_only_found_for_a_recording_of_the_latest_search() {
        let f = Fixture::new("moment");
        f.index.set(&f.photos, true).unwrap();
        f.settle();
        let first = f.index.search_for("w", "a dog on a beach", &[], Filter::default()).unwrap();
        let notes = f.photos.join("notes.txt");
        // Not a recording: nothing to hear again.
        assert_eq!(f.index.refine_moment("w", first.id, &notes), Ok(None));
        let second = f.index.search_for("w", "a cat", &[], Filter::default()).unwrap();
        assert_ne!(first.id, second.id);
        // An older search of the window, or a search of another window: nothing.
        assert_eq!(f.index.refine_moment("w", first.id, &notes), Ok(None));
        assert_eq!(f.index.refine_moment("other", second.id, &notes), Ok(None));
    }

    #[test]
    fn a_stop_ends_only_the_refinement_it_names() {
        let f = Fixture::new("moment-stop");
        f.index.set(&f.photos, true).unwrap();
        f.settle();
        let a = f.photos.join("a.jpg");
        let b = f.photos.join("b.png");
        let file_of = |path: &Path| lock(&f.index.shared.store).file_at(path).unwrap().unwrap().0;
        lock(&f.index.moments).wanted.insert("w".into(), (7, file_of(&b)));
        f.index.stop_refining("w", 7, &a).unwrap();
        f.index.stop_refining("w", 6, &b).unwrap();
        f.index.stop_refining("other", 7, &b).unwrap();
        assert_eq!(lock(&f.index.moments).wanted.get("w"), Some(&(7, file_of(&b))), "a stale stop ended the newer request");
        f.index.stop_refining("w", 7, &b).unwrap();
        assert_eq!(lock(&f.index.moments).wanted.get("w"), None);
    }

    #[test]
    fn exclude_file_in_indexed_folder() {
        let f = Fixture::new("exclude");
        f.index.set(&f.photos, true).unwrap();
        f.settle();

        f.index.exclude_many(&[f.photos.join("a.jpg")]).unwrap();
        assert_eq!(f.count("files"), 3);
        assert_eq!(f.index.status(&f.photos.join("a.jpg")), IndexStatus::Excluded);
        assert_eq!(f.index.status(&f.photos.join("b.png")), IndexStatus::Indexed);
        assert_eq!(f.index.status(&f.photos), IndexStatus::Indexed);

        f.index.set(&f.photos, true).unwrap();
        f.settle();
        assert_eq!(f.count("files"), 3);

        f.index.stop_excluding_many(&[f.photos.join("a.jpg")]).unwrap();
        f.settle();
        assert_eq!(f.count("files"), 4);
        assert_eq!(f.index.status(&f.photos.join("a.jpg")), IndexStatus::Indexed);
    }

    #[test]
    fn remove_indexed_folder() {
        let f = Fixture::new("remove");
        f.index.set(&f.photos, true).unwrap();
        f.settle();

        f.index.set(&f.photos.join("sub"), false).unwrap();
        assert_eq!(f.count("files"), 4);
        f.index.set(&f.photos, false).unwrap();
        assert_eq!(f.count("files"), 0);
        assert_eq!(f.count("embeddings"), 0);
        assert_eq!(f.index.status(&f.photos), IndexStatus::NotIndexed);
        assert!(f.index.indexed_roots().is_empty());
    }

    #[test]
    fn reindex_picks_up_changes() {
        let f = Fixture::new("again");
        f.index.set(&f.photos, true).unwrap();
        f.settle();

        fs::remove_file(f.photos.join("a.jpg")).unwrap();
        fs::write(f.photos.join("new.png"), "x").unwrap();
        fs::write(f.photos.join("sub").join("newer.mp4"), "x").unwrap();
        f.index.set(&f.photos, true).unwrap();
        f.settle();

        assert_eq!(f.count("files"), 5);
        assert_eq!(f.count("embeddings"), 5);
        assert_eq!(f.count("free_slots"), 1);
    }

    fn interrupted_run(tag: &str, paused: bool) -> (PathBuf, PathBuf, PathBuf) {
        use crate::{
            browse::Category,
            store::{ScannedDir, ScannedFile},
        };
        let (root, photos) = make_photos(tag);
        let data = root.join("data");
        let mut store = Store::open(&data).unwrap();
        store.save_rules(&BTreeSet::from([photos.clone()])).unwrap();
        store.add_job(&photos).unwrap();
        let a = ScannedFile {
            failure: None,
            name: "a.jpg".into(),
            category: Category::Image,
            modified_ms: 1,
            size: 1,
            vectors: vec![crate::vectors::Located {
                locator: 0,
                record: crate::vectors::random_record(),
            }],
            words: None,
            pages: Vec::new(),
            words_only: false,
            depth: crate::store::Depth::Full,
        };
        let scan = ScannedDir {
            path: photos.clone(),
            files: vec![a],
            cloud: Vec::new(),
            complete: false,
            subfolders: None,
        };
        store.write_scans(&[scan], &|_| true).unwrap();
        store.set_paused(paused).unwrap();
        (root, data, photos)
    }

    fn open(root: PathBuf, data: PathBuf, photos: PathBuf) -> Fixture {
        let index = Index::open(&data, embedder()).unwrap();
        Fixture {
            data,
            photos,
            index,
            _root: root,
        }
    }

    #[test]
    fn pause_survives_restart() {
        let (root, data, photos) = interrupted_run("paused-restart", true);
        let f = open(root, data, photos);

        assert_eq!(f.index.status(&f.photos), IndexStatus::Paused);
        assert_eq!(f.index.status(&f.photos.join("b.png")), IndexStatus::Paused);
        assert!(f.index.progress().unwrap().paused);
        thread::sleep(Duration::from_millis(150));
        assert_eq!(f.count("files"), 1);

        f.index.set_paused(false).unwrap();
        f.settle();
        assert_eq!(f.count("files"), 4);
        assert_eq!(f.index.status(&f.photos), IndexStatus::Indexed);
        assert!(f.index.progress().is_none());
        assert_eq!(
            Index::open(&f.data, embedder()).unwrap().status(&f.photos),
            IndexStatus::Indexed
        );
    }

    #[test]
    fn cancel_removes_partial_work() {
        let (root, data, photos) = interrupted_run("cancel", true);
        let f = open(root, data, photos);
        assert_eq!(f.count("files"), 1);

        f.index.stop_indexing().unwrap();
        assert!(f.index.progress().is_none());
        f.settle();
        assert_eq!(f.count("files"), 0);
        assert_eq!(f.count("embeddings"), 0);
        assert_eq!(f.index.status(&f.photos), IndexStatus::NotIndexed);
        assert!(f.index.progress().is_none());
        assert!(!f.index.shared.control.is_paused());
        assert!(lock(&f.index.shared.store).load_rules().unwrap().is_empty());
    }

    #[test]
    fn work_in_flight_is_not_kept_after_its_folder_goes() {
        for clear in [false, true] {
            let held = Arc::new(crate::embed::testing::Held::default());
            let f = Fixture::with_embedder(if clear { "in-flight-clear" } else { "in-flight-remove" }, held.clone());
            f.index.set(&f.photos, true).unwrap();
            held.wait_until_embedding();
            if clear {
                f.index.clear_all_data().unwrap();
            } else {
                f.index.set(&f.photos, false).unwrap();
            }
            held.let_go();
            std::thread::sleep(Duration::from_millis(1500));
            f.settle();
            assert_eq!(f.count("files"), 0, "clear={clear}");
            assert_eq!(f.count("embeddings"), 0, "clear={clear}");
            assert_eq!(f.index.status(&f.photos), IndexStatus::NotIndexed, "clear={clear}");
        }
    }

    #[test]
    fn indexing_goes_on_in_the_same_run_once_there_is_room() {
        let f = Fixture::with_embedder("full-disk-retry", Arc::new(crate::embed::testing::Wordy));
        f.index.set_always_full_speed(true);
        f.index.pretend_free_space(Some(10_000_000));
        f.index.limit_database_growth(Some(8));
        f.index.set(&f.photos, true).unwrap();
        f.wait_for("the full drive to stop the run", || f.index.storage_problem().is_some() && f.index.progress().is_none());
        let while_full = f.count("files");
        assert!(while_full < 4, "files {while_full}");
        let problem = f.index.storage_problem().expect("the full drive is reported");
        assert_eq!(problem.free_bytes, 10_000_000);
        // Still full: no automatic run, and a retry says how little room there is.
        assert!(!f.index.check_storage());
        assert!(f.index.retry_storage().unwrap_err().contains("10 MB free"));
        let embedded_before = crate::embed::testing::wordy_embedded_under(&f.photos);
        // Room again (the database may grow, the drive has 2 GB free): the run goes on by itself.
        f.index.limit_database_growth(None);
        f.index.pretend_free_space(Some(2_000_000_000));
        assert!(f.index.check_storage());
        assert_eq!(f.index.storage_problem(), None);
        f.settle();
        assert_eq!(f.count("files"), 4);
        assert_eq!(f.count("embeddings"), 4);
        let embedded_again = crate::embed::testing::wordy_embedded_under(&f.photos) - embedded_before;
        eprintln!("files stored while full {while_full}, embedded again {embedded_again}");
        assert!(embedded_again <= 4 - while_full as usize, "stored files were embedded again: {embedded_again}");
    }

    #[test]
    fn index_hours_hold_indexing_and_let_it_go_on() {
        use crate::hours::Hours;
        let f = Fixture::with_embedder("index-hours", Arc::new(crate::embed::testing::Wordy));
        f.index.set_index_hours(Some(Hours { start: 60, end: 120 }));
        f.index.follow_the_clock(0);
        assert_eq!(f.index.held_until().as_deref(), Some("01:00"));
        f.index.set(&f.photos, true).unwrap();
        f.wait_for("the job to be queued", || f.index.progress().is_some());
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(f.count("files"), 0, "nothing is read outside the hours");
        let progress = f.index.progress().unwrap();
        assert_eq!(progress.held_until.as_deref(), Some("01:00"));
        assert!(!progress.paused, "the hold is not the person's pause");
        assert_eq!(f.index.status(&f.photos.join("a.jpg")), IndexStatus::Waiting);

        // The hours begin: indexed.
        f.index.follow_the_clock(90);
        assert_eq!(f.index.held_until(), None);
        f.settle();
        assert_eq!(f.count("files"), 4);

        // Outside again, then the setting is turned off: held, then free at any hour.
        f.index.follow_the_clock(200);
        assert!(f.index.held_until().is_some());
        f.index.set_index_hours(None);
        assert_eq!(f.index.held_until(), None);

        // The person's pause is kept apart: pausing and the hours ending don't undo each other.
        fs::write(f.photos.join("d.jpg"), "x").unwrap();
        f.index.set_index_hours(Some(Hours { start: 60, end: 120 }));
        f.index.follow_the_clock(90);
        f.index.set(&f.photos.join("d.jpg"), true).unwrap();
        f.index.set_paused(true).unwrap();
        f.index.follow_the_clock(200);
        f.index.follow_the_clock(90);
        assert!(f.index.progress().is_none_or(|progress| progress.paused), "letting the hold go didn't end the pause");
    }

    #[derive(Default)]
    struct Paced {
        calls: AtomicU64,
        embedded: AtomicU64,
    }

    impl Paced {
        fn calls(&self) -> u64 {
            self.calls.load(Ordering::SeqCst)
        }
        fn embedded(&self) -> u64 {
            self.embedded.load(Ordering::SeqCst)
        }
    }

    impl Embedder for Paced {
        fn embed(
            &self,
            items: &[crate::embed::Item],
            stop: &(dyn Fn() -> bool + Sync),
            done: &mut dyn FnMut(usize, crate::embed::Outcome),
        ) -> Result<(), crate::embed::Error> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            for i in 0..items.len() {
                if stop() {
                    return Ok(());
                }
                thread::sleep(Duration::from_millis(40));
                self.embedded.fetch_add(1, Ordering::SeqCst);
                let record = crate::vectors::random_record();
                done(i, crate::embed::Outcome::Vectors(vec![crate::vectors::Located { locator: 0, record }], None, Vec::new()));
            }
            Ok(())
        }

        fn embed_query(&self, _: &str) -> Result<crate::vectors::Record, crate::embed::Error> {
            Ok(crate::vectors::random_record())
        }
    }

    #[test]
    fn the_hours_ending_during_a_run_hold_it_without_spinning() {
        use crate::hours::Hours;
        let paced = Arc::new(Paced::default());
        let f = Fixture::with_embedder("hours-during-run", paced.clone());
        for n in 0..40 {
            fs::write(f.photos.join(format!("n{n}.jpg")), "x").unwrap();
        }
        f.index.set_always_full_speed(true);
        f.index.set_index_hours(Some(Hours { start: 60, end: 120 }));
        f.index.follow_the_clock(90);
        f.index.set(&f.photos, true).unwrap();
        f.wait_for("a few files to be read", || paced.embedded() >= 5);

        f.index.follow_the_clock(120);
        thread::sleep(Duration::from_millis(300));
        let (embedded, calls) = (paced.embedded(), paced.calls());
        thread::sleep(Duration::from_millis(1500));
        assert_eq!(paced.embedded(), embedded, "no file is read outside the hours");
        assert!(paced.calls() <= calls + 1, "the model was asked {} times while held", paced.calls() - calls);
        assert!(embedded < 44, "the hold came before the end of the run");
        assert_eq!(f.index.progress().and_then(|progress| progress.held_until).as_deref(), Some("01:00"));

        f.index.follow_the_clock(60);
        f.settle();
        assert_eq!(f.count("files"), 44);
        assert_eq!(paced.embedded(), 44, "each file read once");
    }

    #[test]
    fn index_hours_across_midnight_and_with_the_persons_pause() {
        use crate::hours::Hours;
        let f = Fixture::with_embedder("hours-midnight", embedder());
        f.index.set_index_hours(Some(Hours { start: 22 * 60, end: 6 * 60 }));
        for (minute, held) in [(21 * 60 + 59, true), (22 * 60, false), (23 * 60 + 59, false), (0, false), (6 * 60 - 1, false), (6 * 60, true)] {
            f.index.follow_the_clock(minute);
            assert_eq!(f.index.held_until().is_some(), held, "at {}", crate::hours::clock(minute));
        }
        assert_eq!(f.index.held_until().as_deref(), Some("22:00"));
        // Changed while held: the new start is what is said; hours that take in now let it go at once.
        f.index.shared.control.set_held(true);
        *lock(&f.index.shared.index_hours) = Some(Hours { start: 23 * 60, end: 5 * 60 });
        assert_eq!(f.index.held_until().as_deref(), Some("23:00"));

        // Held, then paused by the person; the hours begin: still paused. Resumed: goes on.
        f.index.set_index_hours(Some(Hours { start: 60, end: 120 }));
        f.index.follow_the_clock(0);
        f.index.set(&f.photos, true).unwrap();
        f.wait_for("the job to be queued", || f.index.progress().is_some());
        f.index.set_paused(true).unwrap();
        f.index.follow_the_clock(90);
        thread::sleep(Duration::from_millis(300));
        assert_eq!(f.count("files"), 0, "the person's pause outlasts the hold");
        assert!(f.index.progress().unwrap().paused);
        // The folder says why it waits, as the progress does: the person's pause first.
        assert_eq!(f.index.status(&f.photos), IndexStatus::Paused);
        f.index.follow_the_clock(0);
        assert_eq!(f.index.status(&f.photos), IndexStatus::Paused, "paused and held: the pause is said");
        f.index.follow_the_clock(90);

        // Resumed by the person while held: still held, nothing read until the hours begin.
        f.index.follow_the_clock(0);
        f.index.set_paused(false).unwrap();
        thread::sleep(Duration::from_millis(300));
        assert_eq!(f.count("files"), 0, "resuming doesn't override the hours");
        let progress = f.index.progress().unwrap();
        assert!(!progress.paused && progress.held_until.is_some());
        assert_eq!(f.index.status(&f.photos), IndexStatus::Waiting, "held only: waiting for the hours");
        assert_eq!(f.index.state(&f.photos).status, IndexStatus::Waiting);
        let listed = f.index.folder_states(&f.photos);
        assert_eq!(listed.state(&f.photos.join("a.jpg"), Some(true)).status, IndexStatus::Waiting, "a listing says it too");
        f.index.follow_the_clock(61);
        f.settle();
        assert_eq!(f.count("files"), 4);
    }

    #[test]
    fn an_unfinished_run_waits_for_the_hours_from_the_start() {
        use crate::hours::Hours;
        let (root, data, photos) = interrupted_run("hours-at-start", false);
        let paced = Arc::new(Paced::default());
        // Hours that don't take in now, whatever the time of this computer's clock is.
        let now = crate::hours::now();
        let hours = Hours { start: (now + 120) % 1440, end: (now + 180) % 1440 };
        let index = Index::open_held(&data, paced.clone(), false, Some(Categories::ALL), Some(hours)).unwrap();
        thread::sleep(Duration::from_millis(500));
        assert_eq!(paced.calls(), 0, "nothing was read outside the hours");
        assert!(index.progress().is_some_and(|progress| progress.held_until.is_some()));
        drop((index, photos));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_failed_resume_keeps_the_full_drive_shown() {
        let f = Fixture::with_embedder("full-disk-resume-fails", Arc::new(crate::embed::testing::Wordy));
        f.index.set_always_full_speed(true);
        f.index.pretend_free_space(Some(10_000_000));
        f.index.limit_database_growth(Some(8));
        f.index.set(&f.photos, true).unwrap();
        f.wait_for("the full drive to stop the run", || f.index.storage_problem().is_some() && f.index.progress().is_none());
        assert!(f.index.storage_problem().is_some());
        f.index.limit_database_growth(None);
        f.index.pretend_free_space(Some(2_000_000_000));
        f.index.fail_listing_unfinished_jobs(true);
        // The automatic attempt fails: still shown as full, nothing queued.
        assert!(!f.index.check_storage());
        assert!(f.index.storage_problem().is_some(), "the full drive was forgotten while nothing runs");
        // The user's retry says why, and still shows it.
        let why = f.index.retry_storage().unwrap_err();
        assert!(why.contains("couldn't be read"), "{why}");
        assert!(f.index.storage_problem().is_some());
        // Readable again: the retry goes on.
        f.index.fail_listing_unfinished_jobs(false);
        f.index.retry_storage().unwrap();
        assert_eq!(f.index.storage_problem(), None);
        f.settle();
        assert_eq!(f.count("files"), 4);
    }

    #[test]
    fn folders_are_added_and_removed_one_by_one() {
        use crate::embed::testing::{Wordy, wordy_embedded_under};
        let f = Fixture::with_embedder("folders-one-by-one", Arc::new(Wordy));
        let docs = f._root.join("docs");
        fs::create_dir_all(docs.join("inner")).unwrap();
        for name in ["x.txt", "inner/y.txt"] {
            fs::write(docs.join(name), "x").unwrap();
        }
        let shown = |path: &Path| path.display().to_string();

        let said = f.index.add_folders(&[f.photos.clone()]).unwrap();
        assert_eq!(said.added, vec![shown(&f.photos)]);
        f.settle();
        let photos_read = wordy_embedded_under(&f.photos);
        assert_eq!(photos_read, 4);

        // The inner folder first, then the folder holding it: the inner one is taken in, its files kept.
        let said = f.index.add_folders(&[docs.join("inner")]).unwrap();
        assert_eq!(said.added, vec![shown(&docs.join("inner"))]);
        f.settle();
        let said = f.index.add_folders(&[docs.clone(), docs.join("inner"), f.photos.join("sub")]).unwrap();
        assert_eq!(said.added, vec![shown(&docs)]);
        assert_eq!(said.absorbed, vec![(shown(&docs.join("inner")), shown(&docs))]);
        assert!(said.covered.contains(&(shown(&f.photos.join("sub")), shown(&f.photos))), "{said:?}");
        assert!(said.covered.contains(&(shown(&docs.join("inner")), shown(&docs))), "{said:?}");
        f.settle();
        assert_eq!(lock(&f.index.shared.rules).clone(), BTreeSet::from([f.photos.clone(), docs.clone()]));
        assert_eq!(f.count("files"), 6);
        assert_eq!(wordy_embedded_under(&f.photos), photos_read, "adding docs read the photos again");
        assert_eq!(wordy_embedded_under(&docs.join("inner")), 1, "taking in the inner folder read it again");

        // The same folder, spelled in upper case: only checked again, and not added twice.
        let upper = PathBuf::from(shown(&f.photos).to_uppercase());
        let said = f.index.add_folders(&[upper]).unwrap();
        assert_eq!((said.added.len(), said.rescanned.clone()), (0, vec![shown(&f.photos)]));
        f.settle();
        assert_eq!(lock(&f.index.shared.rules).clone().len(), 2);
        assert_eq!(wordy_embedded_under(&f.photos), photos_read, "unchanged files were read again");

        // A refused folder (excluded) doesn't keep another out.
        let other = f._root.join("other");
        fs::create_dir_all(&other).unwrap();
        fs::write(other.join("z.txt"), "x").unwrap();
        f.index.exclude_within(&docs, &[docs.join("inner")]).unwrap();
        let said = f.index.add_folders(&[docs.join("inner"), other.clone()]).unwrap();
        assert_eq!(said.added, vec![shown(&other)]);
        assert_eq!(said.refused.len(), 1);
        assert!(said.refused[0].1.contains("已被排除"), "{:?}", said.refused);
        f.settle();
        assert_eq!(f.count("files"), 6, "docs/inner left, other came");

        // Excluding is only for what lies in an indexed folder.
        assert!(f.index.exclude_within(&docs, &[f._root.join("elsewhere")]).unwrap_err().contains("不在"));
        assert!(f.index.exclude_within(&other, &[other.clone()]).unwrap_err().contains("已索引的文件夹本身"));

        // Removing one keeps the others and their files.
        f.index.remove_many(&[other.clone()]).unwrap();
        f.settle();
        assert_eq!(lock(&f.index.shared.rules).clone(), BTreeSet::from([f.photos.clone(), docs.clone()]));
        assert_eq!(f.count("files"), 5);

        // After a restart: the same folders and exclusions, nothing read again.
        let Fixture { data, photos, index, _root } = f;
        drop(index);
        let index = Index::open(&data, Arc::new(Wordy)).unwrap();
        let f = Fixture { data, photos, index, _root };
        f.settle();
        assert_eq!(lock(&f.index.shared.rules).clone(), BTreeSet::from([f.photos.clone(), docs.clone()]));
        assert!(f.index.is_excluded(&docs.join("inner")));
        assert_eq!(f.count("files"), 5);
        assert_eq!(wordy_embedded_under(&f.photos), photos_read);
    }


    #[test]
    fn paths_that_arent_whole_are_refused_and_changes_take_turns() {
        let f = Fixture::new("folders-not-whole");
        let photos = identity::chosen(&f.photos);
        let said = f.index.add_folders(&[PathBuf::from("photos"), PathBuf::from(r"\photos"), photos.clone()]).unwrap();
        assert_eq!(said.refused.len(), 2, "{said:?}");
        assert!(said.refused.iter().all(|(_, why)| why == incomplete_path()), "{said:?}");
        assert_eq!(said.added, vec![photos.display().to_string()]);
        let error = f.index.exclude_within(&photos, &[PathBuf::from("sub")]).unwrap_err();
        assert!(error.contains(incomplete_path()), "{error}");
        assert!(!f.index.is_excluded(&photos.join("sub")));
        f.settle();
        f.index.set(&photos, false).unwrap();
        f.settle();

        let index = &f.index;
        let upper = PathBuf::from(photos.display().to_string().to_uppercase());
        std::thread::scope(|scope| {
            scope.spawn(|| index.add_folders(&[photos.join("sub")]).unwrap());
            scope.spawn(|| index.add_folders(std::slice::from_ref(&photos)).unwrap());
            scope.spawn(|| index.add_folders(std::slice::from_ref(&upper)).unwrap());
        });
        f.settle();
        assert_eq!(lock(&f.index.shared.rules).iter().cloned().collect::<Vec<_>>(), vec![photos.clone()]);
        assert_eq!(f.count("files"), 4);
    }

    #[cfg(windows)]
    #[test]
    fn folders_are_known_by_their_real_place() {
        use crate::embed::testing::Wordy;
        let f = Fixture::with_embedder("folders-real-place", Arc::new(Wordy));
        let root = identity::chosen(&f._root);
        let docs = root.join("Docs");
        fs::create_dir_all(docs.join("Inner")).unwrap();
        fs::write(docs.join("Inner").join("y.txt"), "y").unwrap();
        fs::write(docs.join("x.txt"), "x").unwrap();
        let photos = identity::chosen(&f.photos);
        let alias = root.join("alias");
        let made = std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).arg(&alias).arg(&docs).output().unwrap();
        assert!(made.status.success());
        let shown = |path: &Path| path.display().to_string();

        let said = f.index.add_folders(&[photos.clone(), docs.clone()]).unwrap();
        assert_eq!(said.added.len(), 2, "{said:?}");
        f.settle();
        let rules = lock(&f.index.shared.rules).clone();

        let upper = PathBuf::from(format!("{}\\", shown(&docs).to_uppercase()));
        let verbatim = PathBuf::from(format!(r"\\?\{}", shown(&photos)));
        let said = f.index.add_folders(&[upper, verbatim, alias.clone(), alias.join("Inner")]).unwrap();
        assert!(said.added.is_empty() && said.aliased.is_empty(), "{said:?}");
        assert_eq!(said.rescanned.len(), 2, "{said:?}");
        assert!(said.rescanned.contains(&shown(&docs)) && said.rescanned.contains(&shown(&photos)), "{said:?}");
        assert_eq!(said.covered, vec![(shown(&alias.join("Inner")), shown(&docs))]);
        assert_eq!(lock(&f.index.shared.rules).clone(), rules, "nothing added twice");

        // A folder of another indexed folder, or the folder itself, can't be excluded from this one.
        let other = f.index.exclude_within(&photos, &[docs.join("Inner")]).unwrap_err();
        assert!(other.contains("属于已索引的") && other.contains("Docs"), "{other}");
        let itself = f.index.exclude_within(&photos, &[docs.clone()]).unwrap_err();
        assert!(itself.contains("另一个已索引的文件夹"), "{itself}");
        let gone = f.index.exclude_within(&root.join("never indexed"), &[docs.join("Inner")]).unwrap_err();
        assert!(gone.contains("已不在索引中"), "{gone}");

        // Picked through the junction: kept as the indexed folder spells it, and its files leave the index.
        let kept = f.index.exclude_within(&docs, &[alias.join("Inner")]).unwrap();
        assert_eq!(kept, vec![docs.join("Inner")]);
        assert!(f.index.is_excluded(&docs.join("Inner").join("y.txt")));
        f.settle();
        assert_eq!(f.index.status(&docs.join("Inner").join("y.txt")), IndexStatus::Excluded);
        assert_eq!(f.index.status(&docs.join("x.txt")), IndexStatus::Indexed);
        // Stopping it by another spelling finds it.
        f.index.stop_excluding_many(&[PathBuf::from(shown(&docs.join("Inner")).to_lowercase())]).unwrap();
        assert!(!f.index.is_excluded(&docs.join("Inner").join("y.txt")));

        // A new folder chosen through a junction is added at its real place, and said so.
        let music = root.join("Music");
        fs::create_dir_all(&music).unwrap();
        let to_music = root.join("to music");
        let made = std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).arg(&to_music).arg(&music).output().unwrap();
        assert!(made.status.success());
        let said = f.index.add_folders(&[to_music.clone()]).unwrap();
        assert_eq!(said.added, vec![shown(&music)]);
        assert_eq!(said.aliased, vec![(shown(&to_music), shown(&music))]);
        f.settle();
        for link in [&alias, &to_music] {
            fs::remove_dir(link).unwrap();
        }
        assert!(docs.join("x.txt").exists() && music.exists(), "the folders themselves are untouched");
    }
    #[test]
    fn a_file_handed_over_is_searched_with_only_while_the_search_box_holds_it() {
        let f = Fixture::new("attachment-ends");
        let outside = f._root.join("outside.jpg");
        fs::write(&outside, "x").unwrap();
        let files = [outside.clone()];
        assert!(f.index.search_for("main", "", &files, Filter::default()).is_err(), "searched with a file never handed over");
        // Dropped on the window, but the page never took it on the search box: still not readable.
        f.index.offer_drop("main", vec![outside.clone()]);
        assert!(f.index.search_for("main", "", &files, Filter::default()).is_err(), "a drop elsewhere in the window was granted");
        assert_eq!(f.index.accept_drop("main", &files), files.to_vec());
        f.index.search_for("main", "", &files, Filter::default()).unwrap();
        assert!(f.index.search_for("widget", "", &files, Filter::default()).is_err(), "another window used the grant");
        // Another window's box changing doesn't end it; this window's box letting it go does.
        f.index.keep_attachments("widget", &[]);
        f.index.search_for("main", "", &files, Filter::default()).unwrap();
        f.index.keep_attachments("main", &[]);
        let after = f.index.search_for("main", "", &files, Filter::default());
        assert!(after.is_err(), "the kept vectors were still searched with: {:?}", after.map(|page| page.hits.len()));
        assert_eq!(f.index.example_progress(&files), vec![None], "what was read from it is still kept");
    }

    #[test]
    fn a_grant_that_ran_out_lets_its_file_go_unasked() {
        let f = Fixture::new("attachment-lapses");
        let outside = f._root.join("outside.jpg");
        fs::write(&outside, "x").unwrap();
        let files = [outside.clone()];
        f.index.offer_drop("main", vec![outside.clone()]);
        assert_eq!(f.index.accept_drop("main", &files), files.to_vec());
        f.index.search_for("main", "", &files, Filter::default()).unwrap();
        assert_ne!(f.index.example_progress(&files), vec![None], "nothing was read from the file");
        let now = std::time::Instant::now();
        f.index.let_lapsed_attachments_go(now);
        assert_ne!(f.index.example_progress(&files), vec![None], "a grant still running was ended");
        f.index.let_lapsed_attachments_go(now + crate::access::GRANT_FOR + std::time::Duration::from_secs(1));
        assert_eq!(f.index.example_progress(&files), vec![None], "what was read from it outlived its grant");
        assert!(f.index.search_for("main", "", &files, Filter::default()).is_err(), "searched with a lapsed grant");
    }

    #[test]
    fn files_lost_to_a_full_disk_are_not_marked_indexed() {
        let f = Fixture::with_embedder("full-disk", Arc::new(crate::embed::testing::Wordy));
        f.index.limit_database_growth(Some(8));
        f.index.set(&f.photos, true).unwrap();
        std::thread::sleep(Duration::from_millis(2000));
        let (files, embeddings) = (f.count("files"), f.count("embeddings"));
        eprintln!("while full: files {files}, embeddings {embeddings}");
        assert_eq!(files, embeddings, "every file recorded has its vector");
        assert!(!lock(&f.index.shared.store).unfinished_jobs().unwrap().is_empty(), "the job is left to run again");

        let Fixture { data, photos, index, _root } = f;
        drop(index);
        let f = Fixture { index: Index::open(&data, Arc::new(crate::embed::testing::Wordy)).unwrap(), data, photos, _root };
        f.settle();
        assert_eq!(f.count("files"), 4);
        assert_eq!(f.count("embeddings"), 4);
        assert_eq!(f.index.status(&f.photos), IndexStatus::Indexed);
    }

    #[test]
    fn exclusions_survive_restart() {
        let f = Fixture::new("exclusion-persists");
        let sub = f.photos.join("sub");
        f.index.exclude_many(std::slice::from_ref(&sub)).unwrap();

        let reopened = Index::open(&f.data, embedder()).unwrap();
        assert_eq!(reopened.status(&sub), IndexStatus::Excluded);
        assert_eq!(reopened.excluded_paths(), vec![sub]);
    }

    #[test]
    fn resumes_interrupted_indexing() {
        let (root, photos) = make_photos("resume");
        let data = root.join("data");
        {
            let mut store = Store::open(&data).unwrap();
            store.save_rules(&BTreeSet::from([photos.clone()])).unwrap();
            store.add_job(&photos).unwrap();
        }
        let index = Index::open(&data, embedder()).unwrap();
        let f = Fixture {
            data,
            photos,
            index,
            _root: root,
        };
        f.settle();
        assert_eq!(f.count("files"), 4);
    }

    #[test]
    fn a_file_that_failed_is_not_shown_or_counted_as_indexed() {
        let f = Fixture::with_embedder("failed-status", Arc::new(crate::embed::testing::AllButBroken));
        fs::write(f.photos.join("broken.jpg"), "x").unwrap();
        f.index.set(&f.photos, true).unwrap();
        f.settle();
        wait_until("the failure is recorded", || f.index.failure(&f.photos.join("broken.jpg")).is_some());
        assert_eq!(f.index.status(&f.photos.join("broken.jpg")), IndexStatus::Failed);
        assert_eq!(f.index.status(&f.photos.join("a.jpg")), IndexStatus::Indexed);
        let listed = FolderStates(Children::of(&f.index, &f.photos));
        assert_eq!(listed.state(&f.photos.join("broken.jpg"), Some(true)).status, IndexStatus::Failed);
        assert_eq!(listed.state(&f.photos.join("a.jpg"), Some(true)).status, IndexStatus::Indexed);
        let stats = f.index.stats();
        assert_eq!(stats.failed, 1);
        assert_eq!(stats.files, f.count("files") as u64 - 1);
    }

    fn wait_until(what: &str, condition: impl Fn() -> bool) {
        let started = Instant::now();
        while !condition() {
            assert!(
                started.elapsed() < Duration::from_secs(20),
                "{what}: it didn't come about"
            );
            thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn forgets_deleted_root_on_start() {
        let f = Fixture::new("check-root-gone");
        f.index.set(&f.photos, true).unwrap();
        f.settle();
        let Fixture {
            data,
            photos,
            index,
            _root,
        } = f;
        drop(index);
        fs::remove_dir_all(&photos).unwrap();

        let index = Index::open(&data, embedder()).unwrap();
        index.check_for_changes();
        let f = Fixture {
            data,
            photos,
            index,
            _root,
        };
        wait_until("the check", || f.count("files") == 0);
        assert_eq!(f.count("embeddings"), 0);
        assert_eq!(f.count("free_slots"), 4);
    }

    #[cfg(windows)]
    fn set_cloud_only(path: &Path, cloud: bool) {
        use windows::{
            Win32::Storage::FileSystem::{FILE_ATTRIBUTE_NORMAL, FILE_ATTRIBUTE_OFFLINE, SetFileAttributesW},
            core::HSTRING,
        };
        let attributes = if cloud {
            FILE_ATTRIBUTE_OFFLINE
        } else {
            FILE_ATTRIBUTE_NORMAL
        };
        unsafe { SetFileAttributesW(&HSTRING::from(path), attributes) }.unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn leaves_cloud_only_files_unread_and_marks_them() {
        let f = Fixture::new("cloud-only");
        let sub = f.photos.join("sub");
        let (a, b, c) = (f.photos.join("a.jpg"), f.photos.join("b.png"), sub.join("c.jpg"));
        set_cloud_only(&a, true);
        set_cloud_only(&c, true);
        f.index.set(&f.photos, true).unwrap();
        f.settle();

        assert_eq!(f.count("files"), 2);
        assert_eq!(f.count("embeddings"), 2);
        assert_eq!(f.count("cloud_files"), 2);
        assert_eq!(f.index.status(&a), IndexStatus::CloudOnly);
        assert_eq!(f.index.status(&b), IndexStatus::Indexed);
        assert_eq!(f.index.status(&sub), IndexStatus::CloudOnly);
        assert_eq!(f.index.status(&f.photos), IndexStatus::PartlyCloudOnly);
        assert!(f.index.state(&f.photos).removable);
        let listed = f.index.folder_states(&f.photos);
        assert_eq!(listed.state(&a, Some(true)).status, IndexStatus::CloudOnly);
        assert_eq!(listed.state(&b, Some(true)).status, IndexStatus::Indexed);
        assert_eq!(listed.state(&sub, Some(false)).status, IndexStatus::CloudOnly);

        set_cloud_only(&a, false);
        f.index.check_for_changes();
        wait_until("a.jpg is read once downloaded", || {
            f.index.status(&a) == IndexStatus::Indexed && f.count("files") == 3
        });
        assert_eq!(f.count("cloud_files"), 1);

        set_cloud_only(&b, true);
        f.index.chores().check_later([b.clone()]);
        wait_until("b.png is forgotten once freed up", || {
            f.index.status(&b) == IndexStatus::CloudOnly && f.count("files") == 2
        });

        set_cloud_only(&c, false);
        f.index.chores().check_later([c.clone()]);
        wait_until("c.jpg is read once downloaded", || {
            f.index.status(&sub) == IndexStatus::Indexed
        });
        assert_eq!(f.index.status(&f.photos), IndexStatus::PartlyCloudOnly);

        f.index.set(&f.photos, false).unwrap();
        f.settle();
        assert_eq!(f.count("cloud_files"), 0);
        assert_eq!(f.index.status(&b), IndexStatus::NotIndexed);
    }
}
