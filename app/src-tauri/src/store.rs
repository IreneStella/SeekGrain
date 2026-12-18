//! Vectors are written and synced before the transaction that refers to them commits, so a crash can leave
//! unreferenced vectors at the end of the file but never a row pointing at a missing one. Opening trims the leftovers.

use std::{
    collections::{BTreeSet, HashMap, HashSet},
    fmt, fs, io,
    path::{Component, MAIN_SEPARATOR, Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicI64, AtomicU64, Ordering},
    },
};

use rusqlite::{Connection, OptionalExtension, Transaction, params, params_from_iter, types::Value};

use crate::{
    browse::{Categories, Category},
    embed::{self, PageTexts},
    relevance::{self, Ranked},
    vectors::{DIMS, Located, Record, VectorFile, similarity, to_floats},
    words,
};

#[path = "store_switch.rs"]
mod store_switch;
use store_switch::stored_pair;
const CONFIG_ID: u32 = 2;
const SHALLOW_ID: i64 = -(CONFIG_ID as i64);

const MIGRATIONS: &[&str] = &[SCHEMA, FAILURES];

const FAILURES: &str = "
CREATE TABLE failures (
    file_id INTEGER PRIMARY KEY REFERENCES files(id) ON DELETE CASCADE,
    reason  TEXT NOT NULL
);
";

const WORDS_ID: u32 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Redo {
    /// Every vector is dropped (another model, other dimensions or another number type: never mixed).
    AllVectors,
    /// Files of these kinds are embedded again; their old vectors stay searchable until replaced (same
    /// model and dimensions, only cut or sampled differently).
    Vectors(&'static [Category]),
    /// The words of files of these kinds are read again.
    Words(&'static [Category]),
}

struct Part {
    name: &'static str,
    now: String,
    legacy_value: String,
    redo: Redo,
}

#[cfg(test)]
fn identity() -> Vec<Part> { identity_for(&Default::default()) }

fn identity_for(pair:&embed::profiles::Pair) -> Vec<Part> {
    let content = embed::content_identity();
    let same = |name, now: String, redo| Part {
        name,
        legacy_value: now.clone(),
        now,
        redo,
    };
    vec![
        same("vectors", format!("configuration {CONFIG_ID}; {DIMS} dimensions; f16"), Redo::AllVectors),
        same("model", pair.identity(), Redo::AllVectors),
        same("text", content.text, Redo::Vectors(&[Category::Document])),
        same("code", content.code, Redo::Vectors(&[Category::Code])),
        same("sound", content.sound, Redo::Vectors(&[Category::Audio, Category::Video])),
        Part {
            name: "video",
            now: content.video,
            legacy_value: content.legacy_video.to_owned(),
            redo: Redo::Vectors(&[Category::Video]),
        },
        same("ocr", content.ocr, Redo::Words(&[Category::Image, Category::Document])),
        same("words", format!("reading {WORDS_ID}"), Redo::Words(&[Category::Image, Category::Document, Category::Code])),
    ]
}

fn reconcile_identity(conn: &mut Connection, parts: &[Part]) -> Result<Vec<&'static str>> {
    let tx = conn.transaction()?;
    let has_files: bool = tx.query_row("SELECT EXISTS (SELECT 1 FROM files)", [], |r| r.get(0))?;
    let mut changed = Vec::new();
    let mut drop_vectors = false;
    for part in parts {
        let key = format!("identity:{}", part.name);
        let stored: Option<String> = tx
            .query_row("SELECT value FROM meta WHERE key = ?1", [&key], |r| r.get(0))
            .optional()?;
        let was = stored.unwrap_or_else(|| part.legacy_value.clone());
        if has_files && was != part.now {
            changed.push(part.name);
            match part.redo {
                Redo::AllVectors => drop_vectors = true,
                Redo::Vectors(kinds) => {
                    for kind in kinds {
                        tx.execute(
                            "UPDATE files SET embedded_with = 0 WHERE category = ?1 AND embedded_with != 0",
                            [category_code(*kind)],
                        )?;
                    }
                }
                Redo::Words(kinds) => {
                    for kind in kinds {
                        tx.execute("UPDATE files SET read_with = 0 WHERE category = ?1", [category_code(*kind)])?;
                    }
                }
            }
        }
        tx.execute(
            "INSERT INTO meta (key, value) VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            params![key, part.now],
        )?;
    }
    if drop_vectors {
        tx.execute("DELETE FROM embeddings WHERE config_id = ?1", [CONFIG_ID])?;
        tx.execute("DELETE FROM free_slots WHERE config_id = ?1", [CONFIG_ID])?;
        tx.execute("UPDATE files SET embedded_with = 0", [])?;
    }
    tx.commit()?;
    Ok(changed)
}

const SCHEMA: &str = "
CREATE TABLE dirs (
    id        INTEGER PRIMARY KEY,
    parent_id INTEGER NOT NULL REFERENCES dirs(id) ON DELETE CASCADE,
    name      TEXT NOT NULL,
    UNIQUE (parent_id, name)
);
-- Drives and `/` hang off this folder, which stands for the top level.
INSERT INTO dirs (id, parent_id, name) VALUES (0, 0, '');

CREATE TABLE files (
    id            INTEGER PRIMARY KEY,
    dir_id        INTEGER NOT NULL REFERENCES dirs(id) ON DELETE CASCADE,
    name          TEXT NOT NULL,
    category      INTEGER NOT NULL,  -- see `category_code`
    modified_ms   INTEGER NOT NULL,  -- Unix time in milliseconds
    size          INTEGER NOT NULL,  -- bytes
    embedded_with INTEGER NOT NULL DEFAULT 0,
    read_with     INTEGER NOT NULL DEFAULT 0,
    UNIQUE (dir_id, name)
);
CREATE INDEX files_by_category_and_date ON files (category, modified_ms);

CREATE TABLE embedding_configs (
    id    INTEGER PRIMARY KEY,
    model TEXT NOT NULL,
    dims  INTEGER NOT NULL,
    dtype TEXT NOT NULL
);

-- A file can have several vectors (a video's frames, a document's pages), hence a table of its own.
CREATE TABLE embeddings (
    config_id INTEGER NOT NULL REFERENCES embedding_configs(id),
    slot      INTEGER NOT NULL,
    file_id   INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE,
    locator   INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (config_id, slot)
) WITHOUT ROWID;
CREATE INDEX embeddings_by_file ON embeddings (file_id);

-- Slots in the vector file that nothing refers to any more, to be reused before the file grows.
CREATE TABLE free_slots (
    config_id INTEGER NOT NULL,
    slot      INTEGER NOT NULL,
    PRIMARY KEY (config_id, slot)
) WITHOUT ROWID;
CREATE TRIGGER embeddings_free_slot AFTER DELETE ON embeddings
BEGIN
    INSERT INTO free_slots (config_id, slot) VALUES (old.config_id, old.slot);
END;

CREATE TABLE rules (path TEXT PRIMARY KEY) WITHOUT ROWID;
CREATE TABLE exclusions (path TEXT PRIMARY KEY) WITHOUT ROWID;

-- Indexing that was asked for and hasn't finished, so it can carry on after a restart.
CREATE TABLE jobs (id INTEGER PRIMARY KEY, path TEXT NOT NULL);

CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL) WITHOUT ROWID;

CREATE TABLE file_count (n INTEGER NOT NULL);
INSERT INTO file_count (n) VALUES (0);
CREATE TRIGGER files_counted_in AFTER INSERT ON files BEGIN UPDATE file_count SET n = n + 1; END;
CREATE TRIGGER files_counted_out AFTER DELETE ON files BEGIN UPDATE file_count SET n = n - 1; END;

CREATE VIRTUAL TABLE picture_words USING fts5(folded, text UNINDEXED, tokenize = 'trigram remove_diacritics 1');
CREATE VIRTUAL TABLE document_words USING fts5(folded, content = '', contentless_delete = 1, tokenize = 'trigram remove_diacritics 1');
CREATE TRIGGER files_words_out AFTER DELETE ON files BEGIN
    DELETE FROM picture_words WHERE rowid = old.id;
    DELETE FROM document_words WHERE rowid = old.id;
END;

CREATE TABLE page_texts (
    file_id INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE,
    page    INTEGER NOT NULL,
    text    TEXT NOT NULL,
    PRIMARY KEY (file_id, page)
) WITHOUT ROWID;

CREATE VIRTUAL TABLE file_names USING fts5(folded, content = '', contentless_delete = 1, tokenize = 'trigram remove_diacritics 1');
CREATE TRIGGER file_names_added AFTER INSERT ON files BEGIN
    INSERT INTO file_names (rowid, folded) VALUES (new.id, mesa_fold(new.name));
END;
CREATE TRIGGER file_names_gone AFTER DELETE ON files BEGIN
    DELETE FROM file_names WHERE rowid = old.id;
END;
CREATE TRIGGER file_names_renamed AFTER UPDATE OF name ON files BEGIN
    DELETE FROM file_names WHERE rowid = old.id;
    INSERT INTO file_names (rowid, folded) VALUES (new.id, mesa_fold(new.name));
END;

CREATE TABLE cloud_files (
    dir_id   INTEGER NOT NULL REFERENCES dirs(id) ON DELETE CASCADE,
    name     TEXT NOT NULL,
    category INTEGER NOT NULL,
    PRIMARY KEY (dir_id, name)
) WITHOUT ROWID;
";

#[derive(Debug)]
pub enum Error {
    Db(rusqlite::Error),
    Io(io::Error),
    Newer { version: i64, known: usize },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Db(e) => write!(f, "database error: {e}"),
            Error::Io(e) => write!(f, "{e}"),
            Error::Newer { version, known } => write!(
                f,
                "the index database was made by a newer version of SeekGrain (database version {version}; this version reads up to {known})"
            ),
        }
    }
}

impl Error {
    pub fn is_storage_full(&self) -> bool {
        match self {
            Error::Db(rusqlite::Error::SqliteFailure(failure, _)) => failure.code == rusqlite::ErrorCode::DiskFull,
            Error::Io(e) => matches!(e.raw_os_error(), Some(39 | 112)) || e.kind() == io::ErrorKind::StorageFull,
            Error::Db(_) | Error::Newer { .. } => false,
        }
    }

    pub fn newer_version(&self) -> Option<i64> {
        match self {
            Error::Newer { version, .. } => Some(*version),
            _ => None,
        }
    }
}

impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        Error::Db(e)
    }
}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Error::Io(e)
    }
}

