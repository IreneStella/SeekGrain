//! Executed under the instance lock, before creating the index worker or serving queries.
use super::*;
use crate::{
    access,
    embed::{Embedder, Item, Outcome, profiles::Pair},
};
fn read_pair(conn: &Connection, key: &str) -> Result<Option<Pair>> {
    let json: Option<String> = conn
        .query_row("SELECT value FROM meta WHERE key=?1", [key], |r| r.get(0))
        .optional()?;
    json.map(|s| {
        serde_json::from_str::<Pair>(&s)
            .ok()
            .filter(Pair::valid)
            .ok_or_else(|| Error::Io(io::Error::other("Invalid model selection. Index left intact.")))
    })
    .transpose()
}
pub(super) fn initialize_high_precision(conn: &mut Connection) -> Result<()> {
    let pair = Pair::high();
    let tx = conn.transaction()?;
    if tx.query_row("SELECT EXISTS(SELECT 1 FROM files)", [], |r| r.get::<_, bool>(0))? {
        return Err(io::Error::other("Refusing to initialize an existing index").into());
    }
    tx.execute("INSERT INTO meta VALUES ('active-pair',?1)", [serde_json::to_string(&pair).unwrap()])?;
    tx.execute("INSERT INTO meta VALUES ('identity:model',?1)", [pair.identity()])?;
    tx.execute("UPDATE embedding_configs SET model=?1 WHERE id=?2", params![pair.name(), CONFIG_ID])?;
    tx.commit()?;
    Ok(())
}

pub(super) fn stored_pair(conn: &Connection) -> Result<Pair> {
    let active = read_pair(conn, "active-pair")?.unwrap_or_default();
    let identity: Option<String> = conn
        .query_row("SELECT value FROM meta WHERE key='identity:model'", [], |r| r.get(0))
        .optional()?;
    if identity.as_ref().is_some_and(|s| s != &active.identity()) || (identity.is_none() && active != Pair::default()) {
        return Err(io::Error::other("Index and model identity disagree. Automatic replacement refused.").into());
    }
    Ok(active)
}
// overview::of_reading returns the first image with its page number when
// a PDF has no text layer. A deep pass alone then lacks exactly that image.
fn needs_page_overview(expected: &[i64], deep: &[i64], pages: &embed::PageTexts) -> bool {
    !pages.is_empty()
        && expected.len() == deep.len() + 1
        && !expected.contains(&(embed::overview::OVERVIEW as i64))
        && deep
            .first()
            .is_some_and(|first| *first > 0 && expected.first() == Some(first))
        && &expected[1..] == deep
}

