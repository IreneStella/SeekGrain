//! Immutable model selection for one process. Only hashes survive restart.
//! Model file paths never come from the WebView or the saved configuration.
use super::{
    Device, Embedder, Pipeline, gguf,
    llama::{self, Locations},
    model::{self, BF16, FILES, Group, OCR_FILES, Sources},
};
use crate::{index::Index, locale::text, store::Store};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::{self, Write},
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use tauri::State;
use tauri_plugin_dialog::DialogExt;
use windows::{Win32::Storage::FileSystem::MoveFileW, core::HSTRING};

const Q4: &str = "b4cbc2f1035be555f2a98fdf93fe707d5cca75c8b94a30841199ca6de2f465bb";
const MAX: u64 = 1_100_000_000;
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pair(pub [String; 2]);
impl Default for Pair {
    fn default() -> Self {
        Self(FILES.map(|f| f.sha256.to_owned()))
    }
}
fn digest(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}
impl Pair {
    pub fn valid(&self) -> bool {
        self.0.iter().all(|s| digest(s))
    }
    pub fn high() -> Self {
        Self(BF16.map(|f| f.sha256.to_owned()))
    }
    pub fn known(&self) -> bool {
        if self == &Self::high() {
            return true;
        }
        (self.0[0] == FILES[0].sha256 || self.0[0] == Q4) && self.0[1] == FILES[1].sha256
    }
    pub fn name(&self) -> String {
        if self == &Self::default() {
            return super::DEFAULT_MODEL_NAME.into();
        }
        super::DEFAULT_MODEL_NAME.replace(
            "Q8_0",
            if self == &Self::high() {
                "BF16 + BF16 projection"
            } else if self.known() {
                "Q4_K_M + Q8_0 projection"
            } else {
                "experimental GGUF"
            },
        )
    }
    pub fn identity(&self) -> String {
        // The same BF16 hashes could already have been imported as an
        // experimental pair. Preserve that on-disk key when promoting it.
        let name = if self == &Self::high() {
            super::DEFAULT_MODEL_NAME.replace("Q8_0", "experimental GGUF")
        } else {
            self.name()
        };
        // The persisted model key predates the display label. This revision
        // belongs to the vector format and is independent of the app version.
        const FORMAT_REVISION: u8 = 2;
        format!("{name} (SeekGrain R{FORMAT_REVISION}); {}", self.0.join("+"))
    }
}

// MoveFileW fails if the target already exists. A check followed by fs::rename
// could replace another file on Windows.
pub fn publish(src: &Path, dst: &Path) -> io::Result<()> {
    unsafe { MoveFileW(&HSTRING::from(src), &HSTRING::from(dst)) }.map_err(io::Error::from)
}
fn regular(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| {
        m.is_file() && m.file_attributes() & 0x400 == 0 && !crate::cloud::is_cloud_only(&m) && m.len() <= MAX
    })
}
fn pin(path: &Path) -> Result<File, String> {
    if !regular(path) {
        return Err("Missing, oversized, linked or non-local model file".into());
    }
    File::options()
        .read(true)
        .share_mode(1)
        .open(path)
        .map_err(|e| e.to_string())
}
pub fn checked(path: &Path, hash: &str) -> Result<File, String> {
    let file = pin(path)?;
    if model::sha256_of(path).map_err(|e| e.to_string())? != hash {
        return Err("SHA-256 mismatch. File preserved.".into());
    }
    Ok(file)
}
fn room(dir: &Path, n: u64) -> Result<(), String> {
    let bytes = n.saturating_add(128 << 20);
    if crate::index::free_space(dir).is_none_or(|v| v < bytes) {
        return Err(format!(
            "Insufficient or unknown disk space. Need {} MiB.",
            bytes.div_ceil(1 << 20)
        ));
    }
    Ok(())
}
fn keep(src: &Path, dst: &Path, hash: &str) -> Result<(), String> {
    let parent = dst.parent().ok_or("Missing destination")?;
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    if dst.try_exists().map_err(|e| e.to_string())? {
        return checked(dst, hash).map(drop);
    }
    let mut input = checked(src, hash)?;
    room(parent, input.metadata().map_err(|e| e.to_string())?.len())?;
    let temp = parent.join(format!(".import-{}", super::secret()));
    let mut out = File::create_new(&temp).map_err(|e| e.to_string())?;
    let result = (|| {
        io::copy(&mut input, &mut out)
            .and_then(|_| out.flush())
            .and_then(|_| out.sync_all())
            .map_err(|e| e.to_string())?;
        drop(out);
        checked(&temp, hash)?;
        publish(&temp, dst).map_err(|e| e.to_string())
    })();
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}