impl From<Error> for String {
    fn from(e: Error) -> Self {
        e.to_string()
    }
}

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Clone)]
pub struct ScannedFile {
    pub name: String,
    pub category: Category,
    pub modified_ms: i64,
    pub size: u64,
    pub vectors: Vec<Located>,
    pub words: Option<String>,
    pub pages: PageTexts,
    pub words_only: bool,
    pub depth: Depth,
    /// SeekGrain: why the file couldn't be read or embedded, to show the user. `None` when it was.
    pub failure: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Depth {
    #[default]
    Full,
    Shallow,
    Deepened,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Filter {
    pub category: Option<Category>,
    pub from_ms: Option<i64>,
    pub to_ms: Option<i64>,
    pub code: CodeFilter,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CodeFilter {
    pub language: Option<&'static str>,
    pub project: Option<i64>,
    pub tests: bool,
}

impl CodeFilter {
    pub const NONE: Self = Self {
        language: None,
        project: None,
        tests: false,
    };

    fn is_none(&self) -> bool {
        *self == Self::NONE
    }
}

const TEST_NAMES: &[&str] = &[
    "test_*",
    "*_test.*",
    "*.test.*",
    "*.spec.*",
    "*_spec.*",
    "*Test.*",
    "*Tests.*",
    "conftest.py",
];
const TEST_FOLDERS: &[&str] = &["tests", "test", "__tests__", "spec", "specs", "testing"];

#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub file: i64,
    pub path: PathBuf,
    pub folder: String,
    pub category: Category,
    pub modified_ms: i64,
    pub size: u64,
    pub score: f32,
    pub why: Why,
    pub copies: Vec<PathBuf>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Why {
    pub reason: Option<crate::relevance::Reason>,
    pub by_words: Option<WordsMatch>,
    pub at: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum WordsMatch {
    Words,
    Phrase,
    Name,
}

pub struct ScannedDir {
    pub path: PathBuf,
    pub files: Vec<ScannedFile>,
    pub cloud: Vec<(String, Category)>,
    pub complete: bool,
    pub subfolders: Option<Vec<String>>,
}

impl ScannedDir {
    pub fn cloud_part(&self) -> Option<ScannedDir> {
        (!self.cloud.is_empty()).then(|| ScannedDir {
            path: self.path.clone(),
            files: Vec::new(),
            cloud: self.cloud.clone(),
            complete: false,
            subfolders: None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloudOnly {
    Not,
    Partly,
    Wholly,
}

const CLOUD_CACHED: usize = 256;

#[derive(Default)]
struct CloudCache {
    any: Option<bool>,
    folders: HashMap<PathBuf, HashMap<String, CloudOnly>>,
    paths: HashMap<PathBuf, CloudOnly>,
}

pub struct Store {
    conn: Connection,
    vectors: VectorFile,
    counts: Arc<Counts>,
    reading_pictures: Box<dyn Fn() -> bool + Send>,
    cloud: CloudCache,
}

#[derive(Default)]
pub struct Counts {
    pub files: AtomicI64,
    pub bytes: AtomicU64,
}

impl Counts {
    pub fn files(&self) -> u64 {
        self.files.load(Ordering::SeqCst).max(0) as u64
    }

    pub fn bytes(&self) -> u64 {
        self.bytes.load(Ordering::SeqCst)
    }
}

impl Store {
    pub fn open(dir: &Path) -> Result<Self> {
        fs::create_dir_all(dir)?;
        adopt_mesa_database(dir)?;
        let fresh = !dir.join(DB_FILE).try_exists()?;
        let mut conn = open_db(dir)?;
        if fresh && crate::startup::high_precision_portable(dir) {
            // Only the initial choice is supplied. Activation still uses the
            // mandatory hash checks, license gate and normal folder grants.
            store_switch::initialize_high_precision(&mut conn)?;
        }
        remove_other_vector_files(dir);
        let pair = stored_pair(&conn)?;
        let changed = reconcile_identity(&mut conn, &identity_for(&pair))?;
        if !changed.is_empty() {
            eprintln!(
                "SeekGrain: the index was made with another {}, so what depends on it is indexed again",
                changed.join(", ")
            );
        }
        let mut vectors = VectorFile::open(&vectors_path(dir), CONFIG_ID)?;
        let expected = extent(&conn)?;
        if expected > vectors.next_slot() {
            eprintln!(
                "SeekGrain: the vector file has {} vectors and the index refers to {expected}, so the vectors are lost and will be made again",
                vectors.next_slot()
            );
            conn.execute("DELETE FROM embeddings WHERE config_id = ?1", [CONFIG_ID])?;
            conn.execute("DELETE FROM free_slots WHERE config_id = ?1", [CONFIG_ID])?;
            conn.execute("UPDATE files SET embedded_with = 0", [])?;
            vectors.truncate_to(0)?;
        } else {
            vectors.truncate_to(expected)?;
            heal_free_slots(&conn)?;
        }
        // Seed once, then avoid a full files scan per batch. Only the pending count and
        // completed row IDs live on this connection. Rollback also undoes these changes.
        conn.execute_batch(&format!(
            "CREATE TEMP TABLE refine_pending (n INTEGER NOT NULL);
             INSERT INTO refine_pending SELECT COUNT(*) FROM main.files WHERE embedded_with = {SHALLOW_ID};
             CREATE TEMP TABLE refined (id INTEGER PRIMARY KEY);
             CREATE TEMP TRIGGER refine_insert AFTER INSERT ON main.files WHEN new.embedded_with = {SHALLOW_ID}
             BEGIN UPDATE refine_pending SET n = n + 1; END;
             CREATE TEMP TRIGGER refine_update AFTER UPDATE OF embedded_with ON main.files
             BEGIN
                 UPDATE refine_pending SET n = n + (new.embedded_with = {SHALLOW_ID}) - (old.embedded_with = {SHALLOW_ID})
                   WHERE old.embedded_with != new.embedded_with;
                 DELETE FROM refined WHERE id = old.id;
                 INSERT INTO refined SELECT new.id
                   WHERE old.embedded_with = {SHALLOW_ID} AND new.embedded_with = {CONFIG_ID};
             END;
             CREATE TEMP TRIGGER refine_delete AFTER DELETE ON main.files
             BEGIN
                 UPDATE refine_pending SET n = n - 1 WHERE old.embedded_with = {SHALLOW_ID};
                 DELETE FROM refined WHERE id = old.id;
             END;"
        ))?;
        let mut store = Self {
            conn,
            vectors,
            counts: Arc::default(),
            reading_pictures: Box::new(|| true),
            cloud: CloudCache::default(),
        };
        store.finish_model_cleanup()?;
        store.publish_counts();
        Ok(store)
    }

    pub fn load_rules(&self) -> Result<BTreeSet<PathBuf>> {
        let mut statement = self.conn.prepare("SELECT path FROM rules")?;
        let rows = statement.query_map([], |r| Ok(PathBuf::from(r.get::<_, String>(0)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    #[cfg(test)]
    pub fn limit_growth(&self, pages: Option<i64>) -> Result<i64> {
        let now: i64 = self.conn.query_row("PRAGMA page_count", [], |r| r.get(0))?;
        let most = pages.map_or(1_073_741_823, |pages| now + pages);
        self.conn.query_row(&format!("PRAGMA max_page_count = {most}"), [], |_| Ok(()))?;
        Ok(now)
    }

    #[cfg(test)]
    pub fn soundness(&self) -> Result<(String, i64, i64, i64)> {
        let check: String = self.conn.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
        let count = |table: &str| -> Result<i64> {
            Ok(self.conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))?)
        };
        Ok((check, count("files")?, count("page_texts")?, count("embeddings")?))
    }

    #[cfg(test)]
    pub fn save_rules(&mut self, rules: &BTreeSet<PathBuf>) -> Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM rules", [])?;
        {
            let mut insert = tx.prepare("INSERT INTO rules (path) VALUES (?1)")?;
            for path in rules {
                insert.execute(params![path.to_string_lossy()])?;
            }
        }
        Ok(tx.commit()?)
    }

    pub fn save_rules_diff<'a>(
        &mut self,
        gone: impl Iterator<Item = &'a PathBuf>,
        new: impl Iterator<Item = &'a PathBuf>,
    ) -> Result<()> {
        save_changes(
            &mut self.conn,
            "rules",
            "INSERT INTO rules (path) VALUES (?1)",
            gone,
            new,
        )
    }

    pub fn save_exclusions_changes(&mut self, before: &BTreeSet<PathBuf>, after: &BTreeSet<PathBuf>) -> Result<()> {
        save_changes(
            &mut self.conn,
            "exclusions",
            "INSERT INTO exclusions (path) VALUES (?1)",
            before.difference(after),
            after.difference(before),
        )
    }

    pub fn load_exclusions(&self) -> Result<BTreeSet<PathBuf>> {
        let mut statement = self.conn.prepare("SELECT path FROM exclusions")?;
        let rows = statement.query_map([], |r| Ok(PathBuf::from(r.get::<_, String>(0)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn is_paused(&self) -> Result<bool> {
        let paused: Option<String> = self
            .conn
            .query_row("SELECT value FROM meta WHERE key = 'paused'", [], |r| r.get(0))
            .optional()?;
        Ok(paused.is_some())
    }

    pub fn set_paused(&self, paused: bool) -> Result<()> {
        if paused {
            self.conn
                .execute("INSERT OR REPLACE INTO meta (key, value) VALUES ('paused', '1')", [])?;
        } else {
            self.conn.execute("DELETE FROM meta WHERE key = 'paused'", [])?;
        }
        Ok(())
    }

    pub fn indexed_types(&self) -> Result<Option<Categories>> {
        let kept: Option<String> = self
            .conn
            .query_row("SELECT value FROM meta WHERE key = 'indexed_types'", [], |r| r.get(0))
            .optional()?;
        Ok(kept.and_then(|bits| bits.parse().ok()).map(Categories::from_bits))
    }

    pub fn set_indexed_types(&self, types: Categories) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO meta (key, value) VALUES ('indexed_types', ?1)",
            [types.bits().to_string()],
        )?;
        Ok(())
    }

    pub fn add_job(&self, path: &Path) -> Result<i64> {
        self.conn
            .execute("INSERT INTO jobs (path) VALUES (?1)", [path.to_string_lossy()])?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn add_jobs(&self, paths: &[PathBuf]) -> Result<Vec<i64>> {
        let tx = self.conn.unchecked_transaction()?;
        let mut ids = Vec::with_capacity(paths.len());
        {
            let mut insert = tx.prepare_cached("INSERT INTO jobs (path) VALUES (?1)")?;
            for path in paths {
                insert.execute([path.to_string_lossy()])?;
                ids.push(tx.last_insert_rowid());
            }
        }
        tx.commit()?;
        Ok(ids)
    }

    pub fn finish_job(&self, id: i64) -> Result<()> {
        self.conn.execute("DELETE FROM jobs WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn finish_jobs(&self, ids: &[i64]) -> Result<()> {
        if ids.is_empty() {
            return Ok(());
        }
        let tx = self.conn.unchecked_transaction()?;
        {
            let mut delete = tx.prepare_cached("DELETE FROM jobs WHERE id = ?1")?;
            for id in ids {
                delete.execute([id])?;
            }
        }
        Ok(tx.commit()?)
    }

    pub fn unfinished_jobs(&self) -> Result<Vec<(i64, PathBuf)>> {
        let mut statement = self.conn.prepare("SELECT id, path FROM jobs ORDER BY id")?;
        let rows = statement.query_map([], |r| Ok((r.get(0)?, PathBuf::from(r.get::<_, String>(1)?))))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn write_scans(&mut self, scans: &[ScannedDir], wanted: &dyn Fn(&Path) -> bool) -> Result<()> {
        let result = self.write_scans_inner(scans, wanted);
        self.cloud = CloudCache::default();
        if result.is_err()
            && let Ok(slots) = extent(&self.conn)
        {
            let _ = self.vectors.truncate_to(slots);
        }
        self.publish_counts();
        result
    }

    pub fn read_pictures_if(&mut self, reading: impl Fn() -> bool + Send + 'static) {
        self.reading_pictures = Box::new(reading);
    }

    pub fn counts(&self) -> Arc<Counts> {
        Arc::clone(&self.counts)
    }

    fn publish_counts(&mut self) {
        let Ok(files) = self
            .conn
            .query_row("SELECT n FROM file_count", [], |r| r.get::<_, i64>(0))
        else {
            return;
        };
        self.counts.files.store(files, Ordering::SeqCst);
        if let Ok(bytes) = self.live_bytes() {
            self.counts.bytes.store(bytes, Ordering::SeqCst);
        }
    }

    fn write_scans_inner(&mut self, scans: &[ScannedDir], wanted: &dyn Fn(&Path) -> bool) -> Result<()> {
        let reading = (self.reading_pictures)();
        let tx = self.conn.transaction()?;
        let mut next_slot = self.vectors.next_slot();
        let mut reused_up_to = None;
        tx.execute("DELETE FROM temp.freed_now", [])?;
        let mut writes: Vec<(u64, Record)> = Vec::new();

        for scan in scans {
            let mut dir_id = find_dir(&tx, &scan.path)?;
            let existing = match dir_id {
                Some(id) => existing_of(&tx, id, scan)?,
                None => HashMap::new(),
            };
            let mut seen = HashSet::with_capacity(scan.files.len());

            for file in &scan.files {
                seen.insert(file.name.as_str());
                let old = existing.get(&file.name);
                let deepening = file.depth == Depth::Deepened;
                // A late reply must never create a file or append to an already completed one.
                if deepening && !old.is_some_and(|old| old.embedded_with == SHALLOW_ID) {
                    continue;
                }
                if !deepening && old.is_some_and(|old| is_current(old, file, reading)) {
                    continue;
                }
                if !wanted(&scan.path.join(&file.name)) {
                    continue;
                }
                if file.words_only {
                    match old {
                        Some(old) if vectors_current(old, file) => {
                            write_words(&tx, old.id, file.category, &file.name, file.words.as_deref(), reading)?;
                            write_page_texts(&tx, old.id, &file.pages)?;
                            if deepening {
                                tx.prepare_cached("UPDATE files SET embedded_with = ?2 WHERE id = ?1")?
                                    .execute(params![old.id, CONFIG_ID])?;
                            }
                        }
                        Some(old) if deepening => {
                            tx.prepare_cached("UPDATE files SET embedded_with = 0 WHERE id = ?1")?
                                .execute([old.id])?;
                        }
                        _ => {}
                    }
                    continue;
                }
                let dir = match dir_id {
                    Some(id) => id,
                    None => *dir_id.insert(ensure_dir(&tx, &scan.path)?),
                };
                let file_id = upsert_file(&tx, dir, file)?;
                let keeps_vectors = deepening && old.is_some_and(|old| vectors_current(old, file));
                if old.is_some() && !keeps_vectors {
                    tx.prepare_cached("DELETE FROM embeddings WHERE config_id = ?1 AND file_id = ?2")?
                        .execute(params![CONFIG_ID, file_id])?;
                }
                for vector in &file.vectors {
                    let slot = take_slot(&tx, &mut next_slot, &mut reused_up_to)?;
                    tx.prepare_cached(
                        "INSERT INTO embeddings (config_id, slot, file_id, locator) VALUES (?1, ?2, ?3, ?4)",
                    )?
                    .execute(params![CONFIG_ID, slot as i64, file_id, vector.locator as i64])?;
                    writes.push((slot, vector.record));
                }
                let read_now = reading && file.depth != Depth::Shallow;
                write_words(&tx, file_id, file.category, &file.name, file.words.as_deref(), read_now)?;
                write_page_texts(&tx, file_id, &file.pages)?;
                write_failure(&tx, file_id, file.failure.as_deref())?;
            }

            if scan.complete {
                for (name, old) in &existing {
                    if !seen.contains(name.as_str()) {
                        tx.prepare_cached("DELETE FROM files WHERE id = ?1")?
                            .execute([old.id])?;
                    }
                }
                if let (Some(dir), Some(present)) = (dir_id, &scan.subfolders) {
                    forget_missing_folders(&tx, dir, present)?;
                }
            }
            write_cloud(&tx, &mut dir_id, scan, wanted)?;
        }

        if !writes.is_empty() {
            self.vectors.write(&mut writes)?;
            self.vectors.sync()?;
        }
        Ok(tx.commit()?)
    }

    pub fn recover_lost_vectors(&self) -> Result<bool> {
        let lost: bool = self.conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM files) AND NOT EXISTS (SELECT 1 FROM embeddings WHERE config_id = ?1)",
            [CONFIG_ID],
            |r| r.get(0),
        )?;
        if lost {
            self.conn.execute("UPDATE files SET embedded_with = 0", [])?;
        }
        Ok(lost)
    }

    pub fn files_under_each(&self, roots: &[PathBuf]) -> Result<Vec<u64>> {
        let mut folders = Folders::default();
        roots
            .iter()
            .map(|root| match folders.find_child(&self.conn, root)? {
                Some(dir) => self.files_in_tree(dir),
                None => {
                    let (Some(parent), Some(name)) = (root.parent(), root.file_name()) else {
                        return Ok(0);
                    };
                    let Some(dir) = folders.find(&self.conn, parent)? else {
                        return Ok(0);
                    };
                    self.files_named(dir, &name.to_string_lossy())
                }
            })
            .collect()
    }

    fn files_in_tree(&self, dir: i64) -> Result<u64> {
        Ok(self
            .conn
            .prepare_cached(
                "WITH RECURSIVE tree(id) AS (
                 SELECT ?1 UNION ALL SELECT d.id FROM dirs d JOIN tree t ON d.parent_id = t.id WHERE d.id != 0
             )
             SELECT COUNT(*) FROM files WHERE embedded_with IN (?2, ?3) AND dir_id IN (SELECT id FROM tree)",
            )?
            .query_row(params![dir, CONFIG_ID, SHALLOW_ID], |r| r.get::<_, i64>(0))? as u64)
    }

    fn files_named(&self, dir: i64, name: &str) -> Result<u64> {
        Ok(self
            .conn
            .prepare_cached("SELECT COUNT(*) FROM files WHERE dir_id = ?1 AND name = ?2 AND embedded_with IN (?3, ?4)")?
            .query_row(params![dir, name, CONFIG_ID, SHALLOW_ID], |r| r.get::<_, i64>(0))? as u64)
    }

    pub fn shallow_files(&self, most: usize) -> Result<Vec<(PathBuf, Category)>> {
        let mut statement = self
            .conn
            .prepare_cached("SELECT dir_id, name, category FROM files WHERE embedded_with = ?1 LIMIT ?2")?;
        let rows: Vec<(i64, String, i64)> = statement
            .query_map(params![SHALLOW_ID, most as i64], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })?
            .collect::<rusqlite::Result<_>>()?;
        let mut folders: HashMap<i64, PathBuf> = HashMap::new();
        let mut found = Vec::with_capacity(rows.len());
        for (dir, name, code) in rows {
            let Some(category) = category_from_code(code) else {
                continue;
            };
            if !folders.contains_key(&dir) {
                folders.insert(dir, dir_path(&self.conn, dir)?);
            }
            found.push((folders[&dir].join(name), category));
        }
        Ok(found)
    }

    pub fn settle_shallow(&mut self, paths: &[PathBuf]) -> Result<()> {
        let tx = self.conn.transaction()?;
        for path in paths {
            let (Some(folder), Some(name)) = (path.parent(), path.file_name()) else {
                continue;
            };
            let Some(dir) = find_dir(&tx, folder)? else { continue };
            tx.prepare_cached(
                "UPDATE files SET embedded_with = ?3 WHERE dir_id = ?1 AND name = ?2 AND embedded_with = ?4",
            )?
            .execute(params![dir, name.to_string_lossy(), CONFIG_ID, SHALLOW_ID])?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn refinement_counts(&self) -> Result<(u64, u64)> {
        let left = self.shallow_count()?;
        if left == 0 {
            self.conn.prepare_cached("DELETE FROM temp.refined")?.execute([])?;
            return Ok((0, 0));
        }
        let done = self.conn.query_row("SELECT COUNT(*) FROM temp.refined", [], |row| row.get::<_, i64>(0))? as u64;
        Ok((left, left + done))
    }

    pub fn shallow_count(&self) -> Result<u64> {
        Ok(self
            .conn
            .prepare_cached("SELECT n FROM temp.refine_pending")?
            .query_row([], |r| r.get::<_, i64>(0))? as u64)
    }

    pub fn cloud_in(&mut self, folder: &Path) -> Result<HashMap<String, CloudOnly>> {
        if !self.any_cloud()? {
            return Ok(HashMap::new());
        }
        if let Some(found) = self.cloud.folders.get(folder) {
            return Ok(found.clone());
        }
        let found = match find_dir(&self.conn, folder)? {
            Some(dir) => cloud_children(&self.conn, dir)?,
            None => HashMap::new(),
        };
        if self.cloud.folders.len() >= CLOUD_CACHED {
            self.cloud.folders.clear();
        }
        self.cloud.folders.insert(folder.to_owned(), found.clone());
        Ok(found)
    }

    pub fn cloud_of(&mut self, path: &Path) -> Result<CloudOnly> {
        if !self.any_cloud()? {
            return Ok(CloudOnly::Not);
        }
        if let Some(&found) = self.cloud.paths.get(path) {
            return Ok(found);
        }
        let found = cloud_of(&self.conn, path)?;
        if self.cloud.paths.len() >= CLOUD_CACHED {
            self.cloud.paths.clear();
        }
        self.cloud.paths.insert(path.to_owned(), found);
        Ok(found)
    }

    pub fn files_below(&self, path: &Path) -> Result<bool> {
        match find_dir(&self.conn, path)? {
            Some(dir) => has_files_below(&self.conn, dir),
            None => Ok(false),
        }
    }

    fn any_cloud(&mut self) -> Result<bool> {
        if let Some(any) = self.cloud.any {
            return Ok(any);
        }
        let any = self
            .conn
            .query_row("SELECT EXISTS (SELECT 1 FROM cloud_files)", [], |r| r.get(0))?;
        self.cloud.any = Some(any);
        Ok(any)
    }

    pub fn has_stale_files(&self) -> Result<bool> {
        let reading = (self.reading_pictures)();
        let pictures = if reading { category_code(Category::Image) } else { -1 };
        Ok(self.conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM files WHERE embedded_with NOT IN (?1, ?6))
                 OR EXISTS (SELECT 1 FROM files WHERE read_with != ?2 AND embedded_with != ?6
                            AND (category = ?3 OR (category = ?4 AND (?5 OR lower(name) NOT LIKE '%.pdf'))))",
            params![
                CONFIG_ID,
                WORDS_ID,
                pictures,
                category_code(Category::Document),
                reading,
                SHALLOW_ID
            ],
            |r| r.get(0),
        )?)
    }

    pub fn changes(&self, scan: &ScannedDir) -> Result<Changes> {
        let existing = match find_dir(&self.conn, &scan.path)? {
            Some(dir) => existing_of(&self.conn, dir, scan)?,
            None => HashMap::new(),
        };
        let mut changes = Changes::default();
        let reading = (self.reading_pictures)();
        for file in &scan.files {
            match existing.get(&file.name) {
                Some(old) if is_current(old, file, reading) => {}
                Some(old) if vectors_current(old, file) => {
                    changes.changed.insert(file.name.clone());
                    changes.reread.insert(file.name.clone());
                }
                Some(_) => {
                    changes.changed.insert(file.name.clone());
                }
                None => {
                    changes.changed.insert(file.name.clone());
                    changes.new.insert(file.name.clone());
                }
            }
        }
        Ok(changes)
    }

    #[cfg(test)]
    pub fn remove_path(&mut self, path: &Path) -> Result<()> {
        self.remove_paths(std::slice::from_ref(&path.to_path_buf()))
    }

    pub fn rename_path(&mut self, from: &Path, to: &Path) -> Result<bool> {
        let (Some(to_parent), Some(to_name)) = (to.parent(), to.file_name()) else {
            return Ok(false);
        };
        let to_name = to_name.to_string_lossy().into_owned();
        let tx = self.conn.transaction()?;

        if let Some(id) = find_dir(&tx, from)? {
            let parent = ensure_dir(&tx, to_parent)?;
            if let Some(stale) = child_dir(&tx, parent, &to_name)?
                && stale != id
            {
                tx.execute("DELETE FROM dirs WHERE id = ?1", [stale])?;
            }
            tx.execute(
                "UPDATE dirs SET parent_id = ?1, name = ?2 WHERE id = ?3",
                params![parent, to_name, id],
            )?;
            tx.commit()?;
            self.cloud = CloudCache::default();
            self.publish_counts();
            return Ok(true);
        }

        let (Some(from_parent), Some(from_name)) = (from.parent(), from.file_name()) else {
            return Ok(false);
        };
        let Some(from_dir) = find_dir(&tx, from_parent)? else {
            return Ok(false);
        };
        let file: Option<i64> = tx
            .query_row(
                "SELECT id FROM files WHERE dir_id = ?1 AND name = ?2",
                params![from_dir, from_name.to_string_lossy()],
                |r| r.get(0),
            )
            .optional()?;
        let Some(file) = file else { return Ok(false) };
        match crate::browse::category_of(&to_name) {
            Some(category) => {
                let dir = ensure_dir(&tx, to_parent)?;
                tx.execute(
                    "DELETE FROM files WHERE dir_id = ?1 AND name = ?2 AND id != ?3",
                    params![dir, to_name, file],
                )?;
                tx.execute(
                    "UPDATE files SET dir_id = ?1, name = ?2, category = ?3 WHERE id = ?4",
                    params![dir, to_name, category_code(category), file],
                )?;
            }
            None => {
                tx.execute("DELETE FROM files WHERE id = ?1", [file])?;
            }
        }
        tx.commit()?;
        self.cloud = CloudCache::default();
        self.publish_counts();
        Ok(true)
    }

    pub fn count_of(&self, category: Category) -> Result<u64> {
        let count: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM files WHERE category = ?1",
            [category_code(category)],
            |r| r.get(0),
        )?;
        Ok(count as u64)
    }

    pub fn remove_categories(&mut self, categories: &[Category]) -> Result<()> {
        let tx = self.conn.transaction()?;
        for &category in categories {
            tx.execute("DELETE FROM files WHERE category = ?1", [category_code(category)])?;
            tx.execute("DELETE FROM cloud_files WHERE category = ?1", [category_code(category)])?;
        }
        tx.commit()?;
        self.cloud = CloudCache::default();
        self.publish_counts();
        self.scrub_freed_slots()
    }

    pub fn remove_paths(&mut self, paths: &[PathBuf]) -> Result<()> {
        let mut by_folder: Vec<(&Path, Vec<String>)> = Vec::new();
        let mut places: HashMap<&Path, usize> = HashMap::new();
        let mut tops = Vec::new();
        for path in paths {
            match (path.parent(), path.components().next_back()) {
                (Some(parent), Some(Component::Normal(name))) if !segments(parent).is_empty() => {
                    let at = *places.entry(parent).or_insert_with(|| {
                        by_folder.push((parent, Vec::new()));
                        by_folder.len() - 1
                    });
                    by_folder[at].1.push(name.to_string_lossy().into_owned());
                }
                _ => tops.push(path),
            }
        }
        let tx = self.conn.transaction()?;
        for path in tops {
            if let Some(id) = find_dir(&tx, path)? {
                tx.prepare_cached("DELETE FROM dirs WHERE id = ?1")?.execute([id])?;
            }
        }
        let mut folders = Folders::default();
        for (parent, names) in by_folder {
            let Some(dir) = folders.find(&tx, parent)? else {
                continue;
            };
            let inside: HashMap<String, i64> = tx
                .prepare_cached("SELECT name, id FROM dirs WHERE parent_id = ?1 AND id != 0")?
                .query_map([dir], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<rusqlite::Result<_>>()?;
            for name in &names {
                if let Some(id) = inside.get(name) {
                    tx.prepare_cached("DELETE FROM dirs WHERE id = ?1")?.execute([id])?;
                }
            }
            for some in names.chunks(500) {
                let names = serde_json::to_string(some).map_err(|e| Error::Io(io::Error::other(e)))?;
                tx.prepare_cached("DELETE FROM files WHERE dir_id = ?1 AND name IN (SELECT value FROM json_each(?2))")?
                    .execute(params![dir, names])?;
                tx.prepare_cached(
                    "DELETE FROM cloud_files WHERE dir_id = ?1 AND name IN (SELECT value FROM json_each(?2))",
                )?
                .execute(params![dir, names])?;
            }
        }
        tx.commit()?;
        self.cloud = CloudCache::default();
        self.publish_counts();
        self.scrub_freed_slots()
    }

    /// SeekGrain: after files leave the index, nothing of them should stay readable in the index files.
    /// `secure_delete` (set in `open_db`) zeroes freed database pages and the full-text tables delete their
    /// entries outright (`secure-delete`); this zeroes the vector slots that removed files freed. Only
    /// slots that are still free are touched, so a slot already reused for a new vector is never zeroed.
    fn scrub_freed_slots(&mut self) -> Result<()> {
        let slots: Vec<i64> = self
            .conn
            .prepare(
                "SELECT q.slot FROM temp.scrub_slots q
                 JOIN free_slots f ON f.config_id = q.config_id AND f.slot = q.slot
                 WHERE q.config_id = ?1 AND q.slot < ?2",
            )?
            .query_map(params![CONFIG_ID, self.vectors.next_slot() as i64], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        self.conn.execute("DELETE FROM temp.scrub_slots", [])?;
        if !slots.is_empty() {
            let zero = [0u8; crate::vectors::RECORD_BYTES];
            let mut writes: Vec<(u64, crate::vectors::Record)> =
                slots.into_iter().map(|slot| (slot as u64, zero)).collect();
            self.vectors.write(&mut writes)?;
            self.vectors.sync()?;
        }
        Ok(())
    }

    /// SeekGrain: remove everything the index learned from files, leaving only the user's exclusions and the
    /// empty structure. The vector file is cut to nothing, and the database is vacuumed and its log emptied.
    pub fn purge_everything(&mut self) -> Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM dirs WHERE id != 0", [])?;
        tx.execute("DELETE FROM files", [])?;
        tx.execute("DELETE FROM cloud_files", [])?;
        tx.execute("DELETE FROM jobs", [])?;
        tx.execute("DELETE FROM rules", [])?;
        tx.execute("DELETE FROM page_texts", [])?;
        tx.execute("DELETE FROM failures", [])?;
        tx.execute("DELETE FROM picture_words", [])?;
        tx.execute("INSERT INTO document_words (document_words) VALUES ('delete-all')", [])?;
        tx.execute("INSERT INTO file_names (file_names) VALUES ('delete-all')", [])?;
        tx.execute("DELETE FROM embeddings", [])?;
        tx.execute("DELETE FROM free_slots", [])?;
        tx.execute("DELETE FROM temp.scrub_slots", [])?;
        tx.commit()?;
        self.vectors.truncate_to(0)?;
        self.vectors.sync()?;
        self.conn.execute_batch("VACUUM;")?;
        self.truncate_log()?;
        self.cloud = CloudCache::default();
        self.publish_counts();
        Ok(())
    }

    /// Write the log into the database and cut it to zero bytes, waiting a little for another connection
    /// (the space reclaimer's) to finish reading. An error says the log still has content.
    pub fn truncate_log(&self) -> Result<()> {
        const TRIES: u32 = 60;
        let log = self.conn.path().map(|db| PathBuf::from(format!("{db}-wal")));
        let mut last = String::new();
        // A truncating checkpoint waits for readers through the busy handler (5 s by default): keep each
        // try short so that the whole wait is about three seconds.
        self.conn.busy_timeout(std::time::Duration::from_millis(50))?;
        let cut = self.truncate_log_trying(TRIES, log.as_deref(), &mut last);
        self.conn.busy_timeout(std::time::Duration::from_secs(5))?;
        if cut? {
            return Ok(());
        }
        Err(Error::Io(io::Error::other(format!(
            "the database's log couldn't be emptied ({last}); close SeekGrain and clear again"
        ))))
    }

    fn truncate_log_trying(&self, tries: u32, log: Option<&Path>, last: &mut String) -> Result<bool> {
        for _ in 0..tries {
            let (busy, frames): (i64, i64) = self
                .conn
                .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| Ok((r.get(0)?, r.get(1)?)))?;
            let left = log.map_or(0, |log| fs::metadata(log).map_or(0, |metadata| metadata.len()));
            if busy == 0 && left == 0 {
                return Ok(true);
            }
            *last = format!("busy {busy}, {frames} frames, {left} bytes left");
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        Ok(false)
    }

    pub fn live_bytes(&self) -> Result<u64> {
        Ok(self.reclaimable()?.live_bytes())
    }

    pub fn reclaimable(&self) -> Result<Reclaimable> {
        let free_slots: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM free_slots WHERE config_id = ?1",
            [CONFIG_ID],
            |r| r.get(0),
        )?;
        let pragma = |name: &str| {
            self.conn
                .query_row(&format!("PRAGMA {name}"), [], |r| r.get::<_, i64>(0))
        };
        Ok(Reclaimable {
            free_slots: free_slots.max(0) as u64,
            slots: self.vectors.next_slot(),
            free_pages: pragma("freelist_count")?.max(0) as u64,
            pages: pragma("page_count")?.max(0) as u64,
            page_size: pragma("page_size")?.max(0) as u64,
        })
    }

    pub fn begin_compaction(&mut self, most: usize) -> Result<Option<Compaction>> {
        let tx = self.conn.transaction()?;
        let free: Vec<u64> = {
            let mut statement =
                tx.prepare("SELECT slot FROM free_slots WHERE config_id = ?1 ORDER BY slot LIMIT ?2")?;
            let rows = statement.query_map(params![CONFIG_ID, most as i64], |r| {
                r.get::<_, i64>(0).map(|s| s as u64)
            })?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        let Some(&lowest) = free.first() else { return Ok(None) };
        let used: Vec<(u64, i64, i64)> = {
            let mut statement = tx.prepare(
                "SELECT slot, file_id, locator FROM embeddings WHERE config_id = ?1 AND slot > ?2 ORDER BY slot DESC LIMIT ?3",
            )?;
            let rows = statement.query_map(params![CONFIG_ID, lowest as i64, most as i64], |r| {
                Ok((r.get::<_, i64>(0)? as u64, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?))
            })?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        let pairs: Vec<(u64, (u64, i64, i64))> = free
            .iter()
            .copied()
            .zip(used.iter().copied())
            .take_while(|(to, (from, ..))| to < from)
            .collect();
        if pairs.is_empty() {
            return Ok(None);
        }
        let records = read_records(&mut self.vectors, pairs.iter().map(|(_, (from, ..))| *from))?;
        let moves: Vec<Move> = pairs
            .iter()
            .filter_map(|&(to, (from, file_id, locator))| {
                records.get(&from).map(|record| Move {
                    from,
                    to,
                    file_id,
                    locator,
                    record: *record,
                })
            })
            .collect();
        let mut writes: Vec<(u64, Record)> = moves.iter().map(|m| (m.to, m.record)).collect();
        self.vectors.write(&mut writes)?;
        for m in &moves {
            tx.prepare_cached("DELETE FROM free_slots WHERE config_id = ?1 AND slot = ?2")?
                .execute(params![CONFIG_ID, m.to as i64])?;
        }
        tx.commit()?;
        Ok(Some(Compaction {
            flush: self.vectors.flush_handle()?,
            moves,
        }))
    }

    pub fn finish_compaction(&mut self, compaction: Compaction) -> Result<usize> {
        let tx = self.conn.transaction()?;
        let now = read_records(&mut self.vectors, compaction.moves.iter().map(|m| m.from))?;
        let mut moved = 0;
        for m in &compaction.moves {
            let unchanged = now.get(&m.from).is_some_and(|record| *record == m.record);
            let done = unchanged
                && tx
                    .prepare_cached(
                        "UPDATE embeddings SET slot = ?1 WHERE config_id = ?2 AND slot = ?3 AND file_id = ?4 AND locator = ?5",
                    )?
                    .execute(params![m.to as i64, CONFIG_ID, m.from as i64, m.file_id, m.locator])?
                    == 1;
            let free = if done { m.from } else { m.to };
            tx.prepare_cached("INSERT OR IGNORE INTO free_slots (config_id, slot) VALUES (?1, ?2)")?
                .execute(params![CONFIG_ID, free as i64])?;
            moved += usize::from(done);
        }
        tx.commit()?;
        Ok(moved)
    }

    pub fn trim_vectors(&mut self) -> Result<u64> {
        let tx = self.conn.transaction()?;
        let end: i64 = tx.query_row(
            "SELECT COALESCE(MAX(slot) + 1, 0) FROM embeddings WHERE config_id = ?1",
            [CONFIG_ID],
            |r| r.get(0),
        )?;
        tx.execute(
            "DELETE FROM free_slots WHERE config_id = ?1 AND slot >= ?2",
            params![CONFIG_ID, end],
        )?;
        tx.commit()?;
        let cut = self.vectors.next_slot().saturating_sub(end as u64);
        if cut > 0 {
            self.vectors.truncate_to(end as u64)?;
        }
        Ok(cut)
    }

    pub fn give_back_pages(&self, pages: u32) -> Result<()> {
        Ok(self
            .conn
            .execute_batch(&format!("PRAGMA incremental_vacuum({pages})"))?)
    }

    pub fn rank(&mut self, query: &Record, filter: Filter, by_words: &HashMap<i64, f64>) -> Result<Ranked> {
        self.rank_for(query, None, filter, by_words, None)
    }

    pub fn rank_for(
        &mut self,
        query: &Record,
        sound: Option<&Record>,
        filter: Filter,
        by_words: &HashMap<i64, f64>,
        literal: Option<&HashSet<i64>>,
    ) -> Result<Ranked> {
        let open = filter.category.is_none();
        let mut values: Vec<Value> = Vec::new();
        let passes = filter_condition(filter, &mut values);
        let sql = format!(
            "SELECT e.slot, e.file_id, f.category, ({passes}), e.locator FROM embeddings e JOIN files f ON f.id = e.file_id WHERE e.config_id = ?"
        );
        values.push(i64::from(CONFIG_ID).into());
        let mut candidates: Vec<(u64, i64, i64, bool, u64)> = {
            let mut statement = self.conn.prepare(&sql)?;
            let rows = statement.query_map(params_from_iter(values), |r| {
                Ok((
                    r.get::<_, i64>(0)? as u64,
                    r.get::<_, i64>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, bool>(3)?,
                    r.get::<_, i64>(4)? as u64,
                ))
            })?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        candidates.sort_unstable();
        let slots: Vec<u64> = candidates.iter().map(|&(slot, ..)| slot).collect();

        let query = to_floats(query);
        let sound = sound.map(to_floats);
        let audio = category_code(Category::Audio);
        let video = category_code(Category::Video);
        let mut closest: HashMap<i64, (i64, f32, bool, u64)> = HashMap::new();
        let mut video_overviews: HashMap<i64, (i64, f32, bool, u64)> = HashMap::new();
        // SeekGrain: the best place in each file, from vectors that stand for a place (not the overview).
        let mut placed: HashMap<i64, (f32, u64)> = HashMap::new();
        let mut next = 0;
        self.vectors.read_each(&slots, &mut |slot, record| {
            let (expected, file, category, passes, locator) = candidates[next];
            debug_assert_eq!(slot, expected);
            next += 1;
            let score = match &sound {
                Some(sound) if category == audio => similarity(sound, record),
                _ => similarity(&query, record),
            };
            if category == video && crate::embed::overview::is_overview(locator) {
                video_overviews.insert(file, (category, score, passes, locator));
                return;
            }
            closest
                .entry(file)
                .and_modify(|(_, best, _, at)| {
                    if score > *best {
                        (*best, *at) = (score, locator);
                    }
                })
                .or_insert((category, score, passes, locator));
            if !crate::embed::overview::is_overview(locator) {
                placed
                    .entry(file)
                    .and_modify(|(best, at)| {
                        if score > *best {
                            (*best, *at) = (score, locator);
                        }
                    })
                    .or_insert((score, locator));
            }
        })?;

        for (file, overview) in video_overviews {
            closest.entry(file).or_insert(overview);
        }
        let among: Vec<(i64, i64, f32)> = closest
            .iter()
            .map(|(&file, &(category, score, ..))| (file, category, score))
            .collect();
        let (mut scored, mut at) = (Vec::new(), HashMap::new());
        for (&file, &(category, score, passes, locator)) in &closest {
            if passes {
                scored.push((file, category, score));
                let locator = if crate::embed::overview::is_overview(locator) {
                    placed.get(&file).map(|&(_, at)| at)
                } else {
                    Some(locator)
                };
                if let Some(locator) = locator {
                    at.insert(file, locator);
                }
            }
        }
        let mut ranked = relevance::rank_with(&scored, &among, by_words, open, sound.is_some().then_some(audio), literal);
        if !open && literal.is_some() {
            ranked.choose_nearest(among.len(), by_words, |id| category_from_code(closest.get(&id)?.0));
        }
        ranked.at = at;
        Ok(ranked)
    }

    pub fn newest(&self, filter: Filter) -> Result<Vec<(i64, f32)>> {
        let mut sql = String::from("SELECT f.id FROM files f WHERE 1 = 1");
        let mut values: Vec<Value> = Vec::new();
        push_filter(filter, &mut sql, &mut values);
        sql.push_str(" ORDER BY f.modified_ms DESC, f.id");
        let mut statement = self.conn.prepare(&sql)?;
        let rows = statement.query_map(params_from_iter(values), |r| Ok((r.get::<_, i64>(0)?, 0.0)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Count matched files within the same kind, including names without vectors.
    pub fn word_margins(&self, exact: &[(i64, bool)], phrase: &[i64], filter: Filter) -> Result<HashMap<i64, f64>> {
        if filter.category.is_some() || exact.is_empty() {
            return Ok(words::margins(exact, phrase));
        }
        let mut category = self.conn.prepare_cached("SELECT category FROM files WHERE id = ?")?;
        let mut groups = HashMap::<i64, Vec<(i64, bool)>>::new();
        for &(file, picture) in exact {
            let kind = category.query_row([file], |row| row.get(0))?;
            groups.entry(kind).or_default().push((file, picture));
        }
        let in_order: HashSet<_> = phrase.iter().copied().collect();
        let mut margins = HashMap::new();
        for hits in groups.values() {
            let phrases: Vec<_> = hits.iter().map(|&(file, _)| file).filter(|file| in_order.contains(file)).collect();
            margins.extend(words::margins(hits, &phrases));
        }
        Ok(margins)
    }

    pub fn exact(&self, query: &str, filter: Filter) -> Result<Vec<(i64, bool)>> {
        let terms = words::terms(query);
        if terms.is_empty() {
            return Ok(Vec::new());
        }
        let fts = terms
            .iter()
            .map(|term| words::whole(term))
            .collect::<Vec<_>>()
            .join(" AND ");
        let (pictures, documents) = self.words_matching(&fts, filter)?;
        Ok(pictures
            .into_iter()
            .map(|file| (file, true))
            .chain(documents.into_iter().map(|file| (file, false)))
            .collect())
    }

    pub fn phrase(&self, query: &str, filter: Filter) -> Result<Vec<i64>> {
        if words::terms(query).len() < 2 {
            return Ok(Vec::new());
        }
        let (mut found, documents) = self.words_matching(&words::whole(&words::words_of(query).join(" ")), filter)?;
        found.extend(documents);
        Ok(found)
    }

    pub fn code_with_phrase(&self, words: &[String], filter: Filter) -> Result<Vec<i64>> {
        if words.is_empty() {
            return Ok(Vec::new());
        }
        let (_, code) = self.words_matching(
            &words::whole(&words.join(" ")),
            Filter {
                category: Some(Category::Code),
                ..filter
            },
        )?;
        Ok(code)
    }

    pub fn code_named(&self, name: &str, filter: Filter) -> Result<Vec<i64>> {
        let mut values: Vec<Value> = vec![name.to_owned().into()];
        let passes = filter_condition(
            Filter {
                category: Some(Category::Code),
                ..filter
            },
            &mut values,
        );
        let sql = format!("SELECT f.id FROM files f WHERE f.name = ? AND {passes}");
        let mut statement = self.conn.prepare_cached(&sql)?;
        let found = statement
            .query_map(rusqlite::params_from_iter(values), |row| row.get(0))?
            .collect::<rusqlite::Result<Vec<i64>>>()?;
        Ok(found)
    }

    fn words_matching(&self, fts: &str, filter: Filter) -> Result<(Vec<i64>, Vec<i64>)> {
        let mut found = [Vec::new(), Vec::new()];
        for (table, found) in ["picture_words", "document_words"].into_iter().zip(&mut found) {
            let mut values: Vec<Value> = vec![fts.to_owned().into()];
            let passes = filter_condition(filter, &mut values);
            let sql = format!(
                "SELECT f.id FROM {table} w JOIN files f ON f.id = w.rowid WHERE w.{table} MATCH ? AND {passes}"
            );
            let mut statement = self.conn.prepare_cached(&sql)?;
            let rows = statement.query_map(params_from_iter(values), |r| r.get::<_, i64>(0))?;
            found.extend(rows.collect::<rusqlite::Result<Vec<_>>>()?);
        }
        let [pictures, documents] = found;
        Ok((pictures, documents))
    }

    pub fn hits(&self, ranked: &[(i64, f32)]) -> Result<Vec<Hit>> {
        let mut folders: HashMap<i64, PathBuf> = HashMap::new();
        let mut hits = Vec::with_capacity(ranked.len());
        for &(file, score) in ranked {
            let stored: Option<(i64, String, i64, i64, i64)> = self
                .conn
                .prepare_cached("SELECT dir_id, name, category, modified_ms, size FROM files WHERE id = ?1")?
                .query_row([file], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))
                .optional()?;
            let Some((dir_id, name, category, modified_ms, size)) = stored else {
                continue;
            };
            let Some(category) = category_from_code(category) else {
                continue;
            };
            if let std::collections::hash_map::Entry::Vacant(e) = folders.entry(dir_id) {
                e.insert(dir_path(&self.conn, dir_id)?);
            }
            let dir = &folders[&dir_id];
            let folder = dir
                .file_name()
                .unwrap_or(dir.as_os_str())
                .to_string_lossy()
                .into_owned();
            hits.push(Hit {
                file,
                path: dir.join(&name),
                folder,
                category,
                modified_ms,
                size: size as u64,
                score,
                why: Why::default(),
                copies: Vec::new(),
            });
        }
        Ok(hits)
    }

    pub fn file_at(&self, path: &Path) -> Result<Option<(i64, Category)>> {
        let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
            return Ok(None);
        };
        let Some(dir) = find_dir(&self.conn, parent)? else {
            return Ok(None);
        };
        Ok(self
            .conn
            .prepare_cached("SELECT id, category FROM files WHERE dir_id = ?1 AND name = ?2")?
            .query_row(params![dir, name.to_string_lossy()], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))
            .optional()?
            .and_then(|(id, code)| category_from_code(code).map(|category| (id, category))))
    }

    pub fn picture_text(&self, path: &Path) -> Result<Option<String>> {
        let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
            return Ok(None);
        };
        let Some(dir) = find_dir(&self.conn, parent)? else {
            return Ok(None);
        };
        Ok(self
            .conn
            .prepare_cached(
                "SELECT w.text FROM files f JOIN picture_words w ON w.rowid = f.id WHERE f.dir_id = ?1 AND f.name = ?2",
            )?
            .query_row(params![dir, name.to_string_lossy()], |r| r.get::<_, Option<String>>(0))
            .optional()?
            .flatten())
    }

    pub fn code_folders(&self) -> Result<Vec<PathBuf>> {
        let mut statement = self
            .conn
            .prepare_cached("SELECT DISTINCT dir_id FROM files WHERE category = ?1")?;
        let dirs: Vec<i64> = statement
            .query_map([category_code(Category::Code)], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        dirs.into_iter().map(|dir| dir_path(&self.conn, dir)).collect()
    }

    pub fn folder_id(&self, path: &Path) -> Result<Option<i64>> {
        find_dir(&self.conn, path)
    }

    pub fn named(&self, query: &str, filter: Filter) -> Result<Vec<i64>> {
        let terms = words::terms(query);
        if terms.is_empty() {
            return Ok(Vec::new());
        }
        let fts = terms
            .iter()
            .map(|term| words::whole(term))
            .collect::<Vec<_>>()
            .join(" AND ");
        let mut values: Vec<Value> = vec![fts.into()];
        let passes = filter_condition(filter, &mut values);
        let sql = format!(
            "SELECT f.id FROM file_names n JOIN files f ON f.id = n.rowid WHERE file_names MATCH ? AND {passes}"
        );
        let mut statement = self.conn.prepare_cached(&sql)?;
        let found = statement
            .query_map(params_from_iter(values), |r| r.get(0))?
            .collect::<rusqlite::Result<Vec<i64>>>()?;
        Ok(found)
    }

    pub fn named_exactly(&self, name: &str, filter: Filter) -> Result<Vec<i64>> {
        let name = name.trim();
        if name.is_empty() {
            return Ok(Vec::new());
        }
        let escaped = name.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_");
        let mut values: Vec<Value> = vec![name.to_owned().into(), format!("{escaped}.%").into()];
        let passes = filter_condition(filter, &mut values);
        let sql = format!(
            "SELECT f.id FROM files f WHERE (f.name = ? COLLATE NOCASE OR f.name LIKE ? ESCAPE '\\') AND {passes}"
        );
        let mut statement = self.conn.prepare_cached(&sql)?;
        let found = statement
            .query_map(params_from_iter(values), |r| r.get(0))?
            .collect::<rusqlite::Result<Vec<i64>>>()?;
        Ok(found)
    }

    pub fn code_of_size(&self, size: u64, except: i64) -> Result<Vec<(i64, PathBuf)>> {
        let mut statement = self
            .conn
            .prepare_cached("SELECT id, dir_id, name FROM files WHERE category = ?1 AND size = ?2 AND id != ?3")?;
        let rows: Vec<(i64, i64, String)> = statement
            .query_map(params![category_code(Category::Code), size as i64, except], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })?
            .collect::<rusqlite::Result<_>>()?;
        rows.into_iter()
            .map(|(id, dir, name)| Ok((id, dir_path(&self.conn, dir)?.join(name))))
            .collect()
    }

    pub fn like_code(&mut self, path: &Path, line: u64, least: f32, most: usize) -> Result<Vec<(PathBuf, u64, f32)>> {
        let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
            return Ok(Vec::new());
        };
        let Some(dir) = find_dir(&self.conn, parent)? else {
            return Ok(Vec::new());
        };
        let found: Option<(i64, i64)> = self
            .conn
            .prepare_cached("SELECT f.id, e.slot FROM files f JOIN embeddings e ON e.file_id = f.id WHERE f.dir_id = ?1 AND f.name = ?2 AND e.locator = ?3 AND e.config_id = ?4")?
            .query_row(params![dir, name.to_string_lossy(), line as i64, CONFIG_ID], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?;
        let Some((file, slot)) = found else {
            return Ok(Vec::new());
        };
        let mut this = None;
        self.vectors
            .read_each(&[slot as u64], &mut |_, record| this = Some(to_floats(record)))?;
        let Some(this) = this else { return Ok(Vec::new()) };
        let mut candidates: Vec<(u64, i64, u64)> = self
            .conn
            .prepare_cached("SELECT e.slot, e.file_id, e.locator FROM embeddings e JOIN files f ON f.id = e.file_id WHERE f.category = ?1 AND e.config_id = ?2 AND f.id != ?3")?
            .query_map(params![category_code(Category::Code), CONFIG_ID, file], |r| Ok((r.get::<_, i64>(0)? as u64, r.get(1)?, r.get::<_, i64>(2)? as u64)))?
            .collect::<rusqlite::Result<_>>()?;
        candidates.sort_unstable();
        let slots: Vec<u64> = candidates.iter().map(|&(slot, ..)| slot).collect();
        let mut best: HashMap<i64, (u64, f32)> = HashMap::new();
        let mut next = 0;
        self.vectors.read_each(&slots, &mut |_, record| {
            let (_, other, locator) = candidates[next];
            next += 1;
            let score = similarity(&this, record);
            if score >= least && !crate::embed::overview::is_overview(locator) {
                let entry = best.entry(other).or_insert((locator, score));
                if score > entry.1 {
                    *entry = (locator, score);
                }
            }
        })?;
        let mut ranked: Vec<(i64, u64, f32)> = best
            .into_iter()
            .map(|(file, (locator, score))| (file, locator, score))
            .collect();
        ranked.sort_by(|a, b| b.2.total_cmp(&a.2));
        ranked.truncate(most);
        let mut out = Vec::new();
        for (file, locator, score) in ranked {
            let (dir, name): (i64, String) =
                self.conn
                    .query_row("SELECT dir_id, name FROM files WHERE id = ?1", [file], |r| {
                        Ok((r.get(0)?, r.get(1)?))
                    })?;
            out.push((dir_path(&self.conn, dir)?.join(name), locator, score));
        }
        Ok(out)
    }

    /// SeekGrain: why this file couldn't be read or embedded, if it couldn't.
    pub fn failure(&self, path: &Path) -> Result<Option<String>> {
        let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
            return Ok(None);
        };
        let Some(dir) = find_dir(&self.conn, parent)? else {
            return Ok(None);
        };
        Ok(self
            .conn
            .prepare_cached(
                "SELECT x.reason FROM files f JOIN failures x ON x.file_id = f.id WHERE f.dir_id = ?1 AND f.name = ?2",
            )?
            .query_row(params![dir, name.to_string_lossy()], |r| r.get(0))
            .optional()?)
    }

    pub fn failed_in(&self, folder: &Path) -> Result<Vec<String>> {
        let Some(dir) = find_dir(&self.conn, folder)? else {
            return Ok(Vec::new());
        };
        let mut statement = self
            .conn
            .prepare_cached("SELECT f.name FROM files f JOIN failures x ON x.file_id = f.id WHERE f.dir_id = ?1")?;
        let names = statement.query_map([dir], |r| r.get(0))?;
        Ok(names.collect::<rusqlite::Result<_>>()?)
    }

    pub fn failure_count(&self) -> Result<u64> {
        Ok(self.conn.query_row("SELECT COUNT(*) FROM failures", [], |r| r.get::<_, i64>(0))?.max(0) as u64)
    }

    /// SeekGrain: the files that couldn't be read or embedded (at most `most`), and how many there are.
    pub fn failures(&self, most: usize) -> Result<(Vec<(PathBuf, String)>, u64)> {
        let count: i64 = self.conn.query_row("SELECT COUNT(*) FROM failures", [], |r| r.get(0))?;
        let rows: Vec<(i64, String, String)> = self
            .conn
            .prepare_cached(
                "SELECT f.dir_id, f.name, x.reason FROM failures x JOIN files f ON f.id = x.file_id ORDER BY f.dir_id, f.name LIMIT ?1",
            )?
            .query_map([most as i64], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let mut out = Vec::with_capacity(rows.len());
        for (dir, name, reason) in rows {
            out.push((dir_path(&self.conn, dir)?.join(name), reason));
        }
        Ok((out, count as u64))
    }

    pub fn page_texts(&self, path: &Path) -> Result<PageTexts> {
        let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
            return Ok(Vec::new());
        };
        let Some(dir) = find_dir(&self.conn, parent)? else {
            return Ok(Vec::new());
        };
        let mut statement = self.conn.prepare_cached(
            "SELECT p.page, p.text FROM files f JOIN page_texts p ON p.file_id = f.id WHERE f.dir_id = ?1 AND f.name = ?2 ORDER BY p.page",
        )?;
        let rows = statement.query_map(params![dir, name.to_string_lossy()], |r| {
            Ok((r.get::<_, i64>(0)? as u64, r.get::<_, String>(1)?))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}

fn push_filter(filter: Filter, sql: &mut String, values: &mut Vec<Value>) {
    sql.push_str(" AND ");
    sql.push_str(&filter_condition(filter, values));
}

fn filter_condition(filter: Filter, values: &mut Vec<Value>) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Some(category) = filter.category {
        parts.push("f.category = ?".into());
        values.push(category_code(category).into());
    }
    if let Some(from) = filter.from_ms {
        parts.push("f.modified_ms >= ?".into());
        values.push(from.into());
    }
    if let Some(to) = filter.to_ms {
        parts.push("f.modified_ms < ?".into());
        values.push(to.into());
    }
    let code = filter.code;
    if !code.is_none() {
        parts.push("f.category = ?".into());
        values.push(category_code(Category::Code).into());
    }
    if let Some(language) = code.language {
        let (extensions, whole) = crate::embed::code::names_of(language);
        let mut either: Vec<&str> = Vec::new();
        for extension in extensions {
            either.push("f.name LIKE ? ESCAPE '\\'");
            values.push(format!("%.{}", extension.replace('_', "\\_").replace('%', "\\%")).into());
        }
        for name in whole {
            either.push("f.name = ?");
            values.push(name.to_owned().into());
        }
        parts.push(if either.is_empty() {
            "0".into()
        } else {
            format!("({})", either.join(" OR "))
        });
    }
    if let Some(project) = code.project {
        parts.push(format!("f.dir_id IN ({BELOW_FROM_ONE})"));
        values.push(project.into());
    }
    if code.tests {
        let names = TEST_NAMES
            .iter()
            .map(|_| "f.name GLOB ?")
            .collect::<Vec<_>>()
            .join(" OR ");
        values.extend(TEST_NAMES.iter().map(|pattern| Value::from((*pattern).to_owned())));
        let folders = TEST_FOLDERS.iter().map(|_| "?").collect::<Vec<_>>().join(", ");
        values.extend(TEST_FOLDERS.iter().map(|name| Value::from((*name).to_owned())));
        let is_test = format!(
            "({names} OR f.dir_id IN (WITH RECURSIVE below(id) AS (SELECT id FROM dirs WHERE name IN ({folders}) UNION ALL SELECT d.id FROM dirs d JOIN below ON d.parent_id = below.id WHERE d.id != d.parent_id) SELECT id FROM below))"
        );
        parts.push(is_test);
    }
    if parts.is_empty() {
        "1".to_owned()
    } else {
        parts.join(" AND ")
    }
}

const BELOW_FROM_ONE: &str = "WITH RECURSIVE below(id) AS (SELECT ? UNION ALL SELECT d.id FROM dirs d JOIN below ON d.parent_id = below.id WHERE d.id != d.parent_id) SELECT id FROM below";

#[cfg(test)]
impl Store {
    pub fn count_rows(&self, table: &str) -> i64 {
        self.conn
            .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
            .unwrap()
    }
}

#[derive(Default, Debug)]
pub struct Changes {
    pub changed: HashSet<String>,
    pub new: HashSet<String>,
    pub reread: HashSet<String>,
}

fn read_records(vectors: &mut VectorFile, slots: impl Iterator<Item = u64>) -> Result<HashMap<u64, Record>> {
    let mut slots: Vec<u64> = slots.collect();
    slots.sort_unstable();
    let mut records = HashMap::with_capacity(slots.len());
    vectors.read_each(&slots, &mut |slot, record| {
        records.insert(slot, *record);
    })?;
    Ok(records)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reclaimable {
    pub free_slots: u64,
    pub slots: u64,
    pub free_pages: u64,
    pub pages: u64,
    pub page_size: u64,
}

impl Reclaimable {
    pub fn live_bytes(&self) -> u64 {
        let vectors = self.slots.saturating_sub(self.free_slots);
        let pages = self.pages.saturating_sub(self.free_pages);
        crate::vectors::HEADER_BYTES + vectors * crate::vectors::RECORD_BYTES as u64 + pages * self.page_size
    }
}

struct Move {
    from: u64,
    to: u64,
    file_id: i64,
    locator: i64,
    record: Record,
}

pub struct Compaction {
    moves: Vec<Move>,
    flush: fs::File,
}

impl Compaction {
    pub fn flush(&self) -> io::Result<()> {
        self.flush.sync_data()
    }
}

pub const DB_FILE: &str = "seekgrain.db";
const MESA_DB_FILE: &str = "mesa.db";

fn adopt_mesa_database(dir: &Path) -> Result<()> {
    let old = dir.join(MESA_DB_FILE);
    let new = dir.join(DB_FILE);
    let side = |db: &Path, suffix: &str| PathBuf::from(format!("{}{suffix}", db.display()));
    if !new.exists() && old.exists() {
        {
            let conn = Connection::open(&old)?;
            let (busy, _frames): (i64, i64) =
                conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| Ok((r.get(0)?, r.get(1)?)))?;
            if busy != 0 {
                return Err(Error::Io(io::Error::other(
                    "the old index (mesa.db) is in use by another program, so it can't be renamed",
                )));
            }
        }
        if fs::metadata(side(&old, "-wal")).is_ok_and(|log| log.len() > 0) {
            return Err(Error::Io(io::Error::other("the old index's log (mesa.db-wal) couldn't be emptied")));
        }
        fs::rename(&old, &new)?;
        eprintln!("SeekGrain: the index database was renamed from {MESA_DB_FILE} to {DB_FILE}");
    }
    // The old side files, once the old database itself is gone: an emptied log and the shared-memory index.
    if new.exists() && !old.exists() {
        for suffix in ["-wal", "-shm"] {
            let leftover = side(&old, suffix);
            if fs::metadata(&leftover).is_ok_and(|file| suffix == "-shm" || file.len() == 0) {
                let _ = fs::remove_file(&leftover);
            }
        }
    }
    Ok(())
}

pub fn checkpoint(dir: &Path) {
    let Ok(conn) = Connection::open(dir.join(DB_FILE)) else {
        return;
    };
    let _ = conn.busy_timeout(std::time::Duration::ZERO);
    let _ = conn.query_row("PRAGMA wal_checkpoint(PASSIVE)", [], |_| Ok(()));
    let _ = conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()));
}

fn vectors_path(dir: &Path) -> PathBuf {
    dir.join(format!("vectors-{CONFIG_ID}.bin"))
}

pub fn check_readable(dir: &Path) -> Result<()> {
    let path = dir.join(DB_FILE);
    if !path.exists() {
        return Ok(());
    }
    match peek_version(&path) {
        Peeked::Version(version) => refuse_newer(version),
        Peeked::Unsure(e) => {
            eprintln!("SeekGrain: the read-only look at the index database couldn't decide ({e}); opening it will");
            Ok(())
        }
        Peeked::Refused(e) => Err(Error::Db(e)),
    }
}

/// What a read-only look at the database found.
enum Peeked {
    /// Its schema version (`PRAGMA user_version`), its schema readable.
    Version(i64),
    /// A read-only connection can't tell: a hot rollback journal or a WAL it may not recover, a lock held by
    /// another process. Opening it for writing recovers the file first (as any SQLite would), then decides.
    Unsure(rusqlite::Error),
    /// It can't be read as a database at all (not a database, damaged).
    Refused(rusqlite::Error),
}

fn peek_version(path: &Path) -> Peeked {
    use rusqlite::{ErrorCode, OpenFlags};
    let before = SidesBefore::of(path);
    let looked = (|| {
        let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
        conn.busy_timeout(std::time::Duration::from_millis(500))?;
        conn.pragma_update(None, "query_only", true)?;
        let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        conn.query_row("SELECT COUNT(*) FROM sqlite_master", [], |r| r.get::<_, i64>(0))?;
        Ok::<_, rusqlite::Error>(version)
    })();
    leave_no_trace(path, before);
    match looked {
        Ok(version) => Peeked::Version(version),
        Err(e) => match e.sqlite_error_code() {
            Some(ErrorCode::NotADatabase | ErrorCode::DatabaseCorrupt) => Peeked::Refused(e),
            _ => Peeked::Unsure(e),
        },
    }
}

fn side_file(path: &Path, suffix: &str) -> PathBuf {
    PathBuf::from(format!("{}{suffix}", path.display()))
}

/// Which WAL side files were beside the database before a look at it.
#[derive(Clone, Copy)]
struct SidesBefore {
    wal: bool,
    shm: bool,
}

impl SidesBefore {
    fn of(path: &Path) -> Self {
        Self {
            wal: side_file(path, "-wal").exists(),
            shm: side_file(path, "-shm").exists(),
        }
    }
}

fn leave_no_trace(path: &Path, before: SidesBefore) {
    let wal = side_file(path, "-wal");
    let shm = side_file(path, "-shm");
    let wal_settled = before.wal || !wal.exists() || remove_if_unused(&wal, true);
    if !before.shm && shm.exists() && wal_settled && !remove_if_unused(&shm, false) {
        eprintln!("SeekGrain: a shared-memory file beside the index database is in use, so it was left");
    }
    if !wal_settled {
        eprintln!("SeekGrain: a log beside the index database is in use or not empty, so it was left");
    }
}

#[cfg(windows)]
fn remove_if_unused(file: &Path, only_if_empty: bool) -> bool {
    use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
    use windows::Win32::{
        Foundation::HANDLE,
        Storage::FileSystem::{
            DELETE, FILE_DISPOSITION_INFO, FILE_READ_ATTRIBUTES, FileDispositionInfo, SetFileInformationByHandle,
        },
    };
    let Ok(handle) = fs::OpenOptions::new()
        .access_mode(DELETE.0 | FILE_READ_ATTRIBUTES.0)
        .share_mode(0)
        .open(file)
    else {
        return false;
    };
    if only_if_empty && handle.metadata().map_or(true, |meta| meta.len() != 0) {
        return false;
    }
    let info = FILE_DISPOSITION_INFO { DeleteFile: true };
    // SAFETY: the handle is open for DELETE for the whole call, and `info` is a valid FILE_DISPOSITION_INFO of the
    // size given.
    unsafe {
        SetFileInformationByHandle(
            HANDLE(handle.as_raw_handle()),
            FileDispositionInfo,
            (&raw const info).cast(),
            size_of::<FILE_DISPOSITION_INFO>() as u32,
        )
    }
    .is_ok()
}

#[cfg(not(windows))]
fn remove_if_unused(_file: &Path, _only_if_empty: bool) -> bool {
    false
}

fn refuse_newer(version: i64) -> Result<()> {
    if version as usize > MIGRATIONS.len() {
        return Err(Error::Newer {
            version,
            known: MIGRATIONS.len(),
        });
    }
    Ok(())
}

fn open_db(dir: &Path) -> Result<Connection> {
    if dir.join(DB_FILE).exists()
        && let Peeked::Version(version) = peek_version(&dir.join(DB_FILE))
    {
        refuse_newer(version)?;
    }
    let (conn, version) = open_checked(&dir.join(DB_FILE))?;
    conn.create_scalar_function(
        "mesa_fold",
        1,
        rusqlite::functions::FunctionFlags::SQLITE_UTF8 | rusqlite::functions::FunctionFlags::SQLITE_DETERMINISTIC,
        |context| {
            let name: String = context.get(0)?;
            Ok(words::fold(&name))
        },
    )?;
    conn.execute_batch(
        "PRAGMA journal_mode = WAL; PRAGMA synchronous = FULL; PRAGMA foreign_keys = ON; PRAGMA mmap_size = 1073741824; PRAGMA secure_delete = ON;",
    )?;
    conn.execute_batch("PRAGMA journal_size_limit = 1048576;")?;
    let auto_vacuum: i64 = conn.query_row("PRAGMA auto_vacuum", [], |r| r.get(0))?;
    if auto_vacuum != 2 {
        conn.execute_batch("PRAGMA auto_vacuum = INCREMENTAL; VACUUM;")?;
    }
    for (i, migration) in MIGRATIONS.iter().enumerate().skip(version as usize) {
        conn.execute_batch(&format!("BEGIN; {migration} PRAGMA user_version = {}; COMMIT;", i + 1))?;
    }
    conn.execute(
        "INSERT OR IGNORE INTO embedding_configs (id, model, dims, dtype) VALUES (?1, ?2, ?3, 'f16')",
        params![CONFIG_ID, embed::DEFAULT_MODEL_NAME, DIMS as i64],
    )?;
    conn.execute("DELETE FROM embeddings WHERE config_id != ?1", [CONFIG_ID])?;
    conn.execute("DELETE FROM free_slots WHERE config_id != ?1", [CONFIG_ID])?;
    conn.execute_batch(FREED_NOW)?;
    conn.execute_batch(FTS_SECURE_DELETE)?;
    Ok(conn)
}

fn open_checked(path: &Path) -> Result<(Connection, i64)> {
    use rusqlite::config::DbConfig;
    let before = SidesBefore::of(path);
    let conn = Connection::open(path)?;
    conn.set_db_config(DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, true)?;
    let checked = conn
        .query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
        .map_err(Error::from)
        .and_then(|version| refuse_newer(version).map(|()| version));
    let version = match checked {
        Ok(version) => version,
        Err(e) => {
            drop(conn);
            leave_no_trace(path, before);
            return Err(e);
        }
    };
    conn.set_db_config(DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, false)?;
    Ok((conn, version))
}

const FREED_NOW: &str = "
CREATE TEMP TABLE freed_now (slot INTEGER PRIMARY KEY);
CREATE TEMP TRIGGER embeddings_freed_now AFTER DELETE ON main.embeddings
BEGIN
    INSERT OR IGNORE INTO freed_now (slot) VALUES (old.slot);
END;
-- SeekGrain: slots freed since the last scrub (`Store::scrub_freed_slots`).
CREATE TEMP TABLE scrub_slots (config_id INTEGER NOT NULL, slot INTEGER NOT NULL, PRIMARY KEY (config_id, slot));
CREATE TEMP TRIGGER embeddings_to_scrub AFTER DELETE ON main.embeddings
BEGIN
    INSERT OR IGNORE INTO scrub_slots (config_id, slot) VALUES (old.config_id, old.slot);
END;
";

/// SeekGrain: full-text deletes remove the entries from the index at once instead of leaving delete markers
/// until the next merge (FTS5 `secure-delete`, SQLite 3.42+). The setting is kept in the database.
const FTS_SECURE_DELETE: &str = "
INSERT INTO picture_words (picture_words, rank) VALUES ('secure-delete', 1);
INSERT INTO document_words (document_words, rank) VALUES ('secure-delete', 1);
INSERT INTO file_names (file_names, rank) VALUES ('secure-delete', 1);
";

fn remove_other_vector_files(dir: &Path) {
    let keep = vectors_path(dir);
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with("vectors-") && name.ends_with(".bin") && entry.path() != keep {
            let _ = fs::remove_file(entry.path());
        }
    }
}

fn heal_free_slots(conn: &Connection) -> Result<()> {
    let slots = extent(conn)? as i64;
    let held = |table: &str| {
        conn.query_row(
            &format!("SELECT COUNT(*) FROM {table} WHERE config_id = ?1"),
            [CONFIG_ID],
            |r| r.get::<_, i64>(0),
        )
    };
    if slots > held("embeddings")? + held("free_slots")? {
        conn.execute(
            "WITH RECURSIVE slot(n) AS (SELECT 0 WHERE ?2 > 0 UNION ALL SELECT n + 1 FROM slot WHERE n + 1 < ?2)
             INSERT INTO free_slots (config_id, slot)
             SELECT ?1, n FROM slot
             WHERE n NOT IN (SELECT slot FROM embeddings WHERE config_id = ?1)
               AND n NOT IN (SELECT slot FROM free_slots WHERE config_id = ?1)",
            params![CONFIG_ID, slots],
        )?;
    }
    Ok(())
}

fn extent(conn: &Connection) -> Result<u64> {
    let slots: i64 = conn.query_row(
        "SELECT COALESCE(MAX(slot) + 1, 0) FROM (
             SELECT slot FROM embeddings WHERE config_id = ?1
             UNION ALL
             SELECT slot FROM free_slots WHERE config_id = ?1
         )",
        [CONFIG_ID],
        |r| r.get(0),
    )?;
    Ok(slots as u64)
}

fn category_code(category: Category) -> i64 {
    match category {
        Category::Image => 0,
        Category::Video => 1,
        Category::Audio => 2,
        Category::Document => 3,
        Category::Code => 4,
    }
}

pub(crate) fn category_from_code(code: i64) -> Option<Category> {
    Some(match code {
        0 => Category::Image,
        1 => Category::Video,
        2 => Category::Audio,
        3 => Category::Document,
        4 => Category::Code,
        _ => return None,
    })
}

fn dir_path(conn: &Connection, mut id: i64) -> Result<PathBuf> {
    let mut names = Vec::new();
    while id != 0 {
        let (parent, name): (i64, String) = conn
            .prepare_cached("SELECT parent_id, name FROM dirs WHERE id = ?1")?
            .query_row([id], |r| Ok((r.get(0)?, r.get(1)?)))?;
        names.push(name);
        id = parent;
    }
    Ok(names.into_iter().rev().collect())
}

fn segments(path: &Path) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for component in path.components() {
        match component {
            Component::Prefix(prefix) => names.push(prefix.as_os_str().to_string_lossy().into_owned()),
            Component::RootDir => match names.last_mut() {
                Some(prefix) => prefix.push(MAIN_SEPARATOR),
                None => names.push(MAIN_SEPARATOR.to_string()),
            },
            Component::Normal(name) => names.push(name.to_string_lossy().into_owned()),
            Component::CurDir | Component::ParentDir => {}
        }
    }
    names
}

fn child_dir(conn: &Connection, parent: i64, name: &str) -> Result<Option<i64>> {
    Ok(conn
        .prepare_cached("SELECT id FROM dirs WHERE parent_id = ?1 AND name = ?2")?
        .query_row(params![parent, name], |r| r.get(0))
        .optional()?)
}

fn save_changes<'a>(
    conn: &mut Connection,
    table: &str,
    insert: &str,
    gone: impl Iterator<Item = &'a PathBuf>,
    new: impl Iterator<Item = &'a PathBuf>,
) -> Result<()> {
    let tx = conn.transaction()?;
    {
        let mut delete = tx.prepare(&format!("DELETE FROM {table} WHERE path = ?1"))?;
        for path in gone {
            delete.execute(params![path.to_string_lossy()])?;
        }
        let mut insert = tx.prepare(insert)?;
        for path in new {
            insert.execute(params![path.to_string_lossy()])?;
        }
    }
    Ok(tx.commit()?)
}

#[derive(Default)]
struct Folders(HashMap<PathBuf, Option<i64>>);

impl Folders {
    fn find(&mut self, conn: &Connection, path: &Path) -> Result<Option<i64>> {
        if let Some(&found) = self.0.get(path) {
            return Ok(found);
        }
        let found = find_dir(conn, path)?;
        self.0.insert(path.to_owned(), found);
        Ok(found)
    }

    fn find_child(&mut self, conn: &Connection, path: &Path) -> Result<Option<i64>> {
        match (path.parent(), path.components().next_back()) {
            (Some(parent), Some(Component::Normal(name))) if !segments(parent).is_empty() => {
                match self.find(conn, parent)? {
                    Some(dir) => child_dir(conn, dir, &name.to_string_lossy()),
                    None => Ok(None),
                }
            }
            _ => find_dir(conn, path),
        }
    }
}

fn find_dir(conn: &Connection, path: &Path) -> Result<Option<i64>> {
    let names = segments(path);
    if names.is_empty() {
        return Ok(None);
    }
    let mut id = 0;
    for name in &names {
        match child_dir(conn, id, name)? {
            Some(child) => id = child,
            None => return Ok(None),
        }
    }
    Ok(Some(id))
}

fn ensure_dir(conn: &Connection, path: &Path) -> Result<i64> {
    let mut id = 0;
    for name in segments(path) {
        id = match child_dir(conn, id, &name)? {
            Some(child) => child,
            None => conn
                .prepare_cached("INSERT INTO dirs (parent_id, name) VALUES (?1, ?2) RETURNING id")?
                .query_row(params![id, name], |r| r.get(0))?,
        };
    }
    Ok(id)
}

fn write_cloud(
    tx: &Transaction,
    dir_id: &mut Option<i64>,
    scan: &ScannedDir,
    wanted: &dyn Fn(&Path) -> bool,
) -> Result<()> {
    let cloud: Vec<&(String, Category)> = scan
        .cloud
        .iter()
        .filter(|(name, _)| wanted(&scan.path.join(name)))
        .collect();
    if dir_id.is_none() && !cloud.is_empty() {
        *dir_id = Some(ensure_dir(tx, &scan.path)?);
    }
    let Some(dir) = *dir_id else {
        return Ok(());
    };
    if scan.complete {
        tx.prepare_cached("DELETE FROM cloud_files WHERE dir_id = ?1")?
            .execute([dir])?;
    } else {
        for file in &scan.files {
            tx.prepare_cached("DELETE FROM cloud_files WHERE dir_id = ?1 AND name = ?2")?
                .execute(params![dir, file.name])?;
        }
        for (name, _) in &cloud {
            tx.prepare_cached("DELETE FROM files WHERE dir_id = ?1 AND name = ?2")?
                .execute(params![dir, name])?;
        }
    }
    for (name, category) in cloud {
        tx.prepare_cached("INSERT OR REPLACE INTO cloud_files (dir_id, name, category) VALUES (?1, ?2, ?3)")?
            .execute(params![dir, name, category_code(*category)])?;
    }
    Ok(())
}

const CLOUD_CHILDREN: &str = "
WITH RECURSIVE up(id, child) AS (
    SELECT DISTINCT dir_id, dir_id FROM cloud_files
    UNION
    SELECT d.parent_id, up.id FROM up JOIN dirs d ON d.id = up.id WHERE up.id != ?1 AND d.id != d.parent_id
)
SELECT dirs.id, dirs.name FROM up JOIN dirs ON dirs.id = up.child WHERE up.id = ?1 AND up.child != ?1";

fn cloud_children(conn: &Connection, dir: i64) -> Result<HashMap<String, CloudOnly>> {
    let mut found: HashMap<String, CloudOnly> = conn
        .prepare_cached("SELECT name FROM cloud_files WHERE dir_id = ?1")?
        .query_map([dir], |r| Ok((r.get(0)?, CloudOnly::Wholly)))?
        .collect::<rusqlite::Result<_>>()?;
    let holding: Vec<(i64, String)> = conn
        .prepare_cached(CLOUD_CHILDREN)?
        .query_map([dir], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (child, name) in holding {
        let cloud = if has_files_below(conn, child)? {
            CloudOnly::Partly
        } else {
            CloudOnly::Wholly
        };
        found.insert(name, cloud);
    }
    Ok(found)
}

fn cloud_of(conn: &Connection, path: &Path) -> Result<CloudOnly> {
    if let Some(dir) = find_dir(conn, path)? {
        let below: bool = conn
            .prepare_cached(
                "WITH RECURSIVE up(id) AS (
                     SELECT dir_id FROM cloud_files
                     UNION SELECT d.parent_id FROM up JOIN dirs d ON d.id = up.id WHERE d.id != d.parent_id
                 )
                 SELECT EXISTS (SELECT 1 FROM up WHERE id = ?1)",
            )?
            .query_row([dir], |r| r.get(0))?;
        return Ok(match (below, below && has_files_below(conn, dir)?) {
            (false, _) => CloudOnly::Not,
            (true, true) => CloudOnly::Partly,
            (true, false) => CloudOnly::Wholly,
        });
    }
    let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
        return Ok(CloudOnly::Not);
    };
    let Some(dir) = find_dir(conn, parent)? else {
        return Ok(CloudOnly::Not);
    };
    let cloud: bool = conn
        .prepare_cached("SELECT EXISTS (SELECT 1 FROM cloud_files WHERE dir_id = ?1 AND name = ?2)")?
        .query_row(params![dir, name.to_string_lossy()], |r| r.get(0))?;
    Ok(if cloud { CloudOnly::Wholly } else { CloudOnly::Not })
}

fn has_files_below(conn: &Connection, dir: i64) -> Result<bool> {
    Ok(conn
        .prepare_cached(
            "WITH RECURSIVE below(id) AS (
                 SELECT ?1 UNION ALL SELECT d.id FROM dirs d JOIN below ON d.parent_id = below.id WHERE d.id != d.parent_id
             )
             SELECT EXISTS (SELECT 1 FROM below JOIN files ON files.dir_id = below.id)",
        )?
        .query_row([dir], |r| r.get(0))?)
}

fn forget_missing_folders(tx: &Transaction, parent: i64, present: &[String]) -> Result<()> {
    let stored: Vec<(i64, String)> = tx
        .prepare_cached("SELECT id, name FROM dirs WHERE parent_id = ?1 AND id != ?1")?
        .query_map([parent], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    if stored.is_empty() {
        return Ok(());
    }
    let present: HashSet<String> = present.iter().map(|name| name.to_lowercase()).collect();
    for (id, name) in stored {
        if !present.contains(&name.to_lowercase()) {
            tx.prepare_cached("DELETE FROM dirs WHERE id = ?1")?.execute([id])?;
        }
    }
    Ok(())
}

struct StoredFile {
    id: i64,
    modified_ms: i64,
    size: i64,
    embedded_with: i64,
    category: i64,
    read_with: i64,
}

fn is_current(stored: &StoredFile, file: &ScannedFile, reading_pictures: bool) -> bool {
    vectors_current(stored, file)
        && (stored.embedded_with == SHALLOW_ID || words_current(stored, &file.name, reading_pictures))
}

fn vectors_current(stored: &StoredFile, file: &ScannedFile) -> bool {
    stored.modified_ms == file.modified_ms && stored.size == file.size as i64 && embedded_now(stored.embedded_with)
}

fn embedded_now(embedded_with: i64) -> bool {
    embedded_with == i64::from(CONFIG_ID) || embedded_with == SHALLOW_ID
}

fn embedded_with(depth: Depth) -> i64 {
    if depth == Depth::Shallow {
        SHALLOW_ID
    } else {
        i64::from(CONFIG_ID)
    }
}

fn words_current(stored: &StoredFile, name: &str, reading_pictures: bool) -> bool {
    stored.read_with == i64::from(WORDS_ID)
        || !has_words(stored.category)
        || (!reading_pictures && waits_for_reading(stored.category, name))
}

fn waits_for_reading(category: i64, name: &str) -> bool {
    category == category_code(Category::Image) || (category == category_code(Category::Document) && is_pdf(name))
}

fn is_pdf(name: &str) -> bool {
    name.rsplit_once('.')
        .is_some_and(|(_, extension)| extension.eq_ignore_ascii_case("pdf"))
}

fn has_words(category: i64) -> bool {
    category == category_code(Category::Image)
        || category == category_code(Category::Document)
        || category == category_code(Category::Code)
}

fn existing_of(conn: &Connection, dir_id: i64, scan: &ScannedDir) -> Result<HashMap<String, StoredFile>> {
    if scan.complete {
        return existing_files(conn, dir_id);
    }
    let mut statement = conn.prepare_cached(
        "SELECT id, modified_ms, size, embedded_with, category, read_with FROM files WHERE dir_id = ?1 AND name = ?2",
    )?;
    let mut found = HashMap::with_capacity(scan.files.len());
    for file in &scan.files {
        let stored = statement
            .query_row(params![dir_id, file.name], |r| {
                Ok(StoredFile {
                    id: r.get(0)?,
                    modified_ms: r.get(1)?,
                    size: r.get(2)?,
                    embedded_with: r.get(3)?,
                    category: r.get(4)?,
                    read_with: r.get(5)?,
                })
            })
            .optional()?;
        if let Some(stored) = stored {
            found.insert(file.name.clone(), stored);
        }
    }
    Ok(found)
}

fn existing_files(conn: &Connection, dir_id: i64) -> Result<HashMap<String, StoredFile>> {
    let mut statement = conn.prepare_cached(
        "SELECT name, id, modified_ms, size, embedded_with, category, read_with FROM files WHERE dir_id = ?1",
    )?;
    let rows = statement.query_map([dir_id], |r| {
        Ok((
            r.get::<_, String>(0)?,
            StoredFile {
                id: r.get(1)?,
                modified_ms: r.get(2)?,
                size: r.get(3)?,
                embedded_with: r.get(4)?,
                category: r.get(5)?,
                read_with: r.get(6)?,
            },
        ))
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

fn upsert_file(tx: &Transaction, dir_id: i64, file: &ScannedFile) -> Result<i64> {
    Ok(tx
        .prepare_cached(
            "INSERT INTO files (dir_id, name, category, modified_ms, size, embedded_with)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT (dir_id, name) DO UPDATE SET
                 category = excluded.category,
                 modified_ms = excluded.modified_ms,
                 size = excluded.size,
                 embedded_with = excluded.embedded_with
             RETURNING id",
        )?
        .query_row(
            params![
                dir_id,
                file.name,
                category_code(file.category),
                file.modified_ms,
                file.size as i64,
                embedded_with(file.depth)
            ],
            |r| r.get(0),
        )?)
}

fn write_words(
    tx: &Transaction,
    id: i64,
    category: Category,
    name: &str,
    words: Option<&str>,
    reading_pictures: bool,
) -> Result<()> {
    tx.prepare_cached("DELETE FROM picture_words WHERE rowid = ?1")?
        .execute([id])?;
    tx.prepare_cached("DELETE FROM document_words WHERE rowid = ?1")?
        .execute([id])?;
    if category == Category::Image && !reading_pictures {
        tx.prepare_cached("UPDATE files SET read_with = 0 WHERE id = ?1")?
            .execute([id])?;
        return Ok(());
    }
    let made_with = if !reading_pictures && waits_for_reading(category_code(category), name) {
        0
    } else {
        WORDS_ID
    };
    let folded = words.map(words::fold).filter(|folded| !folded.is_empty());
    let Some(folded) = folded.filter(|_| matches!(category, Category::Image | Category::Document | Category::Code))
    else {
        tx.prepare_cached("UPDATE files SET read_with = ?2 WHERE id = ?1")?
            .execute(params![id, made_with])?;
        return Ok(());
    };
    if category == Category::Image {
        tx.prepare_cached("INSERT INTO picture_words (rowid, folded, text) VALUES (?1, ?2, ?3)")?
            .execute(params![id, folded, words])?;
    } else {
        tx.prepare_cached("INSERT INTO document_words (rowid, folded) VALUES (?1, ?2)")?
            .execute(params![id, folded])?;
    }
    tx.prepare_cached("UPDATE files SET read_with = ?2 WHERE id = ?1")?
        .execute(params![id, made_with])?;
    Ok(())
}

fn write_failure(tx: &Transaction, id: i64, failure: Option<&str>) -> Result<()> {
    match failure {
        Some(reason) => tx
            .prepare_cached("INSERT OR REPLACE INTO failures (file_id, reason) VALUES (?1, ?2)")?
            .execute(params![id, reason])?,
        None => tx.prepare_cached("DELETE FROM failures WHERE file_id = ?1")?.execute([id])?,
    };
    Ok(())
}

fn write_page_texts(tx: &Transaction, id: i64, pages: &PageTexts) -> Result<()> {
    tx.prepare_cached("DELETE FROM page_texts WHERE file_id = ?1")?
        .execute([id])?;
    for (page, text) in pages {
        tx.prepare_cached("INSERT OR REPLACE INTO page_texts (file_id, page, text) VALUES (?1, ?2, ?3)")?
            .execute(params![id, *page as i64, text])?;
    }
    Ok(())
}

fn take_slot(tx: &Transaction, next_slot: &mut u64, reused_up_to: &mut Option<i64>) -> Result<u64> {
    let freed: Option<i64> = tx
        .prepare_cached(
            "DELETE FROM free_slots
             WHERE config_id = ?1 AND slot = (
                 SELECT slot FROM free_slots
                 WHERE config_id = ?1 AND slot > ?2 AND slot NOT IN (SELECT slot FROM temp.freed_now)
                 ORDER BY slot LIMIT 1
             )
             RETURNING slot",
        )?
        .query_row(params![CONFIG_ID, reused_up_to.unwrap_or(-1)], |r| r.get(0))
        .optional()?;
    if freed.is_some() {
        *reused_up_to = freed;
    }
    Ok(match freed {
        Some(slot) => slot as u64,
        None => {
            *next_slot += 1;
            *next_slot - 1
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vectors;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("mesa-store-{tag}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn folder(name: &str) -> PathBuf {
        crate::browse::roots().remove(0).join("mesa-test").join(name)
    }

    fn file(name: &str, modified_ms: i64) -> ScannedFile {
        ScannedFile {
            failure: None,
            name: name.to_owned(),
            category: Category::Image,
            modified_ms,
            size: 100,
            vectors: vec![Located {
                locator: 0,
                record: vectors::random_record(),
            }],
            words: None,
            pages: Vec::new(),
            words_only: false,
            depth: Depth::Full,
        }
    }

    fn in_parts(name: &str, modified_ms: i64, locators: &[u64]) -> ScannedFile {
        let vectors = locators
            .iter()
            .map(|&locator| Located {
                locator,
                record: vectors::random_record(),
            })
            .collect();
        ScannedFile {
            failure: None,
            vectors,
            ..file(name, modified_ms)
        }
    }

    fn scan(name: &str, files: Vec<ScannedFile>) -> ScannedDir {
        ScannedDir {
            cloud: Vec::new(),
            path: folder(name),
            files,
            complete: true,
            subfolders: None,
        }
    }

    fn write(store: &mut Store, scans: &[ScannedDir]) {
        store.write_scans(scans, &|_| true).unwrap();
    }

    fn count(store: &Store, table: &str) -> i64 {
        store.count_rows(table)
    }

    fn slot_of(store: &Store, dir: &str, name: &str) -> u64 {
        let dir_id = find_dir(&store.conn, &folder(dir)).unwrap().unwrap();
        store
            .conn
            .query_row(
                "SELECT slot FROM embeddings JOIN files ON files.id = file_id WHERE dir_id = ?1 AND name = ?2",
                params![dir_id, name],
                |r| r.get::<_, i64>(0),
            )
            .unwrap() as u64
    }

    #[test]
    fn reads_the_database_through_memory() {
        let store = Store::open(&temp_dir("mmap")).unwrap();
        let mapped: i64 = store.conn.query_row("PRAGMA mmap_size", [], |r| r.get(0)).unwrap();
        assert_eq!(mapped, 1 << 30);
    }

    #[test]
    fn reuses_a_freed_slot_only_in_a_later_save() {
        let mut store = Store::open(&temp_dir("slot-reuse")).unwrap();
        let synchronous: i64 = store.conn.query_row("PRAGMA synchronous", [], |r| r.get(0)).unwrap();
        assert_eq!(synchronous, 2);
        let partial = |files| ScannedDir {
            complete: false,
            ..scan("p", files)
        };

        write(&mut store, &[partial(vec![file("a.jpg", 1)])]);
        assert_eq!(slot_of(&store, "p", "a.jpg"), 0);

        write(&mut store, &[partial(vec![file("a.jpg", 2), file("b.jpg", 1)])]);
        assert_ne!(slot_of(&store, "p", "a.jpg"), 0);
        assert_ne!(slot_of(&store, "p", "b.jpg"), 0);
        assert_eq!(count(&store, "free_slots"), 1);

        write(&mut store, &[partial(vec![file("c.jpg", 1)])]);
        assert_eq!(slot_of(&store, "p", "c.jpg"), 0);
        assert_eq!(count(&store, "free_slots"), 0);
    }

    #[test]
    fn stores_file_and_vector() {
        let mut store = Store::open(&temp_dir("basic")).unwrap();
        let mut video = file("b.mp4", 2000);
        video.category = Category::Video;
        video.size = 5000;
        write(&mut store, &[scan("a", vec![file("a.jpg", 1000), video])]);

        assert_eq!(count(&store, "files"), 2);
        assert_eq!(count(&store, "embeddings"), 2);
        assert_eq!(store.vectors.next_slot(), 2);
        let (category, modified, size): (i64, i64, i64) = store
            .conn
            .query_row(
                "SELECT category, modified_ms, size FROM files WHERE name = 'b.mp4'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!((category, modified, size), (1, 2000, 5000));
        let vector = store.vectors.read(slot_of(&store, "a", "a.jpg")).unwrap();
        assert_eq!(vector.len(), DIMS);
        assert!(vector.iter().any(|v| v.to_f32() != 0.0));
    }

    #[test]
    fn rename_folder_keeps_vectors() {
        let mut store = Store::open(&temp_dir("rename-folder")).unwrap();
        write(
            &mut store,
            &[
                scan("p/old", vec![file("a.jpg", 1)]),
                scan("p/old/deep", vec![file("b.jpg", 1)]),
            ],
        );
        let (slot_a, slot_b) = (
            slot_of(&store, "p/old", "a.jpg"),
            slot_of(&store, "p/old/deep", "b.jpg"),
        );

        assert!(store.rename_path(&folder("p/old"), &folder("p/new")).unwrap());

        assert_eq!(slot_of(&store, "p/new", "a.jpg"), slot_a);
        assert_eq!(slot_of(&store, "p/new/deep", "b.jpg"), slot_b);
        assert!(find_dir(&store.conn, &folder("p/old")).unwrap().is_none());
        assert_eq!(
            (
                count(&store, "files"),
                count(&store, "embeddings"),
                count(&store, "free_slots")
            ),
            (2, 2, 0)
        );
    }

    #[test]
    fn changed_file_reuses_slots() {
        let mut store = Store::open(&temp_dir("reparts")).unwrap();
        write(
            &mut store,
            &[scan("a", vec![in_parts("song.mp3", 1, &[0, 25_000, 50_000])])],
        );
        write(&mut store, &[scan("a", vec![in_parts("song.mp3", 2, &[0, 25_000])])]);
        assert_eq!(count(&store, "embeddings"), 2);
        assert_eq!(count(&store, "free_slots"), 3);
        assert_eq!(store.vectors.next_slot(), 5);
        write(
            &mut store,
            &[scan("a", vec![in_parts("song.mp3", 3, &[0, 25_000, 50_000, 75_000])])],
        );
        assert_eq!((count(&store, "embeddings"), count(&store, "free_slots")), (4, 2));
        assert_eq!(store.vectors.next_slot(), 6);
    }

    #[test]
    fn forgets_missing_only_after_complete_scan() {
        let mut store = Store::open(&temp_dir("prune")).unwrap();
        write(&mut store, &[scan("a", vec![file("keep.jpg", 1), file("gone.jpg", 1)])]);

        let mut partial = scan("a", vec![file("keep.jpg", 1)]);
        partial.complete = false;
        write(&mut store, &[partial]);
        assert_eq!(count(&store, "files"), 2);

        write(&mut store, &[scan("a", vec![file("keep.jpg", 1)])]);
        assert_eq!(count(&store, "files"), 1);
        assert_eq!(count(&store, "free_slots"), 1);
    }

    #[test]
    fn remove_folder_frees_slots() {
        let mut store = Store::open(&temp_dir("remove")).unwrap();
        write(
            &mut store,
            &[
                scan("a", vec![file("1.jpg", 1), file("2.jpg", 1)]),
                scan("a/deeper", vec![file("3.jpg", 1)]),
                scan("b", vec![file("4.jpg", 1)]),
            ],
        );
        store.remove_path(&folder("a")).unwrap();
        assert_eq!(count(&store, "files"), 1);
        assert_eq!(count(&store, "embeddings"), 1);
        assert_eq!(count(&store, "free_slots"), 3);

        write(&mut store, &[scan("c", vec![file("5.jpg", 1), file("6.jpg", 1)])]);
        assert_eq!(store.vectors.next_slot(), 4);
        assert_eq!(count(&store, "free_slots"), 1);
    }

    #[test]
    fn counts_files_under_each_root() {
        let mut store = Store::open(&temp_dir("under")).unwrap();
        write(
            &mut store,
            &[
                scan("a", vec![file("1.jpg", 1), file("2.jpg", 1)]),
                scan("a/deeper", vec![file("3.jpg", 1)]),
                scan("b", vec![file("4.jpg", 1)]),
            ],
        );
        let roots = [
            folder("a"),
            folder("a/deeper"),
            folder("b/4.jpg"),
            folder("b/missing.jpg"),
            folder("none"),
        ];
        assert_eq!(store.files_under_each(&roots).unwrap(), vec![3, 1, 1, 0, 0]);
    }

    #[test]
    fn reopen_trims_unreferenced_vectors() {
        let dir = temp_dir("reopen");
        let mut store = Store::open(&dir).unwrap();
        write(&mut store, &[scan("a", vec![file("1.jpg", 1), file("2.jpg", 1)])]);
        store.vectors.write(&mut [(2, vectors::random_record())]).unwrap();
        assert_eq!(store.vectors.next_slot(), 3);
        drop(store);

        let store = Store::open(&dir).unwrap();
        assert_eq!(count(&store, "files"), 2);
        assert_eq!(store.vectors.next_slot(), 2);
    }

    #[test]
    fn refuses_newer_schema() {
        let dir = temp_dir("newer");
        {
            let conn = Connection::open(dir.join(DB_FILE)).unwrap();
            conn.execute_batch("PRAGMA user_version = 99").unwrap();
        }
        let before = fs::read(dir.join(DB_FILE)).unwrap();
        let error = Store::open(&dir).err().expect("a newer database is refused");
        assert_eq!(error.newer_version(), Some(99));
        assert!(error.to_string().contains("newer version of SeekGrain"), "{error}");
        assert_eq!(fs::read(dir.join(DB_FILE)).unwrap(), before);
        assert!(!dir.join(format!("{DB_FILE}-wal")).exists());
    }

    #[test]
    fn the_check_before_the_windows_reads_only() {
        let dir = temp_dir("check-readable");
        check_readable(&dir).expect("no database yet is fine");
        drop(Store::open(&dir).unwrap());
        check_readable(&dir).expect("a database of this version passes");

        let newer = temp_dir("check-readable-newer");
        Connection::open(newer.join(DB_FILE)).unwrap().execute_batch("PRAGMA user_version = 99").unwrap();
        let before = fs::read(newer.join(DB_FILE)).unwrap();
        assert_eq!(check_readable(&newer).err().and_then(|e| e.newer_version()), Some(99));
        assert_eq!(fs::read(newer.join(DB_FILE)).unwrap(), before);
        assert!(!newer.join(format!("{DB_FILE}-wal")).exists());

        let junk = temp_dir("check-readable-junk");
        let bytes: Vec<u8> = (1..=8192u32).map(|i| (i * 37 % 251) as u8).collect();
        fs::write(junk.join(DB_FILE), &bytes).unwrap();
        let error = check_readable(&junk).err().expect("not a database is refused");
        assert!(error.to_string().contains("not a database"), "{error}");
        assert_eq!(error.newer_version(), None);
        assert_eq!(fs::read(junk.join(DB_FILE)).unwrap(), bytes);
    }

    /// The length and a hash of the database and of each side file that is there (None: not there).
    fn files_of(dir: &Path) -> Vec<(String, Option<(usize, u64)>)> {
        use std::hash::{Hash, Hasher};
        ["", "-wal", "-shm", "-journal"]
            .iter()
            .map(|suffix| {
                let bytes = fs::read(dir.join(format!("{DB_FILE}{suffix}"))).ok();
                let digest = bytes.map(|bytes| {
                    let mut hasher = std::collections::hash_map::DefaultHasher::new();
                    bytes.hash(&mut hasher);
                    (bytes.len(), hasher.finish())
                });
                (suffix.to_string(), digest)
            })
            .collect()
    }

    /// A copy of `from`'s database as a crash would leave it: what `change` wrote is in the log only (no
    /// checkpoint ran), and the log is still beside the database.
    fn crashed_copy(tag: &str, change: &str) -> PathBuf {
        let from = temp_dir(&format!("{tag}-live"));
        drop(Store::open(&from).unwrap());
        let conn = Connection::open(from.join(DB_FILE)).unwrap();
        conn.execute_batch("PRAGMA wal_autocheckpoint = 0;").unwrap();
        conn.execute_batch(change).unwrap();
        let to = temp_dir(tag);
        for suffix in ["", "-wal"] {
            fs::copy(from.join(format!("{DB_FILE}{suffix}")), to.join(format!("{DB_FILE}{suffix}"))).unwrap();
        }
        drop(conn);
        assert!(fs::metadata(to.join(format!("{DB_FILE}-wal"))).unwrap().len() > 0, "the log holds the change");
        to
    }

    #[test]
    fn the_check_leaves_a_crash_log_as_it_is() {
        // This version's database: readable, and nothing changes.
        let dir = crashed_copy("check-crash-log", "INSERT OR REPLACE INTO meta (key, value) VALUES ('test', 'x');");
        let before = files_of(&dir);
        check_readable(&dir).expect("a database of this version passes");
        assert_eq!(files_of(&dir), before, "database and log untouched, no side file left");

        // A newer version, whose version itself is in the log only: seen through the log, and refused by the
        // check and by opening, with nothing changed either time.
        let newer = crashed_copy("check-crash-newer", "PRAGMA user_version = 99;");
        let before = files_of(&newer);
        assert_eq!(check_readable(&newer).err().and_then(|e| e.newer_version()), Some(99));
        assert_eq!(files_of(&newer), before);
        assert_eq!(Store::open(&newer).err().and_then(|e| e.newer_version()), Some(99));
        assert_eq!(files_of(&newer), before);
    }

    #[test]
    fn the_check_leaves_a_hot_journal_to_the_opening() {
        let from = temp_dir("check-hot-journal-live");
        {
            let conn = Connection::open(from.join(DB_FILE)).unwrap();
            conn.execute_batch(
                "PRAGMA journal_mode = DELETE; CREATE TABLE t (x BLOB); INSERT INTO t VALUES (zeroblob(100));",
            )
            .unwrap();
        }
        let conn = Connection::open(from.join(DB_FILE)).unwrap();
        // A tiny cache makes SQLite write changed pages into the database before the commit.
        conn.execute_batch("PRAGMA cache_size = 1; BEGIN; DELETE FROM t;").unwrap();
        for _ in 0..200 {
            conn.execute("INSERT INTO t VALUES (zeroblob(4000))", []).unwrap();
        }
        let dir = temp_dir("check-hot-journal");
        for suffix in ["", "-journal"] {
            fs::copy(from.join(format!("{DB_FILE}{suffix}")), dir.join(format!("{DB_FILE}{suffix}"))).unwrap();
        }
        drop(conn);
        assert!(fs::metadata(dir.join(format!("{DB_FILE}-journal"))).unwrap().len() > 0);
        let before = files_of(&dir);
        check_readable(&dir).expect("left to the opening, not refused");
        assert_eq!(files_of(&dir), before, "journal and database untouched");
        // The opening recovers it: the transaction the crash cut off is rolled back.
        let rows: i64 = Connection::open(dir.join(DB_FILE))
            .unwrap()
            .query_row("SELECT COUNT(*) FROM t", [], |r| r.get(0))
            .unwrap();
        assert_eq!(rows, 1);
    }

    #[test]
    fn the_look_leaves_side_files_another_connection_has_open() {
        let dir = temp_dir("look-held-sides");
        drop(Store::open(&dir).unwrap());
        let path = dir.join(DB_FILE);
        let held = Connection::open(&path).unwrap();
        held.execute_batch("PRAGMA wal_autocheckpoint = 0; INSERT OR REPLACE INTO meta (key, value) VALUES ('a', '1');")
            .unwrap();
        assert!(fs::metadata(side_file(&path, "-wal")).unwrap().len() > 0);
        leave_no_trace(&path, SidesBefore { wal: false, shm: false });
        assert!(side_file(&path, "-wal").exists() && side_file(&path, "-shm").exists());

        // An emptied log, still open: the case "empty, so the look made it" would have taken.
        held.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(())).unwrap();
        assert_eq!(fs::metadata(side_file(&path, "-wal")).unwrap().len(), 0);
        leave_no_trace(&path, SidesBefore { wal: false, shm: false });
        assert!(side_file(&path, "-wal").exists() && side_file(&path, "-shm").exists());

        held.execute("INSERT OR REPLACE INTO meta (key, value) VALUES ('b', '2')", []).unwrap();
        drop(held);
        let again = Connection::open(&path).unwrap();
        let kept: i64 = again.query_row("SELECT COUNT(*) FROM meta WHERE key IN ('a', 'b')", [], |r| r.get(0)).unwrap();
        assert_eq!(kept, 2);
        assert_eq!(again.query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0)).unwrap(), "ok");
    }

    #[test]
    fn the_cleanup_removes_only_what_the_look_made() {
        let dir = temp_dir("look-cleanup");
        let path = dir.join(DB_FILE);
        fs::write(&path, b"").unwrap();
        let write_side = |suffix: &str, bytes: &[u8]| fs::write(side_file(&path, suffix), bytes).unwrap();

        write_side("-wal", b"");
        write_side("-shm", &[0u8; 64]);
        leave_no_trace(&path, SidesBefore { wal: false, shm: false });
        assert!(!side_file(&path, "-wal").exists() && !side_file(&path, "-shm").exists());

        write_side("-wal", b"frames");
        write_side("-shm", &[0u8; 64]);
        leave_no_trace(&path, SidesBefore { wal: false, shm: false });
        assert!(side_file(&path, "-wal").exists(), "a log with frames is someone else's");
        assert!(side_file(&path, "-shm").exists(), "and so is the index of that log");

        fs::write(side_file(&path, "-wal"), b"").unwrap();
        leave_no_trace(&path, SidesBefore { wal: true, shm: true });
        assert!(side_file(&path, "-wal").exists() && side_file(&path, "-shm").exists(), "there before");

        fs::remove_file(side_file(&path, "-wal")).unwrap();
        fs::remove_file(side_file(&path, "-shm")).unwrap();
        write_side("-journal", b"");
        leave_no_trace(&path, SidesBefore { wal: false, shm: false });
        assert!(side_file(&path, "-journal").exists(), "a journal is never removed");
    }

    #[test]
    fn a_refused_opening_leaves_the_log() {
        let newer = crashed_copy("open-refused-log", "PRAGMA user_version = 99;");
        let before = files_of(&newer);
        let error = open_checked(&newer.join(DB_FILE)).err().expect("a newer database is refused");
        assert_eq!(error.newer_version(), Some(99));
        assert_eq!(files_of(&newer), before, "database, log and side files as they were");

        // This version's database with a crash log: the same connection is used, and checkpoints as usual.
        let dir = crashed_copy("open-checked-log", "INSERT OR REPLACE INTO meta (key, value) VALUES ('wal-test', 'x');");
        drop(open_checked(&dir.join(DB_FILE)).unwrap().0);
        assert!(!dir.join(format!("{DB_FILE}-wal")).exists(), "the log was copied in on closing");
        let value: String = Connection::open(dir.join(DB_FILE))
            .unwrap()
            .query_row("SELECT value FROM meta WHERE key = 'wal-test'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(value, "x");
    }

    #[test]
    fn a_hot_journal_on_a_newer_database_is_recovered_then_refused() {
        let from = temp_dir("newer-hot-journal-live");
        {
            let conn = Connection::open(from.join(DB_FILE)).unwrap();
            conn.execute_batch(
                "PRAGMA journal_mode = DELETE; CREATE TABLE t (x BLOB); INSERT INTO t VALUES (zeroblob(100)); \
                 PRAGMA user_version = 99;",
            )
            .unwrap();
        }
        let conn = Connection::open(from.join(DB_FILE)).unwrap();
        conn.execute_batch("PRAGMA cache_size = 1; BEGIN; DELETE FROM t;").unwrap();
        for _ in 0..200 {
            conn.execute("INSERT INTO t VALUES (zeroblob(4000))", []).unwrap();
        }
        let dir = temp_dir("newer-hot-journal");
        for suffix in ["", "-journal"] {
            fs::copy(from.join(format!("{DB_FILE}{suffix}")), dir.join(format!("{DB_FILE}{suffix}"))).unwrap();
        }
        drop(conn);
        let before = files_of(&dir);
        check_readable(&dir).expect("left to the opening");
        assert_eq!(files_of(&dir), before);
        assert_eq!(Store::open(&dir).err().and_then(|e| e.newer_version()), Some(99));
        let conn = Connection::open(dir.join(DB_FILE)).unwrap();
        assert_eq!(conn.query_row("SELECT COUNT(*) FROM t", [], |r| r.get::<_, i64>(0)).unwrap(), 1);
        assert_eq!(conn.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0)).unwrap(), 99);
        assert_eq!(conn.query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0)).unwrap(), "ok");
    }

    #[test]
    fn the_check_on_a_first_start_makes_nothing() {
        let dir = temp_dir("check-first-start");
        check_readable(&dir).expect("no database yet is fine");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
    }

    fn pointing(x: f32, y: f32) -> Record {
        let mut output = vec![0.0; DIMS];
        output[0] = x;
        output[1] = y;
        vectors::record_from(&output).unwrap()
    }

    fn found_as(name: &str, category: Category, modified_ms: i64, vector: Record) -> ScannedFile {
        ScannedFile {
            failure: None,
            category,
            vectors: vec![Located {
                locator: 0,
                record: vector,
            }],
            ..file(name, modified_ms)
        }
    }

    fn names(hits: &[Hit]) -> Vec<&str> {
        hits.iter()
            .map(|hit| hit.path.file_name().unwrap().to_str().unwrap())
            .collect()
    }

    const EVERYTHING: Filter = Filter {
        category: None,
        from_ms: None,
        to_ms: None,
        code: CodeFilter::NONE,
    };

    fn top(store: &mut Store, query: &Record, filter: Filter, limit: usize) -> Result<Vec<Hit>> {
        let ranked = store.rank(query, filter, &HashMap::new())?.files;
        store.hits(&ranked[..limit.min(ranked.len())])
    }

    #[test]
    fn search_orders_by_similarity() {
        let mut store = Store::open(&temp_dir("search-order")).unwrap();
        write(
            &mut store,
            &[
                scan(
                    "a",
                    vec![found_as("opposite.jpg", Category::Image, 1, pointing(-1.0, 0.0))],
                ),
                scan(
                    "b",
                    vec![
                        found_as("same.jpg", Category::Image, 1, pointing(1.0, 0.0)),
                        found_as("unrelated.jpg", Category::Image, 1, pointing(0.0, 1.0)),
                        found_as("near.jpg", Category::Image, 1, pointing(3.0, 1.0)),
                    ],
                ),
            ],
        );
        let hits = top(&mut store, &pointing(1.0, 0.0), EVERYTHING, 10).unwrap();
        assert_eq!(names(&hits), ["same.jpg", "near.jpg", "unrelated.jpg", "opposite.jpg"]);
        assert!(
            (hits[0].score - 1.0).abs() < 1e-2 && (hits[3].score + 1.0).abs() < 1e-2,
            "{hits:?}"
        );
        assert_eq!(hits[0].path, folder("b").join("same.jpg"));
        assert_eq!((hits[0].folder.as_str(), hits[3].folder.as_str()), ("b", "a"));
        assert_eq!(
            (hits[0].category, hits[0].modified_ms, hits[0].size),
            (Category::Image, 1, 100)
        );
    }

    #[test]
    fn small_gallery_preserves_ocr_and_filename_matches_when_meaning_wins() {
        let mut store = Store::open(&temp_dir("small-gallery-words")).unwrap();
        let image = |name: &str, x| found_as(name, Category::Image, 1, pointing(x, 1.0));
        let mut files: Vec<_> = (0..12).map(|i| image(&format!("background-{i}.jpg"), 0.0)).collect();
        files.push(ScannedFile { words: Some("tax receipt".into()), ..image("scan.jpg", 0.5) });
        files.push(image("tax receipt copy.jpg", 0.4));
        files.push(image("unrelated.jpg", 0.6));
        write(&mut store, &[scan("gallery", files)]);

        let query = pointing(1.0, 0.0);
        for text in ["receipt", "tax receipt"] {
            let mut exact = store.exact(text, EVERYTHING).unwrap();
            assert_eq!(exact.len(), 1);
            assert!(exact[0].1); // OCR
            let named = store.named(text, EVERYTHING).unwrap();
            assert_eq!(named.len(), 1);
            assert_ne!(exact[0].0, named[0]);
            exact.push((named[0], false));
            let matched: Vec<_> = exact.iter().map(|&(file, _)| file).collect();
            let phrase = if words::terms(text).len() == 1 { matched.clone() } else { store.phrase(text, EVERYTHING).unwrap() };
            let margins = words::margins(&exact, &phrase);
            // The content phrase index does not include filenames. The all-terms filename
            // match survives the word matcher's floor even with a negative margin.
            assert_eq!(margins[&named[0]] < 0.0, text == "tax receipt");
            let ranked = store.rank(&query, EVERYTHING, &margins).unwrap();
            for id in &matched {
                assert_eq!(ranked.reasons[id], relevance::Reason::Meaning);
            }
            let gallery = store.rank_for(&query, None, EVERYTHING, &margins, Some(&HashSet::new())).unwrap();
            assert_eq!((gallery.close, gallery.nearest), (2, 0));
            assert_eq!(names(&store.hits(&gallery.files[..2]).unwrap()), ["scan.jpg", "tax receipt copy.jpg"]);
            for id in &matched {
                assert_eq!(gallery.reasons[id], relevance::Reason::Words);
            }
        }
        let no_words = store.rank_for(&query, None, EVERYTHING, &HashMap::new(), Some(&HashSet::new())).unwrap();
        assert_eq!((no_words.close, no_words.nearest), (0, 0));
    }

    #[test]
    fn multi_vector_file_listed_once() {
        let mut store = Store::open(&temp_dir("search-parts")).unwrap();
        let song = ScannedFile {
            failure: None,
            category: Category::Audio,
            vectors: vec![
                Located {
                    locator: 0,
                    record: pointing(0.0, 1.0),
                },
                Located {
                    locator: 25_000,
                    record: pointing(1.0, 0.0),
                },
                Located {
                    locator: 50_000,
                    record: pointing(1.0, 1.0),
                },
            ],
            ..file("song.mp3", 1)
        };
        write(
            &mut store,
            &[scan(
                "a",
                vec![song, found_as("between.jpg", Category::Image, 1, pointing(5.0, 1.0))],
            )],
        );
        let hits = top(&mut store, &pointing(1.0, 0.0), EVERYTHING, 10).unwrap();
        assert_eq!(names(&hits), ["song.mp3", "between.jpg"]);
        assert!((hits[0].score - 1.0).abs() < 1e-2, "{}", hits[0].score);
    }

    fn numbered(from: usize, to: usize) -> Vec<ScannedFile> {
        (from..to).map(|i| file(&format!("f{i}.jpg"), 1)).collect()
    }

    fn vector_file_bytes(dir: &Path) -> u64 {
        fs::metadata(vectors_path(dir)).unwrap().len()
    }

    #[test]
    fn compaction_moves_tail_vectors() {
        let dir = temp_dir("compact");
        let mut store = Store::open(&dir).unwrap();
        write(&mut store, &[scan("a", numbered(0, 40))]);
        write(&mut store, &[scan("a", numbered(30, 40))]);
        assert_eq!((count(&store, "embeddings"), count(&store, "free_slots")), (10, 30));
        let before: Vec<_> = (30..40)
            .map(|i| store.vectors.read(slot_of(&store, "a", &format!("f{i}.jpg"))).unwrap())
            .collect();
        let long = vector_file_bytes(&dir);

        let mut steps = 0;
        while let Some(copied) = store.begin_compaction(8).unwrap() {
            copied.flush().unwrap();
            assert!(store.finish_compaction(copied).unwrap() > 0);
            steps += 1;
            assert!(steps < 100);
        }
        assert!(steps > 1, "in pieces: {steps}");
        assert_eq!(store.trim_vectors().unwrap(), 30);

        assert_eq!((count(&store, "embeddings"), count(&store, "free_slots")), (10, 0));
        assert_eq!(store.vectors.next_slot(), 10);
        assert_eq!(
            vector_file_bytes(&dir),
            vectors::HEADER_BYTES + 10 * vectors::RECORD_BYTES as u64
        );
        assert!(vector_file_bytes(&dir) < long);
        for (i, vector) in (30..40).zip(&before) {
            let slot = slot_of(&store, "a", &format!("f{i}.jpg"));
            assert!(slot < 10, "slot {slot}");
            assert_eq!(&store.vectors.read(slot).unwrap(), vector, "f{i}.jpg");
        }
        drop(store);
        let again = Store::open(&dir).unwrap();
        assert_eq!((count(&again, "embeddings"), again.vectors.next_slot()), (10, 10));
        assert_eq!(again.reclaimable().unwrap().free_slots, 0);
    }

    #[test]
    fn refinement_counts_follow_commits_removals_and_reused_ids() {
        let mut store = Store::open(&temp_dir("refine-counts")).unwrap();
        let row = |name, depth| ScannedFile { depth, ..file(name, 1) };
        let pending = |name| row(name, Depth::Shallow);
        let done = |dir, name| ScannedDir {
            complete: false,
            ..scan(dir, vec![row(name, Depth::Deepened)])
        };
        for _ in 0..3 {
            write(&mut store, &[
                scan("a", vec![pending("a.jpg"), pending("b.jpg")]),
                scan("b", vec![pending("c.jpg"), pending("d.jpg")]),
            ]);
            assert_eq!(store.refinement_counts().unwrap(), (4, 4));
            store.conn.execute_batch(&format!("BEGIN; UPDATE files SET embedded_with = {CONFIG_ID}; ROLLBACK;")).unwrap();
            assert_eq!(store.refinement_counts().unwrap(), (4, 4));
            write(&mut store, &[done("a", "a.jpg"), done("b", "c.jpg")]);
            assert_eq!(store.refinement_counts().unwrap(), (2, 4));
            store.remove_path(&folder("a")).unwrap();
            assert_eq!(store.refinement_counts().unwrap(), (1, 2));
            write(&mut store, &[done("a", "a.jpg"), done("b", "c.jpg")]);
            assert_eq!((count(&store, "files"), count(&store, "embeddings")), (2, 3));
            assert_eq!(store.refinement_counts().unwrap(), (1, 2));
            write(&mut store, &[done("b", "d.jpg")]);
            assert_eq!(store.refinement_counts().unwrap(), (0, 0));
            store.remove_path(&folder("b")).unwrap();
            assert_eq!(count(&store, "embeddings"), 0);
        }
    }

    #[test]
    fn shallow_files_stay_indexed_and_keep_their_vectors_when_deepened() {
        let dir = temp_dir("shallow");
        let mut store = Store::open(&dir).unwrap();
        let video = |depth: Depth, locators: &[u64]| ScannedFile {
            failure: None,
            category: Category::Video,
            depth,
            ..in_parts("clip.mp4", 1, locators)
        };
        write(&mut store, &[scan("films", vec![video(Depth::Shallow, &[1, 2])])]);
        assert!(!store.has_stale_files().unwrap());
        assert_eq!(store.shallow_count().unwrap(), 1);
        assert_eq!(
            store.shallow_files(10).unwrap(),
            vec![(folder("films").join("clip.mp4"), Category::Video)]
        );
        assert!(
            store
                .changes(&scan("films", vec![video(Depth::Full, &[])]))
                .unwrap()
                .changed
                .is_empty()
        );

        write(&mut store, &[scan("films", vec![video(Depth::Full, &[])])]);
        assert_eq!((count(&store, "embeddings"), store.shallow_count().unwrap()), (2, 1));

        let deepened = ScannedDir {
            complete: false,
            ..scan("films", vec![video(Depth::Deepened, &[10, 20, 30])])
        };
        write(&mut store, &[deepened]);
        assert_eq!((count(&store, "embeddings"), store.shallow_count().unwrap()), (5, 0));
        assert!(!store.has_stale_files().unwrap());
    }

    #[test]
    fn deepening_a_picture_reads_its_words_and_keeps_its_vector() {
        let dir = temp_dir("shallow-picture");
        let mut store = Store::open(&dir).unwrap();
        store.read_pictures_if(|| true);
        let shallow = ScannedFile {
            failure: None,
            depth: Depth::Shallow,
            ..file("cat.jpg", 1)
        };
        write(&mut store, &[scan("pets", vec![shallow])]);
        assert!(!store.has_stale_files().unwrap());
        assert!(
            store
                .changes(&scan("pets", vec![file("cat.jpg", 1)]))
                .unwrap()
                .changed
                .is_empty()
        );

        let read = ScannedFile {
            failure: None,
            depth: Depth::Deepened,
            words_only: true,
            words: Some("a cat on a sofa".into()),
            vectors: Vec::new(),
            ..file("cat.jpg", 1)
        };
        write(
            &mut store,
            &[ScannedDir {
                complete: false,
                ..scan("pets", vec![read])
            }],
        );
        let read_with: i64 = store
            .conn
            .query_row("SELECT read_with FROM files", [], |r| r.get(0))
            .unwrap();
        assert_eq!(
            (count(&store, "embeddings"), store.shallow_count().unwrap(), read_with),
            (1, 0, i64::from(WORDS_ID))
        );
        assert!(!store.has_stale_files().unwrap());
    }
    #[test]
    fn deepening_a_document_keeps_its_overview() {
        let dir = temp_dir("shallow-document");
        let mut store = Store::open(&dir).unwrap();
        let paper = |depth: Depth, locators: &[u64]| ScannedFile {
            failure: None,
            category: Category::Document,
            depth,
            ..in_parts("paper.pdf", 1, locators)
        };
        write(&mut store, &[scan("papers", vec![paper(Depth::Shallow, &[0])])]);
        let deepened = ScannedDir {
            complete: false,
            ..scan("papers", vec![paper(Depth::Deepened, &[1, 2, 3, 4, 5])])
        };
        write(&mut store, &[deepened]);
        assert_eq!((count(&store, "embeddings"), store.shallow_count().unwrap()), (6, 0));
    }

    #[test]
    fn a_video_is_scored_by_its_frames_not_its_overview() {
        let dir = temp_dir("video-overview");
        let mut store = Store::open(&dir).unwrap();
        let query = vectors::random_record();
        let frame = vectors::random_record();
        let video = |name: &str, vectors: Vec<Located>| ScannedFile {
            failure: None,
            category: Category::Video,
            vectors,
            ..file(name, 1)
        };
        let overview = crate::embed::overview::OVERVIEW;
        write(
            &mut store,
            &[scan(
                "videos",
                vec![
                    video("framed.mp4", vec![Located { locator: 0, record: frame }, Located { locator: overview, record: query }]),
                    video("sheet_only.mp4", vec![Located { locator: overview, record: query }]),
                ],
            )],
        );
        let ranked = store.rank(&query, Filter::default(), &HashMap::new()).unwrap();
        let score_of = |name: &str| {
            let (id, _) = store.file_at(&folder("videos").join(name)).unwrap().unwrap();
            ranked.files.iter().find(|(file, _)| *file == id).map(|&(_, score)| score)
        };
        let by_frame = vectors::similarity(&vectors::to_floats(&query), &frame);
        assert_eq!(score_of("framed.mp4"), Some(by_frame), "the overview decided the score");
        assert!(score_of("sheet_only.mp4").is_some_and(|score| score > 0.99), "a video with only an overview was dropped");
    }

    #[test]
    fn failures_are_kept_and_cleared() {
        let dir = temp_dir("failures");
        let mut store = Store::open(&dir).unwrap();
        let broken = ScannedFile {
            failure: Some("the picture is damaged or cut off (x)".into()),
            vectors: Vec::new(),
            ..file("broken.jpg", 1)
        };
        write(&mut store, &[scan("failed", vec![broken, file("fine.jpg", 1)])]);
        let path = folder("failed").join("broken.jpg");
        assert_eq!(store.failure(&path).unwrap().as_deref(), Some("the picture is damaged or cut off (x)"));
        assert_eq!(store.failure(&folder("failed").join("fine.jpg")).unwrap(), None);
        let (listed, total) = store.failures(10).unwrap();
        assert_eq!((listed, total), (vec![(path.clone(), "the picture is damaged or cut off (x)".to_owned())], 1));
        write(&mut store, &[scan("failed", vec![file("broken.jpg", 2), file("fine.jpg", 1)])]);
        assert_eq!(store.failure(&path).unwrap(), None);
        assert_eq!(count(&store, "failures"), 0);
    }

    #[test]
    fn purge_leaves_no_text_on_disk() {
        let dir = temp_dir("purge");
        let mut store = Store::open(&dir).unwrap();
        let canary = "CANARYQX7 金丝雀测试文字";
        let read = ScannedFile {
            failure: Some(format!("why {canary}")),
            words: Some(format!("words {canary}")),
            pages: vec![(1, format!("page {canary}"))],
            category: Category::Document,
            ..file("canaryqx7-name.pdf", 1)
        };
        write(&mut store, &[scan("canaryqx7-folder", vec![read])]);
        let on_disk = |needle: &[u8]| {
            fs::read_dir(&dir)
                .unwrap()
                .flatten()
                .filter(|entry| entry.path().is_file())
                .filter(|entry| fs::read(entry.path()).unwrap().windows(needle.len()).any(|w| w == needle))
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
        };
        let _ = store.conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()));
        assert!(!on_disk(b"CANARYQX7").is_empty() || !on_disk(b"canaryqx7").is_empty(), "the canary was written");
        store.purge_everything().unwrap();
        for needle in [&b"CANARYQX7"[..], b"canaryqx7", "金丝雀".as_bytes()] {
            assert_eq!(on_disk(needle), Vec::<String>::new(), "{:?} left", String::from_utf8_lossy(needle));
        }
    }

    #[test]
    fn an_existing_index_named_mesa_db_is_adopted() {
        let dir = temp_dir("adopt");
        {
            let mut store = Store::open(&dir).unwrap();
            write(&mut store, &[scan("kept-folder", vec![file("kept.txt", 7)])]);
        }
        fs::rename(dir.join(DB_FILE), dir.join(MESA_DB_FILE)).unwrap();
        {
            let conn = Connection::open(dir.join(MESA_DB_FILE)).unwrap();
            // Closing without the usual checkpoint leaves mesa.db-wal with the new pages, as a crash would.
            conn.set_db_config(rusqlite::config::DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, true).unwrap();
            conn.execute_batch("PRAGMA journal_mode = WAL; CREATE TABLE IF NOT EXISTS migration_probe (x); INSERT INTO migration_probe VALUES (1);")
                .unwrap();
        }
        assert!(fs::metadata(dir.join(format!("{MESA_DB_FILE}-wal"))).is_ok_and(|log| log.len() > 0));
        let store = Store::open(&dir).unwrap();
        assert!(dir.join(DB_FILE).exists());
        assert!(!dir.join(MESA_DB_FILE).exists());
        assert_eq!(store.counts().files(), 1);
        let probe: i64 = store.conn.query_row("SELECT COUNT(*) FROM migration_probe", [], |r| r.get(0)).unwrap();
        assert_eq!(probe, 1, "what was still in the old log was kept");
    }

    #[test]
    fn an_index_redoes_only_what_its_identity_change_touches() {
        let dir = temp_dir("identity");
        let embedded = |store: &Store, name: &str| -> i64 {
            store
                .conn
                .query_row("SELECT embedded_with FROM files WHERE name = ?1", [name], |r| r.get(0))
                .unwrap()
        };
        let read = |store: &Store, name: &str| -> i64 {
            store.conn.query_row("SELECT read_with FROM files WHERE name = ?1", [name], |r| r.get(0)).unwrap()
        };
        let names = ["clip.mp4", "song.mp3", "note.txt", "photo.jpg"];
        {
            let mut store = Store::open(&dir).unwrap();
            let kinds = [Category::Video, Category::Audio, Category::Document, Category::Image];
            let files = names
                .iter()
                .zip(kinds)
                .map(|(name, category)| ScannedFile {
                    category,
                    ..file(name, 5)
                })
                .collect();
            write(&mut store, &[scan("media", files)]);
            for name in names {
                assert_eq!(embedded(&store, name), i64::from(CONFIG_ID), "{name}");
            }
            store.conn.execute("DELETE FROM meta WHERE key LIKE 'identity:%'", []).unwrap();
        }
        {
            let store = Store::open(&dir).unwrap();
            assert_eq!(embedded(&store, "clip.mp4"), 0, "the video is embedded again");
            for name in ["song.mp3", "note.txt", "photo.jpg"] {
                assert_eq!(embedded(&store, name), i64::from(CONFIG_ID), "{name} is left alone");
            }
            assert!(store.has_stale_files().unwrap());
            let recorded: i64 = store
                .conn
                .query_row("SELECT COUNT(*) FROM meta WHERE key LIKE 'identity:%'", [], |r| r.get(0))
                .unwrap();
            assert_eq!(recorded as usize, identity().len());
            // Another OCR model: only words are read again.
            store.conn.execute("UPDATE meta SET value = 'older ocr' WHERE key = 'identity:ocr'", []).unwrap();
            store.conn.execute("UPDATE files SET embedded_with = ?1, read_with = ?2", [CONFIG_ID, WORDS_ID]).unwrap();
        }
        {
            let store = Store::open(&dir).unwrap();
            assert_eq!(read(&store, "photo.jpg"), 0, "the picture's words are read again");
            assert_eq!(read(&store, "song.mp3"), i64::from(WORDS_ID), "a sound has no OCR");
            for name in names {
                assert_eq!(embedded(&store, name), i64::from(CONFIG_ID), "{name}: vectors kept");
            }
            // Other dimensions: every vector goes.
            store.conn.execute("UPDATE meta SET value = 'configuration 2; 768 dimensions; f16' WHERE key = 'identity:vectors'", []).unwrap();
        }
        {
            let store = Store::open(&dir).unwrap();
            for name in names {
                assert_eq!(embedded(&store, name), 0, "{name}");
            }
            let vectors: i64 = store.conn.query_row("SELECT COUNT(*) FROM embeddings", [], |r| r.get(0)).unwrap();
            assert_eq!(vectors, 0);
            assert_eq!(store.vectors.next_slot(), 0);
        }
        {
            // Opening again with nothing changed redoes nothing more.
            let mut conn = Connection::open(dir.join(DB_FILE)).unwrap();
            assert!(reconcile_identity(&mut conn, &identity()).unwrap().is_empty());
        }
    }

    #[test]
    fn purge_waits_for_a_reader_and_reports_a_log_it_could_not_cut() {
        let dir = temp_dir("purge-busy");
        let mut store = Store::open(&dir).unwrap();
        write(&mut store, &[scan("busy-folder", vec![file("busyfile.txt", 1)])]);
        let wal = dir.join(format!("{}-wal", DB_FILE));
        let other = Connection::open(dir.join(DB_FILE)).unwrap();
        // A reader that lets go after a moment: the purge waits and then cuts the log.
        other.execute_batch("BEGIN; SELECT COUNT(*) FROM files;").unwrap();
        let let_go = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(300));
            other.execute_batch("COMMIT;").unwrap();
            other
        });
        store.purge_everything().unwrap();
        assert_eq!(fs::metadata(&wal).map_or(0, |m| m.len()), 0);
        let other = let_go.join().unwrap();
        // A reader that never lets go: the cut fails and says so.
        write(&mut store, &[scan("busy-folder", vec![file("again.txt", 1)])]);
        other.execute_batch("BEGIN; SELECT COUNT(*) FROM files;").unwrap();
        assert!(store.truncate_log().is_err());
        other.execute_batch("COMMIT;").unwrap();
        assert!(store.truncate_log().is_ok());
    }