struct SwitchScope {
    rules: BTreeSet<PathBuf>,
    excluded: BTreeSet<PathBuf>,
    types: Categories,
    grants: access::Grants,
}
impl access::Scope for SwitchScope {
    fn grants(&self) -> &access::Grants {
        &self.grants
    }
    fn root_for(&self, p: &Path, _: access::Purpose) -> Option<PathBuf> {
        if crate::unindexable::is_unindexable(p)
            || !crate::rules::effective(&self.rules, p)
            || p.ancestors().any(|a| self.excluded.contains(a))
            || crate::privacy::is_sensitive(p)
            || !self
                .types
                .contains(crate::browse::category_of(&p.file_name()?.to_string_lossy())?)
        {
            return None;
        }
        p.ancestors().find(|a| self.rules.contains(*a)).map(PathBuf::from)
    }
}
impl Store {
    pub fn models(&self) -> Result<Pair> {
        stored_pair(&self.conn)
    }
    pub fn queue_models(&self, pair: &Pair) -> Result<()> {
        if !pair.valid() {
            return Err(io::Error::other("Invalid model hashes").into());
        }
        self.conn.execute(
            "INSERT OR REPLACE INTO meta VALUES ('pending-pair',?1)",
            [serde_json::to_string(pair).unwrap()],
        )?;
        Ok(())
    }
    // Consume the request before any expensive work. A killed process restarts on
    // the original pair. A committed transaction already names the new one.
    pub fn take_models(&self) -> Result<Option<Pair>> {
        let pending = read_pair(&self.conn, "pending-pair")?;
        if pending.is_some() {
            self.conn.execute("DELETE FROM meta WHERE key='pending-pair'", [])?;
        }
        Ok(pending)
    }
    pub fn switch(
        &mut self,
        pair: &Pair,
        engine: &dyn Embedder,
        progress: &(dyn Fn(usize, usize) -> bool + Sync),
    ) -> Result<()> {
        if *pair == self.models()? {
            return Ok(());
        }
        if !self.unfinished_jobs()?.is_empty() || self.shallow_count()? > 0 {
            return Err(io::Error::other("Index busy. Finish indexing before switching.").into());
        }
        let scope: Arc<dyn access::Scope> = Arc::new(SwitchScope {
            rules: self.load_rules()?,
            excluded: self.load_exclusions()?,
            types: self.indexed_types()?.unwrap_or(Categories::BEFORE_CODE),
            grants: Default::default(),
        });
        access::register(Arc::downgrade(&scope));
        let entries = self
            .conn
            .prepare(
                "SELECT id,dir_id,name,size,modified_ms FROM files
            WHERE EXISTS(SELECT 1 FROM embeddings WHERE file_id=files.id) ORDER BY id",
            )?
            .query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, i64>(3)? as u64,
                    r.get::<_, i64>(4)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let tx = self.conn.transaction()?;
        let cancel = || io::Error::other("Cancelled");
        let total = entries.len();
        if !progress(0, total) {
            return Err(cancel().into());
        }
        // Deliberately append, even when free slots exist. Until commit, every
        // old slot and all OCR, FTS and extracted text remain valid.
        for (n, (id, dir, name, bytes, modified)) in entries.into_iter().enumerate() {
            let path = dir_path(&tx, dir)?.join(name);
            let _pin = access::admit(&path, access::Purpose::Index)
                .map_err(|_| io::Error::other("Indexed file inaccessible or outside the permitted folders"))?;
            let unchanged = || {
                fs::metadata(&path).is_ok_and(|m| {
                    !crate::cloud::is_cloud_only(&m)
                        && m.len() == bytes
                        && m.modified()
                            .ok()
                            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                            .is_some_and(|t| t.as_millis() as i64 == modified)
                })
            };
            if !unchanged() {
                return Err(io::Error::other("File changed or unavailable. Refresh index first.").into());
            }
            let mut expected = tx
                .prepare_cached("SELECT locator FROM embeddings WHERE file_id=?1 ORDER BY locator")?
                .query_map([id], |r| r.get::<_, i64>(0))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            // The ordinary index keeps the first pass's overview in addition
            // to the second pass's pages, time slices or text passages.
            let overview = crate::embed::overview::OVERVIEW as i64;
            let mut vectors = Vec::new();
            let mut regenerated_pages = Vec::new();
            let mut rebuild = |shallow| -> Result<Vec<Located>> {
                let mut result = None;
                engine
                    .embed(
                        &[Item {
                            path: path.clone(),
                            words_only: false,
                            shallow,
                        }],
                        &|| !progress(n, total),
                        &mut |_, out| result = Some(out),
                    )
                    .map_err(|e| io::Error::other(e.0))?;
                if !progress(n, total) {
                    return Err(cancel().into());
                }
                match result {
                    Some(Outcome::Vectors(v, _, mut pages)) => {
                        if !shallow {
                            regenerated_pages.append(&mut pages);
                        }
                        Ok(v)
                    }
                    Some(Outcome::NoVector(reason)) => return Err(io::Error::other(reason).into()),
                    _ => return Err(io::Error::other("Could not regenerate all embeddings").into()),
                }
            };
            for shallow in [true, false] {
                if expected.iter().any(|&v| (v == overview) == shallow) {
                    vectors.extend(rebuild(shallow)?);
                }
            }
            let mut actual = vectors.iter().map(|v| v.locator as i64).collect::<Vec<_>>();
            actual.sort_unstable();
            expected.sort_unstable();
            if path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("pdf")) && expected.len() == actual.len() + 1
            {
                let pages = tx
                    .prepare_cached("SELECT page,text FROM page_texts WHERE file_id=?1 ORDER BY page")?
                    .query_map([id], |r| Ok((r.get::<_, i64>(0)? as u64, r.get::<_, String>(1)?)))?
                    .collect::<rusqlite::Result<embed::PageTexts>>()?;
                if needs_page_overview(&expected, &actual, &pages) {
                    let first = rebuild(true)?;
                    regenerated_pages.sort_unstable();
                    if regenerated_pages != pages || first.len() != 1 || first[0].locator as i64 != expected[0] {
                        return Err(io::Error::other("Scanned page coverage changed. Refresh index first.").into());
                    }
                    // Reproduce the first pass itself. Never duplicate a deep
                    // record to make the count match.
                    actual.insert(0, first[0].locator as i64);
                    vectors.splice(0..0, first);
                }
            }
            if !unchanged() || actual != expected || vectors.is_empty() {
                return Err(io::Error::other("File or segment coverage changed. Refresh index first.").into());
            }
            tx.execute("DELETE FROM embeddings WHERE file_id=?1", [id])?;
            let first = self.vectors.next_slot();
            let mut writes = Vec::new();
            for (i, v) in vectors.into_iter().enumerate() {
                let slot = first + i as u64;
                tx.prepare_cached("INSERT INTO embeddings VALUES (?1,?2,?3,?4)")?
                    .execute(params![CONFIG_ID, slot as i64, id, v.locator as i64])?;
                writes.push((slot, v.record));
            }
            self.vectors.write(&mut writes)?;
            if !progress(n + 1, total) {
                return Err(cancel().into());
            }
        }
        self.vectors.sync()?;
        tx.execute(
            "INSERT OR REPLACE INTO meta VALUES ('active-pair',?1)",
            [serde_json::to_string(pair).unwrap()],
        )?;
        tx.execute(
            "INSERT OR REPLACE INTO meta VALUES ('identity:model',?1)",
            [pair.identity()],
        )?;
        tx.execute(
            "UPDATE embedding_configs SET model=?1 WHERE id=?2",
            params![pair.name(), CONFIG_ID],
        )?;
        if !progress(total, total) {
            return Err(cancel().into());
        }
        // The regular janitor skips small files. Persist this obligation with
        // the new identity so repeated quick switches cannot strand old slots.
        tx.execute("INSERT OR REPLACE INTO meta VALUES ('model-cleanup','1')", [])?;
        #[cfg(test)]
        interrupt("pre-commit");
        tx.commit()?;
        #[cfg(test)]
        interrupt("post-commit");
        if let Err(e) = self.finish_model_cleanup() {
            // The new identity is already durable. Never report a rollback here.
            eprintln!("SeekGrain: deferred model cleanup: {e}");
        }
        Ok(())
    }

    pub(super) fn finish_model_cleanup(&mut self) -> Result<()> {
        if !self
            .conn
            .query_row("SELECT EXISTS(SELECT 1 FROM meta WHERE key='model-cleanup')", [], |r| {
                r.get::<_, bool>(0)
            })?
        {
            return Ok(());
        }
        // Scrub work normally lives in a temporary table. Reconstruct it
        // after a crash, including abandoned reservations healed on open.
        self.conn.execute(
            "INSERT OR IGNORE INTO temp.scrub_slots SELECT config_id,slot FROM free_slots WHERE config_id=?1",
            [CONFIG_ID],
        )?;
        self.scrub_freed_slots()?;
        #[cfg(test)]
        interrupt("scrubbed");
        while let Some(copy) = self.begin_compaction(256)? {
            copy.flush()?;
            #[cfg(test)]
            interrupt("copied");
            if self.finish_compaction(copy)? == 0 {
                return Err(io::Error::other("No progress reclaiming model slots").into());
            }
            #[cfg(test)]
            interrupt("remapped");
        }
        self.trim_vectors()?;
        self.conn.execute("DELETE FROM meta WHERE key='model-cleanup'", [])?;
        Ok(())
    }
}