#[derive(Clone)]
pub struct Library {
    pub data: PathBuf,
    pub defaults: [PathBuf; 2],
    high: [PathBuf; 2],
    pub ocr: PathBuf,
    pub vault: PathBuf,
    pub active: Pair,
    pub resources: Option<PathBuf>,
}
fn safe_dir(path: &Path) -> Result<(), String> {
    if path.try_exists().map_err(|e| e.to_string())? {
        let m = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
        if !m.is_dir() || m.file_attributes() & 0x400 != 0 {
            return Err("Linked model directory refused".into());
        }
    }
    Ok(())
}
impl Library {
    pub fn open(data: &Path, resources: Option<&Path>, active: Pair) -> Result<Self, String> {
        let root = data.join("models");
        let base = root.join("embeddinggemma-2");
        let vault = root.join("managed");
        let ocr = crate::ocr::folder(data);
        for path in [&root, &base, &vault, &ocr, &vault.join("ocr")] {
            safe_dir(path)?;
        }
        let conflict = |dir: &Path, f: &model::ModelFile| {
            let p = dir.join(f.name);
            p.try_exists().unwrap_or(true) && checked(&p, f.sha256).is_err()
        };
        let mut defaults = [base.clone(), base.clone()];
        for (i, f) in FILES.iter().enumerate() {
            if conflict(&base, f) || (!base.join(f.name).exists() && vault.join(f.name).exists()) {
                defaults[i] = vault.clone()
            }
        }
        let high = BF16.map(|f| {
            // Prefer already verified imports, including previous recovery copies.
            for key in [format!("{}.gguf", f.sha256), format!("{}.recovered.gguf", f.sha256)] {
                let prior = vault.join(key);
                if checked(&prior, f.sha256).is_ok() {
                    return prior;
                }
            }
            if conflict(&base, &f) || (!base.join(f.name).exists() && vault.join(f.name).exists()) {
                vault.join(f.name)
            } else {
                base.join(f.name)
            }
        });
        let alt = vault.join("ocr");
        let ocr = if OCR_FILES.iter().any(|f| conflict(&ocr, f)) || alt.is_dir() {
            for f in OCR_FILES {
                let src = ocr.join(f.name);
                if checked(&src, f.sha256).is_ok() && !alt.join(f.name).exists() {
                    keep(&src, &alt.join(f.name), f.sha256)?
                }
            }
            alt
        } else {
            ocr
        };
        Ok(Self {
            data: data.into(),
            resources: resources.map(Path::to_path_buf),
            defaults,
            high,
            ocr,
            vault,
            active,
        })
    }
    fn path(&self, i: usize, hash: &str) -> PathBuf {
        if hash == FILES[i].sha256 {
            self.defaults[i].join(FILES[i].name)
        } else if hash == BF16[i].sha256 {
            self.high[i].clone()
        } else {
            let primary = self.vault.join(format!("{hash}.gguf"));
            let replacement = self.vault.join(format!("{hash}.recovered.gguf"));
            if (primary.exists() && checked(&primary, hash).is_err()) || (!primary.exists() && replacement.exists()) {
                replacement
            } else {
                primary
            }
        }
    }
    fn paths(&self, pair: &Pair) -> [PathBuf; 2] {
        std::array::from_fn(|i| self.path(i, &pair.0[i]))
    }
    fn locations(&self, pair: &Pair) -> Locations {
        let mut loc = Locations::new(&self.data, self.resources.as_deref());
        loc.selection = Some((pair.clone(), self.paths(pair)));
        loc
    }
    fn groups(&self, pair: &Pair) -> Vec<Group> {
        let mut groups = vec![Group {
            dir: self.ocr.clone(),
            files: OCR_FILES.to_vec(),
            sources: Sources {
                plain: String::new(),
                packed: Some(model::OCR_PACKED_SOURCE.into()),
            },
            optional: false,
        }];
        for (i, hash) in pair.0.iter().enumerate() {
            if let Some(f) = [FILES[i], BF16[i]].into_iter().find(|f| hash == f.sha256) {
                let path = self.path(i, hash);
                // Old hash-named imports are verified and pinned on load.
                if path.file_name().is_some_and(|n| n == f.name) {
                    groups.push(Group {
                        dir: path.parent().unwrap().to_owned(),
                        files: vec![f],
                        sources: Sources::ours(),
                        optional: false,
                    });
                }
            }
        }
        groups
    }
    pub fn pipeline(&self, pair: &Pair, device: Device, setup: bool) -> Arc<dyn Embedder> {
        let mut server = llama::LlamaServer::new(self.locations(pair));
        if setup {
            server = server.managed(self.groups(pair))
        }
        server.choose_device(device);
        let dir = self.ocr.clone();
        let ocr = crate::ocr::Lazy::new(dir.clone(), device == Device::Auto)
            .with_verifier(move || OCR_FILES.iter().map(|f| checked(&dir.join(f.name), f.sha256)).collect());
        Arc::new(Pipeline::new(server).reading_text(ocr))
    }
    fn verify_ocr(&self) -> Result<Vec<File>, String> {
        OCR_FILES
            .iter()
            .map(|f| checked(&self.ocr.join(f.name), f.sha256).map_err(|why| format!("OCR {}: {why}", f.name)))
            .collect()
    }
    fn verify(&self, pair: &Pair) -> Result<Vec<File>, String> {
        if !pair.valid() {
            return Err("Invalid model identifier".into());
        }
        self.paths(pair)
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let file = checked(p, &pair.0[i])
                    .map_err(|e| format!("{}: {e}", if i == 0 { "EmbeddingGemma 2" } else { "mmproj" }))?;
                let (slot, _) = gguf::inspect(&file)?;
                if slot != i {
                    return Err("Main model / projector mismatch".into());
                }
                Ok(file)
            })
            .collect()
    }
    fn import(&self, paths: Vec<PathBuf>) -> Result<Vec<Entry>, String> {
        let mut found = Vec::new();
        let mut total = 0;
        if paths.len() > 16 {
            return Err("Select at most 16 model files".into());
        }
        for p in paths {
            if crate::privacy::is_sensitive(&p) || !regular(&p) {
                return Err("Select local, regular, non-sensitive model files".into());
            }
            let f = pin(&p)?;
            let bytes = f.metadata().map_err(|e| e.to_string())?.len();
            total += bytes;
            if total > 3_000_000_000u64 {
                return Err("Select at most 3 GB per import".into());
            }
            let hash = model::sha256_of(&p).map_err(|e| e.to_string())?;
            if let Some(expected) = OCR_FILES.iter().find(|f| f.sha256 == hash) {
                let target = self.ocr.join(expected.name);
                let copied = !target.try_exists().map_err(|e| e.to_string())?;
                keep(&p, &target, &hash)?;
                found.push(Entry {
                    slot: 2,
                    hash,
                    kind: expected.name.into(),
                    bytes,
                    copied,
                });
            } else {
                let (slot, kind) =
                    gguf::inspect(&f).map_err(|e| format!("Expected fixed OCR SHA-256 or compatible GGUF. {e}"))?;
                let target = self.path(slot, &hash);
                let copied = !target.try_exists().map_err(|e| e.to_string())?;
                keep(&p, &target, &hash)?;
                found.push(Entry::new(slot, hash, kind, bytes, copied))
            }
        }
        Ok(found)
    }
    fn available(&self) -> Vec<Entry> {
        let mut entries = Vec::new();
        for (i, f) in FILES.iter().enumerate() {
            if checked(&self.path(i, f.sha256), f.sha256).is_ok() {
                entries.push(Entry::new(i, f.sha256.into(), 7, f.bytes, false))
            }
        }
        for (i, f) in BF16.iter().enumerate() {
            if checked(&self.high[i], f.sha256).is_ok() {
                entries.push(Entry::new(i, f.sha256.into(), 32, f.bytes, false))
            }
        }
        for item in fs::read_dir(&self.vault).into_iter().flatten().flatten().take(128) {
            let path = item.path();
            let Some(hash) = path
                .file_stem()
                .and_then(|s| s.to_str())
                .map(|s| s.trim_end_matches(".recovered"))
                .filter(|s| digest(s))
            else {
                continue;
            };
            if !BF16.iter().any(|f| f.sha256 == hash)
                && path.extension().is_some_and(|s| s == "gguf")
                && let Ok(file) = checked(&path, hash)
                && let Ok((slot, kind)) = gguf::inspect(&file)
            {
                if self.path(slot, hash) == path
                    && let Ok(m) = file.metadata()
                {
                    entries.push(Entry::new(slot, hash.into(), kind, m.len(), false))
                }
            }
        }
        entries
    }
}
#[derive(Serialize)]
pub struct Entry {
    slot: usize,
    hash: String,
    kind: String,
    bytes: u64,
    copied: bool,
}
impl Entry {
    fn new(slot: usize, hash: String, kind: u32, bytes: u64, copied: bool) -> Self {
        let kind = match kind {
            0 => "F32",
            1 => "F16",
            2 => "Q4_0",
            3 => "Q4_1",
            7 => "Q8_0",
            8 => "Q5_0",
            9 => "Q5_1",
            14 => "Q4_K_S",
            15 => "Q4_K_M",
            16 => "Q5_K_S",
            17 => "Q5_K_M",
            18 => "Q6_K",
            32 => "BF16",
            _ => "",
        };
        Self {
            slot,
            hash,
            bytes,
            copied,
            kind: if kind.is_empty() { "GGUF".into() } else { kind.into() },
        }
    }
}
pub struct ManagerState(pub Library, pub Mutex<Option<Pair>>, Mutex<Arc<model::ModelState>>);
impl ManagerState {
    pub fn new(lib: Library) -> Self {
        Self(lib, Mutex::new(None), Mutex::new(Arc::new(model::ModelState::new(model::ModelStatus::Ready))))
    }
}
#[derive(Serialize)]
pub struct Info {
    active: Pair,
    default: Pair,
    high: Pair,
    // Per pinned file: hash, installed bytes, remaining network and disk bytes.
    plan: Vec<(&'static str, u64, u64, u64)>,
    entries: Vec<Entry>,
    ocr: usize,
    fixed_bytes: [u64; 2],
    missing_ocr: Vec<(&'static str, u64)>,
    q4: &'static str,
}
#[tauri::command(async)]
pub fn model_library(state: State<'_, ManagerState>) -> Info {
    let lib = &state.0;
    let missing_ocr: Vec<_> = OCR_FILES
        .iter()
        .filter(|f| checked(&lib.ocr.join(f.name), f.sha256).is_err())
        .map(|f| (f.name, f.bytes))
        .collect();
    let entries = lib.available();
    let mut plan = Vec::new();
    for group in lib.groups(&Pair::default()).into_iter().chain(lib.groups(&Pair::high())) {
        for f in group.files {
            if plan.iter().any(|&(hash, _, _, _)| hash == f.sha256) { continue; }
            let valid = entries.iter().any(|e| e.hash == f.sha256)
                || (OCR_FILES.iter().any(|o| o.sha256 == f.sha256) && !missing_ocr.iter().any(|(n,_)| *n == f.name));
            let (net, disk) = if valid { (0,0) } else { model::remaining(&group.dir, &f) };
            plan.push((f.sha256, f.bytes, net, disk));
        }
    }
    for f in BF16 {
        if !plan.iter().any(|&(hash, _, _, _)| hash == f.sha256) {
            plan.push((f.sha256, f.bytes, 0, 0));
        }
    }
    Info {
        high: Pair::high(),
        plan,
        active: lib.active.clone(),
        default: Pair::default(),
        entries,
        ocr: OCR_FILES.len() - missing_ocr.len(),
        missing_ocr,
        fixed_bytes: FILES.map(|f| f.bytes),
        q4: Q4,
    }
}
#[tauri::command(async)]
pub fn import_models(
    window: tauri::WebviewWindow,
    folder: bool,
    state: State<'_, ManagerState>,
) -> Result<Vec<Entry>, String> {
    if window.label() != "main" {
        return Err("Main window only".into());
    }
    let _guard = state.1.try_lock().map_err(|_| "Model preparation busy")?;
    // Always start in the application's own model folder, never in shell history.
    let start = state.0.data.join("models");
    safe_dir(&start)?;
    fs::create_dir_all(&start).map_err(|e| e.to_string())?;
    let picker = window.dialog().file().set_parent(&window).set_directory(start);
    let paths = if folder {
        let Some(dir) = picker.blocking_pick_folder() else {
            return Ok(vec![]);
        };
        let root = dir.into_path().map_err(|e| e.to_string())?;
        if root.parent().is_none() || crate::privacy::is_sensitive(&root) {
            return Err("Choose a model folder".into());
        }
        safe_dir(&root)?;
        let mut files = Vec::new();
        for dir in [root.clone(), root.join("embeddinggemma-2"), root.join("ocr")] {
            if !dir.is_dir() {
                continue;
            }
            safe_dir(&dir)?;
            for entry in fs::read_dir(dir).map_err(|e| e.to_string())?.take(257) {
                let p = entry.map_err(|e| e.to_string())?.path();
                if p.extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("gguf") || e.eq_ignore_ascii_case("onnx"))
                {
                    files.push(p)
                }
            }
        }
        if files.is_empty() {
            return Err("No GGUF / ONNX files found in the selected model folder".into());
        }
        files
    } else {
        picker
            .add_filter("EmbeddingGemma 2 / OCR", &["gguf", "onnx"])
            .blocking_pick_files()
            .unwrap_or_default()
            .into_iter()
            .filter_map(|p| p.into_path().ok())
            .collect()
    };
    state.0.import(paths)
}
#[tauri::command(async)]
pub fn probe_models(state: State<'_, ManagerState>, pair: Pair, confirmed: bool) -> Result<(), String> {
    let mut guard = state.1.try_lock().map_err(|_| "Model preparation busy")?;
    *guard = None;
    if !pair.known() && !confirmed {
        return Err("Confirm experimental model provenance before probing".into());
    }
    let _files = state.0.verify(&pair)?;
    let _ocr = state.0.verify_ocr()?;
    llama::probe(&state.0.locations(&pair))?;
    *guard = Some(pair);
    Ok(())
}
#[tauri::command(async)]
pub fn apply_models(
    app: tauri::AppHandle,
    state: State<'_, ManagerState>,
    index: State<'_, Index>,
    pair: Pair,
) -> Result<(), String> {
    let mut verified = state.1.try_lock().map_err(|_| "Model preparation busy")?;
    if verified.as_ref() != Some(&pair) {
        return Err("Verify this pair first".into());
    }
    let _files = state.0.verify(&pair)?;
    let _ocr = state.0.verify_ocr()?;
    if pair != state.0.active {
        if index.progress().is_some() {
            return Err(text(
                "请等待索引完成后再切换。",
                "Wait for indexing to finish.",
                "インデックス作成の完了をお待ちください。",
                "請等待索引完成後再切換。",
                "請等待索引完成後再切換。",
            )
            .into());
        }
        space_for_switch(&state.0.data)?;
        trust(&pair, true)?;
        index.queue_models(&pair)?;
    } else {
        trust(&pair, true)?;
    }
    *verified = None;
    app.request_restart();
    Ok(())
}
fn space_for_switch(dir: &Path) -> Result<(), String> {
    let size = |file: &str| fs::metadata(dir.join(file)).map_or(0, |m| m.len());
    room(
        dir,
        size("vectors-2.bin")
            .saturating_add(size(crate::store::DB_FILE))
            .saturating_add(size("seekgrain.db-wal")),
    )
}

// A copied portable database cannot authorize unknown weights for another Windows account.
fn trust(pair: &Pair, save: bool) -> Result<(), String> {
    if pair.known() {
        return Ok(());
    }
    use winreg::{RegKey, enums::HKEY_CURRENT_USER};
    let root = RegKey::predef(HKEY_CURRENT_USER);
    let key = r"Software\seekgrain\ModelTrust";
    let name = pair.0.join("+");
    if save {
        root.create_subkey(key)
            .and_then(|(k, _)| k.set_value(&name, &1u32))
            .map_err(|e| e.to_string())?
    }
    if root.open_subkey(key).and_then(|k| k.get_value::<u32, _>(&name)).ok() != Some(1) {
        return Err("Experimental pair not approved for this Windows user. Verify the pair in Settings.".into());
    }
    Ok(())
}
pub(super) fn authorize(pair: &Pair) -> Result<(), String> {
    trust(pair, false)
}

pub fn startup(data: &Path, resources: Option<&Path>, device: Device) -> Result<Library, String> {
    let mut store = Store::open(data)?;
    let mut lib = Library::open(data, resources, store.models()?)?;
    if let Some(pair) = store.take_models()?
        && pair != lib.active
    {
        let result = super::switch_dialog::run(|report| {
            space_for_switch(data)?;
            authorize(&pair)?;
            let _pins = lib.verify(&pair)?;
            let _ocr = lib.verify_ocr()?;
            llama::probe(&lib.locations(&pair))?;
            let engine = lib.pipeline(&pair, device, false);
            // Exercise the requested backend (including its existing GPU/CPU gate)
            // even on an empty index.
            engine.embed_query("SeekGrain").map_err(|e| e.0)?;
            store.switch(&pair, engine.as_ref(), report).map_err(String::from)
        });
        if let Err(reason) = result {
            super::switch_dialog::failure(&reason);
        }
        lib.active = store.models()?;
    }
    Ok(lib)
}

#[tauri::command(async)]
pub fn model_transfer(state: State<'_, ManagerState>) -> model::ModelStatus {
    crate::index::lock(&state.2).get()
}

#[tauri::command(async)]
pub fn cancel_model_transfer(state: State<'_, ManagerState>) {
    crate::index::lock(&state.2).cancel();
}

#[tauri::command(async)]
pub fn complete_models(
    state: State<'_, ManagerState>,
    settings: State<'_, crate::settings::SettingsStore>,
    pair: Pair,
    approved: bool,
) -> Result<(), String> {
    let mut guard = state.1.try_lock().map_err(|_| "Model preparation busy")?;
    if !approved || !pair.valid() {
        return Err("Download approval required".into());
    }
    *guard = None;
    let progress = Arc::new(model::ModelState::new(model::ModelStatus::Verifying));
    *crate::index::lock(&state.2) = progress.clone();
    let groups = state.0.groups(&pair);
    // Historical UI indicator only. No startup or retry uses it to transfer files.
    settings.update(|s| s.model_download_approved = true).map_err(|e| e.to_string())?;
    let result = model::ensure_authorized(&groups, &progress, true);
    progress.set(match &result {
        Ok(()) => model::ModelStatus::Ready,
        Err(reason) => model::ModelStatus::Failed { reason: reason.clone(), setup: true },
    });
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn presets_keep_legacy_keys_and_select_only_their_pins() {
        let dir = std::env::temp_dir().join(super::super::secret());
        let lib = Library::open(&dir, None, Pair::default()).unwrap();
        for (pair, files, label) in [
            (Pair::default(), FILES, "Q8_0"),
            (Pair::high(), BF16, "experimental GGUF"),
        ] {
            assert!(pair.known());
            assert_eq!(pair.identity(), format!("{} (SeekGrain R{}); {}", super::super::DEFAULT_MODEL_NAME.replace("Q8_0",label),2,pair.0.join("+")));
            let pins: Vec<_> = lib.groups(&pair).into_iter().flat_map(|g| g.files).map(|f| f.sha256).collect();
            assert_eq!(pins, OCR_FILES.iter().chain(&files).map(|f| f.sha256).collect::<Vec<_>>());
        }
        let q4 = Pair([Q4.into(),FILES[1].sha256.into()]);
        assert!(q4.known());
        assert!(q4.identity().contains("Q4_K_M + Q8_0 projection"));
        // Imported hashes never become URLs. Only shared OCR and the selected fixed slot are eligible.
        let custom = Pair(["a".repeat(64), "b".repeat(64)]);
        assert_eq!(lib.groups(&custom).len(), 1);
        let mixed = lib.groups(&q4);
        assert_eq!(mixed.len(), 2);
        assert_eq!(mixed[0].sources.packed.as_deref(), Some(model::OCR_PACKED_SOURCE));
        assert!(mixed[0].sources.plain.is_empty());
        assert_eq!(mixed[1].files[0].sha256, FILES[1].sha256);
        assert_eq!(mixed[1].sources.packed_for(&mixed[1].files), Some(model::PACKED_SOURCE));
        for group in &lib.groups(&Pair::high())[1..] {
            assert_eq!(group.sources.plain, model::SOURCE);
            assert_eq!(group.sources.packed_for(&group.files), None);
        }
        assert!(!Pair([FILES[0].sha256.into(), BF16[1].sha256.into()]).known());
        assert!(!Pair([BF16[0].sha256.into(), FILES[1].sha256.into()]).known());
    }

    #[test]
    fn fixed_models_are_verified_before_reuse() {
        let dir = std::env::temp_dir().join(super::super::secret());
        fs::create_dir(&dir).unwrap();
        let base = dir.join("models/embeddinggemma-2");
        fs::create_dir_all(&base).unwrap();
        let original = base.join(FILES[0].name);
        fs::write(&original, b"user model").unwrap();
        let lib = Library::open(&dir, None, Pair::default()).unwrap();
        assert_ne!(lib.defaults[0], base);
        let target = dir.join("same-name");
        fs::write(&target, b"another file").unwrap();
        assert!(keep(&original, &target, &model::sha256_of(&original).unwrap()).is_err());
        assert!(publish(&original, &target).is_err());
        assert!(lib.import(vec![original.clone()]).is_err());
        assert!(lib.import(vec![]).unwrap().is_empty());
        assert_eq!(fs::read(original).unwrap(), b"user model");
        assert_eq!(fs::read(target).unwrap(), b"another file");
        assert!(room(&dir, u64::MAX).is_err());
    }

    #[test]
    fn actual_local_import() {
        let Some(fixtures) = std::env::var_os("SEEKGRAIN_MODEL_FIXTURES").map(PathBuf::from) else {
            return;
        };
        let dir = std::env::temp_dir().join(super::super::secret());
        fs::create_dir(&dir).unwrap();
        let lib = Library::open(&dir, None, Pair::default()).unwrap();
        let mut inputs = FILES
            .map(|f| fixtures.join("models/embeddinggemma-2").join(f.name))
            .to_vec();
        inputs.extend(OCR_FILES.map(|f| fixtures.join("models/ocr").join(f.name)));
        let renamed = dir.join("renamed.gguf");
        let q4 = fixtures.join("models/embeddinggemma-2/embeddinggemma-2.Q4_K_M.gguf");
        fs::copy(&q4, &renamed).unwrap();
        let first = lib.import(vec![inputs[1].clone()]).unwrap();
        assert_eq!(first[0].slot, 1);
        assert_eq!(lib.available().len(), 1);
        assert_eq!(lib.import(inputs.clone()).unwrap().len(), 5);
        let pins = lib.verify(&Pair::default()).unwrap();
        assert_eq!(lib.import(vec![renamed.clone()]).unwrap()[0].hash, Q4);
        assert_eq!(lib.available().len(), 3);
        let pair = Pair([Q4.into(), FILES[1].sha256.into()]);
        assert!(lib.verify(&pair).is_ok());
        assert!(!pair.identity().eq(&Pair::default().identity()));
        assert!(lib.verify(&Pair([pair.0[1].clone(), pair.0[0].clone()])).is_err());
        assert!(File::options().write(true).open(lib.paths(&pair)[1].clone()).is_err());
        drop(pins);
        fs::write(&lib.paths(&pair)[0], b"altered").unwrap();
        assert!(lib.verify(&pair).is_err());
        let damaged = lib.vault.join(format!("{Q4}.gguf"));
        assert!(lib.import(vec![renamed.clone()]).unwrap()[0].copied);
        assert!(!lib.import(vec![renamed.clone()]).unwrap()[0].copied);
        assert_eq!(fs::read(damaged).unwrap(), b"altered");
        assert!(lib.verify(&pair).is_ok());
        assert_eq!(lib.available().len(), 3);
        assert_eq!(model::sha256_of(&renamed).unwrap(), Q4);
        assert_eq!(model::sha256_of(&q4).unwrap(), Q4);
        for (p, f) in inputs.iter().zip(FILES.iter().chain(OCR_FILES.iter())) {
            assert_eq!(model::sha256_of(p).unwrap(), f.sha256)
        }
        fs::remove_dir_all(dir).unwrap();
    }
}