    #[test]
    fn an_older_index_is_migrated_not_mixed() {
        let dir = temp_dir("migrate");
        {
            let conn = Connection::open(dir.join(DB_FILE)).unwrap();
            conn.execute_batch(&format!("PRAGMA auto_vacuum = INCREMENTAL; BEGIN; {SCHEMA} PRAGMA user_version = 1; COMMIT;"))
                .unwrap();
            conn.execute("INSERT INTO embedding_configs (id, model, dims, dtype) VALUES (1, 'old', 256, 'f16')", [])
                .unwrap();
            conn.execute("INSERT INTO embeddings (config_id, slot, file_id, locator) VALUES (1, 0, 1, 0)", [])
                .unwrap_or_default();
        }
        fs::write(dir.join("vectors-1.bin"), [0u8; 64]).unwrap();
        let store = Store::open(&dir).unwrap();
        let version: i64 = store.conn.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        assert_eq!(version, MIGRATIONS.len() as i64);
        assert_eq!(count(&store, "failures"), 0);
        let old: i64 = store
            .conn
            .query_row("SELECT COUNT(*) FROM embeddings WHERE config_id = 1", [], |r| r.get(0))
            .unwrap();
        assert_eq!(old, 0);
        assert!(!dir.join("vectors-1.bin").exists());
    }
}