#[cfg(test)]
fn interrupt(phase: &str) {
    if std::env::var("SEEKGRAIN_TEST_SWITCH_PHASE").as_deref() == Ok(phase) {
        std::process::exit(91);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::embed::testing::Everything;

    #[test]
    fn scanned_overview_only_repairs_one_missing_first_page_image() {
        let pages = vec![(1, "Orchard".to_string())];
        let deep = [1, 1, 2, 2, 3, 3];
        assert!(needs_page_overview(&[1, 1, 1, 2, 2, 3, 3], &deep, &pages));
        assert!(!needs_page_overview(&[1, 1, 2, 2, 2, 3, 3], &deep, &pages));
        assert!(!needs_page_overview(&[1, 1, 1, 2, 2, 3, 3], &deep, &vec![]));
        assert!(!needs_page_overview(&[1, 1, 1, 2, 2, 3, 4], &deep, &pages));
        assert!(!needs_page_overview(&deep, &deep, &pages));
    }

    fn seeded() -> (PathBuf, PathBuf, Store) {
        let dir = std::env::temp_dir().join(crate::embed::secret());
        let corpus = dir.join("corpus");
        fs::create_dir_all(&corpus).unwrap();
        let mut db = Store::open(&dir).unwrap();
        db.save_rules(&BTreeSet::from([corpus.clone()])).unwrap();
        db.set_indexed_types(Categories::of(&[Category::Document])).unwrap();
        let mut files = vec![];
        for name in ["one.txt", "two.txt"] {
            let p = corpus.join(name);
            fs::write(&p, b"local sample").unwrap();
            let m = fs::metadata(p).unwrap();
            files.push(ScannedFile {
                failure: None,
                name: name.to_string(),
                category: Category::Document,
                modified_ms: m
                    .modified()
                    .unwrap()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_millis() as i64,
                size: m.len(),
                vectors: vec![Located {
                    locator: 0,
                    record: crate::vectors::random_record(),
                }],
                words: Some("local sample".into()),
                pages: Vec::new(),
                words_only: false,
                depth: Depth::Full,
            });
        }
        db.write_scans(
            &[ScannedDir {
                cloud: Vec::new(),
                path: corpus.clone(),
                files,
                complete: true,
                subfolders: None,
            }],
            &|_| true,
            0,
        )
        .unwrap();
        (dir, corpus, db)
    }

    #[test]
    fn interrupted_switch_recovers_mapping_and_rank() {
        if let Ok(path) = std::env::var("SEEKGRAIN_TEST_SWITCH_CHILD") {
            let mut db = Store::open(&PathBuf::from(path)).unwrap();
            let pair = db.take_models().unwrap().unwrap();
            db.switch(&pair, &Everything, &|_, _| true).unwrap();
            panic!("missing interruption");
        }
        let (dir, _, mut db) = seeded();
        for phase in ["pre-commit", "post-commit", "scrubbed", "copied", "remapped"] {
            let prev = db.models().unwrap();
            let mut next = Pair::default();
            if next == prev {
                next.0[0] = "a".repeat(64);
            }
            db.queue_models(&next).unwrap();
            let before = fs::read(vectors_path(&dir)).unwrap();
            drop(db);
            let child = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "store::store_switch::tests::interrupted_switch_recovers_mapping_and_rank",
                ])
                .env("SEEKGRAIN_TEST_SWITCH_CHILD", &dir)
                .env("SEEKGRAIN_TEST_SWITCH_PHASE", phase)
                .status()
                .unwrap();
            assert_eq!(child.code(), Some(91));
            let raw = fs::read(vectors_path(&dir)).unwrap();
            db = Store::open(&dir).unwrap();
            let actual = db.models().unwrap();
            assert_eq!(actual, if phase == "pre-commit" { prev } else { next });
            let after = fs::read(vectors_path(&dir)).unwrap();
            assert_eq!(before.len(), after.len());
            if phase == "pre-commit" {
                assert_eq!(before, after);
            } else {
                assert_ne!(before, after);
            }
            assert_eq!(db.reclaimable().unwrap().free_slots, 0);
            assert_eq!(
                db.conn
                    .query_row("pragma quick_check", [], |r| r.get::<_, String>(0))
                    .unwrap(),
                "ok"
            );
            assert_eq!(
                db.conn
                    .query_row("select model from embedding_configs where id=2", [], |r| r
                        .get::<_, String>(0))
                    .unwrap(),
                actual.name()
            );
            for slot in 0..2 {
                let id = db
                    .conn
                    .query_row("SELECT file_id FROM embeddings WHERE slot=?1", [slot as i64], |r| {
                        r.get::<_, i64>(0)
                    })
                    .unwrap();
                let q = read_records(&mut db.vectors, [slot].into_iter()).unwrap()[&slot];
                let ranked = db
                    .rank(
                        &q,
                        Filter {
                            category: None,
                            from_ms: None,
                            to_ms: None,
                            code: Default::default(),
                        },
                        &HashMap::new(),
                    )
                    .unwrap();
                assert_eq!(ranked.files[0].0, id);
            }
            println!(
                "{} exit=91 before={} interrupted={} reopened={} active=2 free=0 rank=2/2 {}",
                phase,
                before.len(),
                raw.len(),
                after.len(),
                actual.identity()
            );
        }
        drop(db);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn refuses_busy_then_rolls_back_staged_vectors_and_commits_together() {
        let (dir, corpus, mut db) = seeded();
        let before = fs::read(vectors_path(&dir)).unwrap();
        let mut next = Pair::default();
        next.0[0] = "a".repeat(64);
        let j = db.add_job(&corpus).unwrap();
        assert!(
            db.switch(&next, &Everything, &|_, _| true)
                .unwrap_err()
                .to_string()
                .contains("Index busy")
        );
        db.finish_job(j).unwrap();
        db.queue_models(&next).unwrap();
        assert_eq!(db.take_models().unwrap(), Some(next.clone()));
        assert!(
            db.switch(&next, &Everything, &|n, _| n < 1)
                .unwrap_err()
                .to_string()
                .contains("Cancelled")
        );
        assert!(fs::metadata(vectors_path(&dir)).unwrap().len() > before.len() as u64);
        drop(db);
        let mut db = Store::open(&dir).unwrap();
        assert_eq!(db.take_models().unwrap(), None);
        assert_eq!(db.models().unwrap(), Pair::default());
        assert_eq!(fs::read(vectors_path(&dir)).unwrap(), before);
        db.switch(&next, &Everything, &|_, _| true).unwrap();
        drop(db);
        let mut db = Store::open(&dir).unwrap();
        assert_eq!(db.models().unwrap(), next);
        fs::write(corpus.join("two.txt"), b"changed").unwrap();
        assert!(
            db.switch(&Pair::default(), &Everything, &|_, _| true)
                .unwrap_err()
                .to_string()
                .contains("changed")
        );
        drop(db);
        assert_eq!(Store::open(&dir).unwrap().models().unwrap(), next);
        fs::remove_dir_all(dir).unwrap();
    }
}
