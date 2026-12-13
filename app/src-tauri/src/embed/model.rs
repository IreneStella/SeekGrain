use std::{
    cell::Cell,
    fs::{self, File, OpenOptions},
    io::{self, BufReader, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::Mutex,
    thread,
    time::{Duration, Instant, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::llama::{PICTURE_MODEL, TEXT_MODEL};
use crate::index::lock;

mod download;

#[derive(Clone, Copy, Debug)]
pub struct ModelFile {
    pub name: &'static str,
    pub bytes: u64,
    pub sha256: &'static str,
    pub packed: Option<Packed>,
}

#[derive(Clone, Copy, Debug)]
pub struct Packed {
    pub piece: u64,
    pub sizes: &'static [u64],
}

impl Packed {
    fn offset(&self, piece: usize) -> u64 {
        self.sizes[..piece.min(self.sizes.len())].iter().sum()
    }

    fn bytes(&self) -> u64 {
        self.offset(self.sizes.len())
    }

    fn piece_of(&self, at: u64) -> usize {
        (at / self.piece) as usize
    }
}

pub const FILES: [ModelFile; 2] = [
    ModelFile {
        name: TEXT_MODEL,
        bytes: 309_855_456,
        sha256: "2188ac1deca4b77dffefd603c2776a9d76d9d74ec01841392982ebb840b09135",
        packed: Some(Packed {
            piece: PIECE,
            sizes: &[
                4_131_144, 13_895_274, 16_173_776, 16_174_008, 16_163_666, 16_153_952, 16_156_076, 16_136_581,
                16_135_957, 16_090_445, 12_956_457, 16_135_526, 16_124_531, 16_115_377, 16_111_047, 16_098_636,
                16_134_903, 16_136_134, 7_553_754,
            ],
        }),
    },
    ModelFile {
        name: PICTURE_MODEL,
        bytes: 554_821_056,
        sha256: "0531309472a6bc6f4b146c3736eee7795ec9db1903c25490d3c937490cef6dd8",
        packed: Some(Packed {
            piece: PIECE,
            sizes: &[
                4_962_179, 5_972_435, 5_621_512, 5_368_734, 6_033_505, 5_399_902, 5_645_464, 5_963_108, 4_977_090,
                6_042_669, 5_646_061, 5_333_711, 5_876_398, 5_448_928, 5_557_433, 6_042_709, 5_020_981, 6_099_188,
                5_709_763, 11_947_093, 16_015_093, 16_106_448, 16_126_881, 16_112_852, 16_052_007, 16_023_288,
                16_045_157, 16_060_560, 16_085_898, 8_790_321, 7_791_206, 7_955_281, 7_787_097, 570_776,
            ],
        }),
    },
];

/// Unmodified GGUFs from the same pinned ggml-org revision as FILES.
/// There are no zstd mirrors for these two files.
pub const BF16: [ModelFile; 2] = [
    ModelFile {
        name: "embeddinggemma-2-BF16.gguf",
        bytes: 557_950_176,
        sha256: "68bae29d62fb8c7d23e98d21fd4662753ddd636e6b62b8a70dfe059a9844f216",
        packed: None,
    },
    ModelFile {
        name: "mmproj-embeddinggemma-2-BF16.gguf",
        bytes: 982_074_816,
        sha256: "cc8d7eb30a9984c5128d6b1ccdec7510bfce213dc92a840be0d20e2a62b26bcd",
        packed: None,
    },
];

pub const OCR_FILES: [ModelFile; 3] = [
    ocr_file(
        "PP-OCRv6_det_tiny.onnx",
        1_760_696,
        "e987bf563858fea8c3480f4a0377d70d170cd231cab8348f1928b1d29525635f",
        &[1_569_537],
    ),
    ocr_file(
        "mesa_line_filter.onnx",
        720_412,
        "60f707748d1282b48ee19eeec4b81cc7e01218d1bfc38622824ee4e83f8fc2f4",
        &[664_540],
    ),
    ocr_file(
        "PP-OCRv6_rec_tiny.onnx",
        4_470_077,
        "356408c28c7d7134b79bb34da8794ba34b43995d36bc9c161e27650fe8085833",
        &[4_115_337],
    ),
];

const fn ocr_file(name: &'static str, bytes: u64, sha256: &'static str, sizes: &'static [u64]) -> ModelFile {
    ModelFile {
        name,
        bytes,
        sha256,
        packed: Some(Packed { piece: PIECE, sizes }),
    }
}

pub const OCR_PACKED_SOURCE: &str =
    "https://huggingface.co/biantsh/mesa-models/resolve/4523db2f59999b543f29ed799c3970e8227b28c5/onnx/ocr";
pub const SOURCE: &str =
    "https://huggingface.co/ggml-org/embeddinggemma-2-GGUF/resolve/6ea3e3a309d12a4779cfda98b8c19800d2d5da71";
pub const PACKED_SOURCE: &str =
    "https://huggingface.co/biantsh/mesa-models/resolve/4523db2f59999b543f29ed799c3970e8227b28c5/llama.cpp";

// Startup never authorizes a transfer. A single complete_models request
// carries approval for its own immutable list, including when resuming.
pub const AWAITING_CONSENT: &str = "等待您同意下载模型";
const PIECE: u64 = 16 * 1024 * 1024;

#[derive(Clone, Debug)]
pub struct Sources {
    pub packed: Option<String>,
    pub plain: String,
}

impl Sources {
    pub fn ours() -> Self {
        Self {
            packed: Some(PACKED_SOURCE.to_owned()),
            plain: SOURCE.to_owned(),
        }
    }

    #[cfg(test)]
    pub fn plain(plain: &str) -> Self {
        Self {
            packed: None,
            plain: plain.to_owned(),
        }
    }

    pub fn packed_for(&self, files: &[ModelFile]) -> Option<&str> {
        self.packed
            .as_deref()
            .filter(|_| files.iter().all(|f| f.packed.is_some()))
    }
}

#[derive(Clone, Debug)]
pub struct Group {
    pub dir: PathBuf,
    pub files: Vec<ModelFile>,
    pub sources: Sources,
    pub optional: bool,
}

impl Group {
    fn packed(&self) -> bool {
        self.sources.packed_for(&self.files).is_some()
    }
}

const SPARE_BYTES: u64 = 100 * 1024 * 1024;
const ATTEMPTS: u32 = 4;
const RETRY_PAUSE: Duration = if cfg!(test) {
    Duration::from_millis(10)
} else {
    Duration::from_secs(2)
};
const PROGRESS_EVERY: Duration = Duration::from_millis(100);

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(tag = "state", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum ModelStatus {
    /// SeekGrain: model files are missing and the user hasn't agreed to download them yet.
    AwaitingConsent { total: u64 },
    Downloading { done: u64, total: u64 },
    Verifying,
    Finalizing,
    Starting,
    Preparing,
    Ready,
    Failed { reason: String, setup: bool },
}

pub struct ModelState {
    status: Mutex<ModelStatus>,
    cancelled: std::sync::atomic::AtomicBool,
    active_download: Mutex<Option<ureq::Agent>>,
}

impl ModelState {
    pub fn new(status: ModelStatus) -> Self {
        Self {
            status: Mutex::new(status),
            cancelled: false.into(),
            active_download: Mutex::new(None),
        }
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, std::sync::atomic::Ordering::Release);
        if let Some(agent) = lock(&self.active_download).take() {
            agent.shutdown();
        }
    }

    fn check_cancel(&self) -> Result<(), String> {
        if self.cancelled.load(std::sync::atomic::Ordering::Acquire) {
            return Err("Download cancelled".into());
        }
        Ok(())
    }

    pub fn get(&self) -> ModelStatus {
        lock(&self.status).clone()
    }

    pub fn set(&self, status: ModelStatus) {
        *lock(&self.status) = status;
    }

    pub fn finish_preparing(&self) {
        let mut status = lock(&self.status);
        if *status == ModelStatus::Preparing {
            *status = ModelStatus::Ready;
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Check {
    Good,
    NeedsVerifying,
    Missing,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
struct Stamp {
    name: String,
    bytes: u64,
    modified_ms: u128,
}

#[derive(Serialize, Deserialize, Default)]
struct Verified {
    files: Vec<Stamp>,
}

const MARKER: &str = "verified.json";

fn read_marker(dir: &Path) -> Verified {
    let p = dir.join(MARKER);
    if !fs::symlink_metadata(&p).is_ok_and(|m| m.is_file() && m.len() <= 65536) {
        return Verified::default();
    }
    fs::read_to_string(p)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn write_marker(dir: &Path, marker: &Verified) -> Result<(), String> {
    let text = serde_json::to_string_pretty(marker).map_err(|e| e.to_string())?;
    let temporary = dir.join(format!("{MARKER}.{}.tmp", super::secret()));
    // Advisory only. A pre-existing file may be user-supplied.
    if dir.join(MARKER).try_exists().unwrap_or(true) {
        return Ok(());
    }
    let mut f = File::create_new(&temporary).map_err(|e| e.to_string())?;
    f.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
    drop(f);
    if let Err(error) = super::profiles::publish(&temporary, &dir.join(MARKER)) {
        let _ = fs::remove_file(&temporary);
        if !dir.join(MARKER).exists() {
            return Err(error.to_string());
        }
    }
    Ok(())
}

fn stamp_of(dir: &Path, file: &ModelFile) -> Option<Stamp> {
    let metadata = fs::metadata(dir.join(file.name)).ok()?;
    if metadata.len() != file.bytes {
        return None;
    }
    let modified_ms = metadata.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_millis();
    Some(Stamp {
        name: file.name.to_owned(),
        bytes: file.bytes,
        modified_ms,
    })
}

pub fn verified_hash(dir: &Path, file: &ModelFile) -> Option<&'static str> {
    let stamp = stamp_of(dir, file)?;
    read_marker(dir).files.contains(&stamp).then_some(file.sha256)
}

pub fn check(dir: &Path, files: &[ModelFile]) -> Check {
    let marker = read_marker(dir);
    let mut known = true;
    for file in files {
        let Some(stamp) = stamp_of(dir, file) else {
            return Check::Missing;
        };
        known &= marker.files.contains(&stamp);
    }
    if known { Check::Good } else { Check::NeedsVerifying }
}

pub fn initial_status_of(groups: &[Group]) -> ModelStatus {
    let checks: Vec<Check> = groups.iter().map(|g| check(&g.dir, &g.files)).collect();
    if checks.contains(&Check::Missing) {
        let packed: Vec<bool> = groups.iter().map(Group::packed).collect();
        match downloading(groups, &packed) {
            ModelStatus::Downloading { done, total } if !cfg!(test) => ModelStatus::AwaitingConsent {
                total: total.saturating_sub(done),
            },
            status => status,
        }
    } else if checks.contains(&Check::NeedsVerifying) {
        ModelStatus::Verifying
    } else {
        ModelStatus::Starting
    }
}

pub(super) fn remaining(dir: &Path, file: &ModelFile) -> (u64, u64) {
    let packed = file.packed.is_some();
    let transfer = download_size(file, packed).saturating_sub(downloaded(dir, file, packed));
    (transfer, file.bytes.saturating_sub(present_bytes(dir, file)))
}

fn downloading(groups: &[Group], packed: &[bool]) -> ModelStatus {
    let (done, total) = progress_around(groups, packed, None);
    ModelStatus::Downloading { done, total }
}

fn download_size(file: &ModelFile, packed: bool) -> u64 {
    file.packed.filter(|_| packed).map_or(file.bytes, |copy| copy.bytes())
}

fn downloaded(dir: &Path, file: &ModelFile, packed: bool) -> u64 {
    let have = present_bytes(dir, file);
    match file.packed.filter(|_| packed) {
        Some(copy) if have < file.bytes => copy.offset(copy.piece_of(have)),
        Some(copy) => copy.bytes(),
        None => have,
    }
}

fn present_bytes(dir: &Path, file: &ModelFile) -> u64 {
    if stamp_of(dir, file).is_some() {
        return file.bytes;
    }
    fs::metadata(part_path(dir, file)).map_or(0, |m| m.len().min(file.bytes))
}

fn part_path(dir: &Path, file: &ModelFile) -> std::path::PathBuf {
    // A process-private partial. Never resume a user-created .part or an
    // untrusted partial from a previous launch. Range retries within this run remain supported.
    static SESSION: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    dir.join(format!(".seekgrain-{}-{}.part", SESSION.get_or_init(super::secret), file.name))
}

#[cfg(test)]
pub fn ensure(dir: &Path, files: &[ModelFile], sources: &Sources, state: &ModelState) -> Result<(), String> {
    ensure_all(
        &[Group {
            dir: dir.to_owned(),
            files: files.to_vec(),
            sources: sources.clone(),
            optional: false,
        }],
        state,
    )
}

pub fn ensure_all(groups: &[Group], state: &ModelState) -> Result<(), String> {
    ensure_authorized(groups, state, cfg!(test))
}

fn transfer_plan(groups: &[Group], missing: Vec<Vec<ModelFile>>) -> Vec<Group> {
    // Keep the marker and source indices stable. A reused file must not
    // inflate the progress bar for a single-file repair.
    groups.iter().zip(missing).map(|(group, files)| Group {
        files,
        dir: group.dir.clone(),
        sources: group.sources.clone(),
        optional: group.optional,
    }).collect()
}

pub(super) fn ensure_authorized(groups: &[Group], state: &ModelState, approved: bool) -> Result<(), String> {
    let mut markers = Vec::with_capacity(groups.len());
    let mut missing: Vec<Vec<ModelFile>> = Vec::with_capacity(groups.len());
    let mut without = vec![false; groups.len()];
    for (n, group) in groups.iter().enumerate() {
        state.check_cancel()?;
        match what_is_there(group, state) {
            Ok((marker, files)) => {
                markers.push(marker);
                missing.push(files);
            }
            Err(why) if group.optional => {
                eprintln!(
                    "SeekGrain: the files in {} can't be kept there, so the app goes without them for now: {why}",
                    group.dir.display()
                );
                without[n] = true;
                markers.push(Verified::default());
                missing.push(Vec::new());
            }
            Err(why) => return Err(why),
        }
    }
    if missing.iter().all(Vec::is_empty) {
        return Ok(());
    }
    if !approved {
        let packed: Vec<bool> = groups.iter().map(Group::packed).collect();
        let (done, total) = progress_around(groups, &packed, None);
        state.set(ModelStatus::AwaitingConsent {
            total: total.saturating_sub(done),
        });
        return Err(AWAITING_CONSENT.into());
    }

    let kept = || {
        groups
            .iter()
            .zip(&without)
            .filter(|(_, gone)| !**gone)
            .map(|(group, _)| group)
    };
    let total: u64 = kept().flat_map(|g| &g.files).map(|f| f.bytes).sum();
    let already: u64 = kept()
        .flat_map(|g| g.files.iter().map(|f| present_bytes(&g.dir, f)))
        .sum();
    let needed = total.saturating_sub(already);
    check_space(needed, kept().next().and_then(|group| free_space(&group.dir)))?;

    let groups = transfer_plan(groups, missing);
    let mut packed: Vec<bool> = groups.iter().map(Group::packed).collect();
    let last = groups.iter().rposition(|group| !group.files.is_empty());
    for (n, group) in groups.iter().enumerate() {
        if group.files.is_empty() {
            continue;
        }
        match fetch_group(
            &groups,
            n,
            &group.files,
            &mut packed,
            &mut markers[n],
            state,
            Some(n) == last,
        ) {
            Ok(()) => {}
            Err(why) if group.optional => {
                eprintln!(
                    "SeekGrain: the files in {} couldn't be had, so the app goes without them for now: {why}",
                    group.dir.display()
                );
            }
            Err(why) => return Err(why),
        }
    }
    Ok(())
}

fn conflict(file: &ModelFile) -> String {
    format!("{}: size or SHA-256 mismatch. Existing file preserved. Restart to use a separate managed location.",file.name)
}

fn what_is_there(group: &Group, state: &ModelState) -> Result<(Verified, Vec<ModelFile>), String> {
    let dir = &group.dir;
    fs::create_dir_all(dir).map_err(|e| format!("Couldn't make the folder {}: {e}", dir.display()))?;
    let mut marker = read_marker(dir);

    let mut good = Vec::new();
    let mut to_verify = Vec::new();
    for file in &group.files {
        match stamp_of(dir, file) {
            // A size/mtime marker is for startup progress only. Always hash before use.
            Some(stamp) => to_verify.push((file, stamp)),
            None if dir.join(file.name).try_exists().unwrap_or(true) => return Err(conflict(file)),
            None => {}
        }
    }
    if !to_verify.is_empty() {
        state.set(ModelStatus::Verifying);
        for (file, stamp) in to_verify {
            if sha256_of(&dir.join(file.name)).is_ok_and(|hash| hash == file.sha256) {
                marker.files.retain(|s| s.name != file.name);
                marker.files.push(stamp);
                good.push(file.name);
            } else {
                return Err(conflict(file));
            }
        }
        write_marker(dir, &marker)?;
    }
    let missing = group
        .files
        .iter()
        .filter(|f| !good.contains(&f.name))
        .copied()
        .collect();
    Ok((marker, missing))
}

#[allow(clippy::too_many_arguments)]
fn fetch_group(
    groups: &[Group],
    n: usize,
    missing: &[ModelFile],
    packed: &mut [bool],
    marker: &mut Verified,
    state: &ModelState,
    last: bool,
) -> Result<(), String> {
    let group = &groups[n];
    let received = Cell::new(false);
    let mut came_packed: Vec<&str> = Vec::new();
    for file in missing {
        state.check_cancel()?;
        if packed[n] {
            let from = group
                .sources
                .packed
                .as_deref()
                .expect("a group downloaded packed has a place for it");
            let copy = file
                .packed
                .expect("every file of a group downloaded packed has a packed copy (`packed_for`)");
            match download_packed(
                &format!("{from}/{}.zst", file.name),
                copy,
                groups,
                packed,
                n,
                file,
                state,
                &received,
            ) {
                Ok(()) => {
                    came_packed.push(file.name);
                    continue;
                }
                Err(_) if state.check_cancel().is_err() => return state.check_cancel(),
                Err(Failure::Stop(why) | Failure::Network(why)) => return Err(why.into()),
                Err(Failure::Again(last)) if received.get() => return Err(unfinished(&last)),
                Err(Failure::Again(why) | Failure::Final(why)) if group.optional || group.sources.plain.is_empty() => return Err(why),
                Err(Failure::Again(why) | Failure::Final(why)) => {
                    eprintln!(
                        "SeekGrain: the packed copy of {} couldn't be had, so it is downloaded as it is: {why}",
                        file.name
                    );
                    packed[n] = false;
                }
            }
        }
        if group.optional || group.sources.plain.is_empty() {
            return Err(format!("{} has no packed copy", file.name));
        }
        download_plain(groups, packed, n, file, state)?;
    }

    if last {
        state.set(ModelStatus::Verifying);
    }
    let dir = &group.dir;
    for file in missing {
        state.check_cancel()?;
        let part = part_path(dir, file);
        let mut right = sha256_of(&part).is_ok_and(|hash| hash == file.sha256);
        if !right && came_packed.contains(&file.name) && !group.optional && !group.sources.plain.is_empty() {
            eprintln!(
                "SeekGrain: the packed copy of {} isn't the model, so it is downloaded as it is",
                file.name
            );
            let _ = fs::remove_file(&part);
            packed[n] = false;
            download_plain(groups, packed, n, file, state)?;
            if last {
                state.set(ModelStatus::Verifying);
            }
            right = sha256_of(&part).is_ok_and(|hash| hash == file.sha256);
        }
        if !right {
            let _ = fs::remove_file(&part);
            return Err(format!(
                "The downloaded file {} is damaged (its checksum doesn't match). Try again.",
                file.name
            ));
        }
        state.check_cancel()?;
        super::profiles::publish(&part, &dir.join(file.name)).map_err(|e| format!("Couldn't save {}: {e}", file.name))?;
        let stamp = stamp_of(dir, file)
            .ok_or_else(|| format!("{} isn't the size it should be after the download.", file.name))?;
        marker.files.retain(|s| s.name != file.name);
        marker.files.push(stamp);
    }
    write_marker(dir, marker)
}

fn progress_around(groups: &[Group], packed: &[bool], except: Option<(usize, &str)>) -> (u64, u64) {
    let (mut done, mut total) = (0, 0);
    for (n, group) in groups.iter().enumerate() {
        for file in &group.files {
            total += download_size(file, packed[n]);
            if except != Some((n, file.name)) {
                done += downloaded(&group.dir, file, packed[n]);
            }
        }
    }
    (done.min(total), total)
}

fn unfinished(last: &str) -> String {
    format!("The download didn't finish. Check the internet connection and try again. ({last})")
}

fn download_plain(
    groups: &[Group],
    packed: &[bool],
    n: usize,
    file: &ModelFile,
    state: &ModelState,
) -> Result<(), String> {
    let group = &groups[n];
    let (done_before, total) = progress_around(groups, packed, Some((n, file.name)));
    let (url, part) = (
        format!("{}/{}", group.sources.plain, file.name),
        part_path(&group.dir, file),
    );
    state.set(downloading(groups, packed));
    with_retries(state, || {
        try_download(&url, &part, file.bytes, done_before, total, state)
    }).map_err(|failure| {
        match failure {
            Failure::Again(last) => unfinished(&last),
            Failure::Final(why) => why,
            Failure::Stop(why) | Failure::Network(why) => why.into(),
        }
    })
}

#[allow(clippy::too_many_arguments)]
fn download_packed(
    url: &str,
    copy: Packed,
    groups: &[Group],
    packed: &[bool],
    n: usize,
    file: &ModelFile,
    state: &ModelState,
    received: &Cell<bool>,
) -> Result<(), Failure> {
    let (done_before, total) = progress_around(groups, packed, Some((n, file.name)));
    let part = part_path(&groups[n].dir, file);
    state.set(downloading(groups, packed));
    with_retries(state, || {
        try_packed(
            url,
            copy,
            &part,
            file.bytes,
            (done_before, total),
            state,
            received,
        )
    })
}

fn megabytes(bytes: u64) -> String {
    format!("{} MB", bytes / 1_000_000)
}

#[derive(Debug)]
enum Failure {
    Again(String),
    Final(String),
    // Never switch to another source on a routing, TLS or redirect failure.
    Network(&'static str),
    Stop(&'static str),
}

fn with_retries(state: &ModelState, mut attempt: impl FnMut() -> Result<(), Failure>) -> Result<(), Failure> {
    let mut number = 1;
    loop {
        state.check_cancel().map_err(Failure::Final)?;
        let result = attempt();
        lock(&state.active_download).take();
        state.check_cancel().map_err(Failure::Final)?;
        match result {
            Err(Failure::Network(_)) if number < 2 => {}
            Err(Failure::Again(_)) if number < ATTEMPTS => {}
            _ => return result,
        }
        let until = Instant::now() + RETRY_PAUSE * number;
        while let Some(left) = until.checked_duration_since(Instant::now()) {
            state.check_cancel().map_err(Failure::Final)?;
            thread::sleep(left.min(PROGRESS_EVERY));
        }
        number += 1;
    }
}

fn try_download(
    url: &str,
    part: &Path,
    bytes: u64,
    done_before: u64,
    total: u64,
    state: &ModelState,
) -> Result<(), Failure> {
    let mut have = fs::metadata(part).map_or(0, |m| m.len());
    if have > bytes {
        let _ = fs::remove_file(part);
        have = 0;
    }
    if have == bytes {
        return Ok(());
    }
    let (status, mut reader) = download::get(url, have, bytes, state)?;
    let appending = match status {
        206 if have > 0 => true,
        200 => false,
        416 => {
            let _ = fs::remove_file(part);
            return Err(Failure::Again("DOWNLOAD_RANGE".into()));
        }
        408 | 429 | 500..=599 => return Err(Failure::Again(format!("DOWNLOAD_HTTP {status}"))),
        _ => return Err(Failure::Final(format!("DOWNLOAD_HTTP {status}"))),
    };
    let mut file = if appending {
        OpenOptions::new().append(true).open(part)
    } else {
        File::create(part)
    }
    .map_err(|e| Failure::Final(format!("Couldn't write {}: {e}", part.display())))?;

    let mut written = if appending { have } else { 0 };
    let mut buffer = vec![0u8; 256 * 1024];
    let mut reported = Instant::now() - PROGRESS_EVERY;
    loop {
        state.check_cancel().map_err(Failure::Final)?;
        let n = reader.read(&mut buffer).map_err(download::read_failure)?;
        if n == 0 {
            break;
        }
        state.check_cancel().map_err(Failure::Final)?;
        file.write_all(&buffer[..n])
            .map_err(|e| Failure::Final(format!("Couldn't write {}: {e}", part.display())))?;
        written += n as u64;
        if written > bytes {
            let _ = fs::remove_file(part);
            return Err(Failure::Final(
                "The server gave more than the search model is. Try again later.".into(),
            ));
        }
        if reported.elapsed() >= PROGRESS_EVERY {
            reported = Instant::now();
            state.set(ModelStatus::Downloading {
                done: done_before + written,
                total,
            });
        }
    }
    state.set(ModelStatus::Downloading {
        done: done_before + written,
        total,
    });
    if written == bytes {
        Ok(())
    } else {
        Err(Failure::Again("DOWNLOAD_INTERRUPTED".into()))
    }
}

#[allow(clippy::too_many_arguments)]
fn try_packed(
    url: &str,
    copy: Packed,
    part: &Path,
    bytes: u64,
    (done_before, total): (u64, u64),
    state: &ModelState,
    received: &Cell<bool>,
) -> Result<(), Failure> {
    let have = fs::metadata(part).map_or(0, |m| m.len());
    if have == bytes {
        return Ok(());
    }
    let mut piece = if have > bytes { 0 } else { copy.piece_of(have) };
    let (status, reader) = download::get(url, copy.offset(piece), copy.bytes(), state)?;
    match status {
        206 if piece > 0 => {}
        200 => piece = 0,
        416 if piece > 0 => {
            let _ = fs::remove_file(part);
            return Err(Failure::Again("DOWNLOAD_RANGE".into()));
        }
        408 | 429 | 500..=599 => return Err(Failure::Again(format!("DOWNLOAD_HTTP {status}"))),
        _ => return Err(Failure::Final(format!("DOWNLOAD_HTTP {status}"))),
    }
    let start = copy.offset(piece);
    let cant_write = |e: io::Error| Failure::Final(format!("Couldn't write {}: {e}", part.display()));
    let mut out = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(part)
        .map_err(cant_write)?;
    out.set_len(piece as u64 * copy.piece).map_err(cant_write)?;
    out.seek(SeekFrom::End(0)).map_err(cant_write)?;

    let counted = Counted {
        inner: reader,
        read: 0,
        ended: false,
        received,
    };
    let mut input = BufReader::with_capacity(256 * 1024, counted);
    let mut unpacked = Vec::with_capacity(copy.piece.min(bytes) as usize);
    let mut buffer = vec![0u8; 256 * 1024];
    let mut reported = Instant::now() - PROGRESS_EVERY;
    while piece < copy.sizes.len() {
        let expected = copy.piece.min(bytes.saturating_sub(piece as u64 * copy.piece)) as usize;
        unpacked.clear();
        let mut frame = zstd::stream::read::Decoder::with_buffer(input)
            .map_err(|e| Failure::Final(e.to_string()))?
            .single_frame();
        let result = loop {
            state.check_cancel().map_err(Failure::Final)?;
            match frame.read(&mut buffer) {
                Ok(0) => break Ok(()),
                Ok(n) if unpacked.len() + n > expected => {
                    break Err(io::Error::other("a piece is longer than it should be"));
                }
                Ok(n) => unpacked.extend_from_slice(&buffer[..n]),
                Err(e) => break Err(e),
            }
            if reported.elapsed() >= PROGRESS_EVERY {
                reported = Instant::now();
                state.set(ModelStatus::Downloading {
                    done: done_before + start + frame.get_ref().get_ref().read,
                    total,
                });
            }
        };
        input = frame.finish();
        let cut_off = input.get_ref().ended;
        match result {
            Ok(()) if unpacked.len() == expected => {}
            Ok(()) if cut_off => return Err(Failure::Again("DOWNLOAD_INTERRUPTED".into())),
            Ok(()) => {
                return Err(Failure::Final(format!(
                    "a piece of {url} isn't as long as it should be"
                )));
            }
            Err(e) if cut_off => return Err(download::read_failure(e)),
            Err(e) => return Err(Failure::Final(format!("{url} couldn't be unpacked: {e}"))),
        }
        state.check_cancel().map_err(Failure::Final)?;
        out.write_all(&unpacked).map_err(cant_write)?;
        piece += 1;
    }
    state.set(ModelStatus::Downloading {
        done: done_before + copy.bytes(),
        total,
    });
    Ok(())
}

struct Counted<'a, R> {
    inner: R,
    read: u64,
    ended: bool,
    received: &'a Cell<bool>,
}

impl<R: Read> Read for Counted<'_, R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let result = self.inner.read(buffer);
        match result {
            Ok(0) | Err(_) => self.ended = true,
            Ok(n) => {
                self.read += n as u64;
                self.received.set(true);
            }
        }
        result
    }
}

pub fn sha256_of(path: &Path) -> std::io::Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 1024 * 1024];
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

fn check_space(needed: u64, available: Option<u64>) -> Result<(), String> {
    let free = available.ok_or("Cannot determine available disk space")?;
    let required = needed.saturating_add(SPARE_BYTES);
    if free < required {
        return Err(format!(
            "There isn't enough room on the disk to download the search model: {} are needed, and {} are free.",
            megabytes(required), megabytes(free)
        ));
    }
    Ok(())
}

fn free_space(dir: &Path) -> Option<u64> {
    #[cfg(windows)]
    {
        use windows::{Win32::Storage::FileSystem::GetDiskFreeSpaceExW, core::HSTRING};
        let mut free = 0u64;
        let path = HSTRING::from(dir.to_string_lossy().as_ref());
        unsafe { GetDiskFreeSpaceExW(&path, Some(&mut free), None, None) }.ok()?;
        Some(free)
    }
    #[cfg(unix)]
    {
        use std::{ffi::CString, mem::MaybeUninit, os::unix::ffi::OsStrExt};
        let path = CString::new(dir.as_os_str().as_bytes()).ok()?;
        let mut stats = MaybeUninit::<libc::statvfs>::uninit();
        if unsafe { libc::statvfs(path.as_ptr(), stats.as_mut_ptr()) } != 0 {
            return None;
        }
        let stats = unsafe { stats.assume_init() };
        #[allow(clippy::useless_conversion)]
        let free = u64::from(stats.f_bavail).saturating_mul(u64::from(stats.f_frsize));
        Some(free)
    }
}

#[cfg(test)]
pub(super) mod testing {
    use std::{
        io::{BufRead, BufReader},
        net::TcpListener,
        sync::{
            Arc, Mutex,
            atomic::{AtomicUsize, Ordering},
        },
        thread,
    };

    use super::*;

    pub fn files(contents: &[(&str, &[u8])]) -> Vec<ModelFile> {
        contents
            .iter()
            .map(|(name, bytes)| {
                let hash = format!("{:x}", Sha256::digest(bytes));
                ModelFile {
                    name: Box::leak(name.to_string().into_boxed_str()),
                    bytes: bytes.len() as u64,
                    sha256: Box::leak(hash.into_boxed_str()),
                    packed: None,
                }
            })
            .collect()
    }

    pub fn content(seed: u8, length: usize) -> Vec<u8> {
        (0..length)
            .map(|n| (n as u8).wrapping_mul(31).wrapping_add(seed))
            .collect()
    }

    #[derive(Default)]
    pub struct Behaviour {
        pub cut_first_after: Option<usize>,
        pub no_ranges: bool,
        pub wrong_bytes: bool,
        pub busy_first: usize,
        pub busy_after: bool,
    }

    pub fn server(
        served: Vec<(String, Vec<u8>)>,
        behaviour: Behaviour,
    ) -> (String, Arc<Mutex<Vec<String>>>, Arc<AtomicUsize>) {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let address = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
        let ranges = Arc::new(Mutex::new(Vec::new()));
        let requests = Arc::new(AtomicUsize::new(0));
        let (seen_ranges, seen_requests) = (ranges.clone(), requests.clone());
        let behaviour = Arc::new(behaviour);
        thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                let (served, behaviour, ranges, requests) = (
                    served.clone(),
                    behaviour.clone(),
                    seen_ranges.clone(),
                    seen_requests.clone(),
                );
                thread::spawn(move || {
                    let mut reader = BufReader::new(stream.try_clone().unwrap());
                    let mut request_line = String::new();
                    reader.read_line(&mut request_line).unwrap();
                    let path = request_line
                        .split_whitespace()
                        .nth(1)
                        .unwrap_or("/")
                        .trim_start_matches('/')
                        .to_owned();
                    let mut range = None;
                    loop {
                        let mut line = String::new();
                        if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                            break;
                        }
                        if let Some(value) = line.to_ascii_lowercase().strip_prefix("range: bytes=") {
                            range = value
                                .trim()
                                .split('-')
                                .next()
                                .and_then(|start| start.parse::<usize>().ok());
                        }
                    }
                    let nth = requests.fetch_add(1, Ordering::SeqCst);
                    if nth < behaviour.busy_first || (behaviour.busy_after && nth > behaviour.busy_first) {
                        let _ = write!(stream, "HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\n\r\n");
                        return;
                    }
                    let Some((_, content)) = served.iter().find(|(name, _)| *name == path) else {
                        let _ = write!(stream, "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n");
                        return;
                    };
                    let mut content = content.clone();
                    if behaviour.wrong_bytes {
                        content.iter_mut().for_each(|b| *b ^= 0xff);
                    }
                    let start = if behaviour.no_ranges { None } else { range };
                    if let Some(start) = start {
                        ranges.lock().unwrap().push(format!("{path} from {start}"));
                    }
                    let body = &content[start.unwrap_or(0)..];
                    let status = if start.is_some() {
                        "206 Partial Content"
                    } else {
                        "200 OK"
                    };
                    let content_range = start.map_or_else(String::new, |at| {
                        format!("Content-Range: bytes {at}-{}/{}\r\n", content.len() - 1, content.len())
                    });
                    let _ = write!(
                        stream,
                        "HTTP/1.1 {status}\r\n{content_range}Content-Type: application/octet-stream\r\nContent-Length: {}\r\n\r\n",
                        body.len()
                    );
                    let cut = if nth == behaviour.busy_first {
                        behaviour.cut_first_after
                    } else {
                        None
                    };
                    let _ = stream.write_all(&body[..cut.unwrap_or(body.len()).min(body.len())]);
                });
            }
        });
        (address, ranges, requests)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::Ordering;

    use super::*;

    use super::testing::{Behaviour, content, files, server};

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("mesa-model-{tag}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_file_has_its_pinned_hash_only_once_verified() {
        let dir = temp_dir("verified-hash");
        let a = content(5, 1000);
        let files = files(&[("a.gguf", &a)]);
        fs::write(dir.join("a.gguf"), &a).unwrap();
        assert_eq!(verified_hash(&dir, &files[0]), None, "not verified yet");
        let state = ModelState::new(ModelStatus::Verifying);
        what_is_there(&Group { dir: dir.clone(), files: files.clone(), sources: Sources::plain("http://127.0.0.1:9"), optional: false }, &state).unwrap();
        assert_eq!(verified_hash(&dir, &files[0]), Some(files[0].sha256));
        // Touched afterwards (another time stamp): no longer the copy that was verified.
        let later = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
        fs::File::options().write(true).open(dir.join("a.gguf")).unwrap().set_modified(later).unwrap();
        assert_eq!(verified_hash(&dir, &files[0]), None);
    }

    #[test]
    fn partial_requires_separate_consent_and_only_fetches_missing() {
        let dir = temp_dir("only-missing");
        let a = content(1, 4096);
        let b = content(2, 8192);
        fs::write(dir.join("a.gguf"), &a).unwrap();
        fs::write(dir.join(MARKER), b"user file").unwrap();
        let (address, _, requests) = server(vec![("b.gguf".into(), b.clone())], Behaviour::default());
        let groups = [Group {
            dir: dir.clone(),
            files: files(&[("a.gguf", &a), ("b.gguf", &b)]),
            sources: Sources::plain(&address),
            optional: false,
        }];
        let state = ModelState::new(ModelStatus::Verifying);
        assert_eq!(ensure_authorized(&groups, &state, false).unwrap_err(), AWAITING_CONSENT);
        assert_eq!(requests.load(Ordering::SeqCst), 0);
        assert_eq!(state.get(), ModelStatus::AwaitingConsent { total: 8192 });
        let plan = transfer_plan(&groups, vec![what_is_there(&groups[0], &state).unwrap().1]);
        assert_eq!(downloading(&plan, &[false]), ModelStatus::Downloading { done: 0, total: 8192 });
        ensure_authorized(&groups, &state, true).unwrap();
        assert_eq!(requests.load(Ordering::SeqCst), 1);
        assert_eq!(fs::read(dir.join("a.gguf")).unwrap(), a);
        assert_eq!(fs::read(dir.join("b.gguf")).unwrap(), b);
        assert_eq!(fs::read(dir.join(MARKER)).unwrap(), b"user file");
    }

    #[test]
    fn cancellation_keeps_only_the_private_partial_and_requires_fresh_consent() {
        let dir = temp_dir("transfer-consent");
        let bytes = content(7, 10000);
        let files = files(&[("model.gguf", &bytes)]);
        let part = part_path(&dir, &files[0]);
        fs::write(&part, &bytes[..4000]).unwrap();
        assert_eq!(remaining(&dir,&files[0]), (6000,6000));
        let (address, _, requests) = server(vec![("model.gguf".into(),bytes.clone())], Behaviour::default());
        let groups = [Group { dir:dir.clone(), files, sources:Sources::plain(&address), optional:false }];
        let cancelled = ModelState::new(ModelStatus::Verifying);
        cancelled.cancel();
        assert_eq!(ensure_authorized(&groups,&cancelled,true).unwrap_err(), "Download cancelled");
        let next = ModelState::new(ModelStatus::Verifying);
        assert_eq!(ensure_authorized(&groups,&next,false).unwrap_err(), AWAITING_CONSENT);
        assert_eq!(requests.load(Ordering::SeqCst),0);
        assert_eq!(fs::read(&part).unwrap(), &bytes[..4000]);
        ensure_authorized(&groups,&next,true).unwrap();
        assert_eq!(fs::read(dir.join("model.gguf")).unwrap(), bytes);
        assert!(!part.exists());
    }

    #[test]
    fn high_precision_reserves_space_before_starting_a_transfer() {
        let bytes = BF16.iter().chain(OCR_FILES.iter()).map(|f| f.bytes).sum();
        assert!(check_space(bytes, None).is_err());
        assert!(check_space(bytes, Some(bytes + SPARE_BYTES - 1)).is_err());
        assert!(check_space(bytes, Some(bytes + SPARE_BYTES)).is_ok());
    }

    #[test]
    fn resumes_interrupted_download() {
        let dir = temp_dir("resume");
        let a = content(3, 500_000);
        let files = files(&[("a.gguf", &a)]);
        let behaviour = Behaviour {
            cut_first_after: Some(200_000),
            ..Default::default()
        };
        let (address, ranges, _) = server(vec![("a.gguf".into(), a.clone())], behaviour);

        ensure(
            &dir,
            &files,
            &Sources::plain(&address),
            &ModelState::new(ModelStatus::Verifying),
        )
        .unwrap();

        assert_eq!(fs::read(dir.join("a.gguf")).unwrap(), a);
        let ranges = ranges.lock().unwrap();
        assert_eq!(ranges.len(), 1, "{ranges:?}");
        assert!(
            ranges[0].starts_with("a.gguf from ") && !ranges[0].ends_with(" from 0"),
            "{ranges:?}"
        );
    }

    #[test]
    fn rejects_wrong_download() {
        let dir = temp_dir("damaged");
        let a = content(5, 100_000);
        let files = files(&[("a.gguf", &a)]);
        let (address, _, _) = server(
            vec![("a.gguf".into(), a)],
            Behaviour {
                wrong_bytes: true,
                ..Default::default()
            },
        );
        let error = ensure(
            &dir,
            &files,
            &Sources::plain(&address),
            &ModelState::new(ModelStatus::Verifying),
        )
        .unwrap_err();
        assert!(error.contains("damaged") && error.contains("a.gguf"), "{error}");
        assert!(!dir.join("a.gguf").exists() && !part_path(&dir, &files[0]).exists());
        assert_eq!(check(&dir, &files), Check::Missing);
    }

    #[test]
    fn preserves_corrupt_file_and_does_not_download_over_it() {
        let dir = temp_dir("wrong-contents");
        let a = content(8, 80_000);
        let files = files(&[("a.gguf", &a)]);
        fs::write(dir.join("a.gguf"), content(9, 80_000)).unwrap();
        let (address, _, requests) = server(vec![("a.gguf".into(), a.clone())], Behaviour::default());
        for wrong in [content(9,80_000),vec![1,2,3]] {
            fs::write(dir.join("a.gguf"), &wrong).unwrap();
            fs::write(dir.join("a.gguf.part"), b"mine").unwrap();
            let err = ensure(&dir, &files, &Sources::plain(&address),
                &ModelState::new(ModelStatus::Verifying)).unwrap_err();
            assert!(err.contains("preserved"));
            assert_eq!(fs::read(dir.join("a.gguf")).unwrap(), wrong);
            assert_eq!(fs::read(dir.join("a.gguf.part")).unwrap(), b"mine");
        }
        assert_eq!(requests.load(Ordering::SeqCst), 0);
    }
}
