use std::{
    collections::hash_map::RandomState,
    fs::{self, File},
    hash::{BuildHasher, Hasher},
    io::{Read, Seek, SeekFrom},
    net::TcpListener,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};

use super::{
    Device, Error,
    model::{self, ModelState, ModelStatus},
    pipeline::Backend,
    prepare::Prepared,
    prime,
};
use crate::index::lock;
use std::sync::atomic::AtomicUsize;
use std::sync::{
    Arc, Condvar, Mutex, OnceLock, PoisonError,
    atomic::{AtomicBool, AtomicU64, Ordering},
};

pub const TEXT_MODEL: &str = "embeddinggemma-2-Q8_0.gguf";
pub const PICTURE_MODEL: &str = "mmproj-embeddinggemma-2-Q8_0.gguf";
const SERVER: &str = if cfg!(windows) {
    "llama-server.exe"
} else {
    "llama-server"
};

const SLOTS: usize = 8;
const TOKENS_PER_SLOT: usize = 2048;
const START_TIMEOUT: Duration = Duration::from_secs(180);
const PORT_TRIES: usize = 3;
const PORT_TAKEN: &str = "couldn't bind HTTP server socket";

#[derive(Clone, Debug)]
pub struct Locations {
    pub selection: Option<(super::profiles::Pair,[PathBuf;2])>,
    pub runtime: PathBuf,
    pub models: PathBuf,
    pub log: PathBuf,
}

impl Locations {
    pub fn new(data_dir: &Path, resource_dir: Option<&Path>) -> Self {
        let from_env = |name: &str| crate::startup::development_path(name).filter(|v| !v.is_empty()).map(PathBuf::from);
        #[cfg(any(debug_assertions, test))]
        let built = Path::new(env!("CARGO_MANIFEST_DIR")).join("runtime").join("llama");
        let mut candidates: Vec<PathBuf> = Vec::new();
        #[cfg(all(debug_assertions, target_os = "linux"))]
        {
            candidates.push(built.clone());
        }
        candidates.extend(resource_dir.map(|dir| dir.join("llama")));
        candidates.extend(
            std::env::current_exe()
                .ok()
                .and_then(|exe| exe.parent().map(|dir| dir.join("llama"))),
        );
        #[cfg(any(debug_assertions, test))]
        if !candidates.contains(&built) {
            candidates.push(built);
        }
        let runtime = from_env("SEEKGRAIN_LLAMA_DIR")
            .or_else(|| choose_runtime(&candidates))
            .unwrap_or_else(|| data_dir.join("llama"));
        Self {
            selection: None,
            runtime,
            models: from_env("SEEKGRAIN_MODELS_DIR").unwrap_or_else(|| data_dir.join("models").join("embeddinggemma-2")),
            log: data_dir.join("logs").join("llama-server.log"),
        }
    }

    fn model_path(&self,i:usize)->PathBuf {
        self.selection.as_ref().map_or_else(||self.models.join(model::FILES[i].name),|(_,p)|p[i].clone())
    }
    fn server(&self) -> PathBuf {
        self.runtime.join(SERVER)
    }

    pub(super) fn missing(&self) -> Vec<PathBuf> {
        [
            self.server(),
            self.model_path(0),
            self.model_path(1),
        ]
        .into_iter()
        .filter(|path| !path.is_file())
        .collect()
    }

    fn problem(&self) -> Option<String> {
        let missing = self.missing();
        if missing.is_empty() {
            return None;
        }
        let list: Vec<_> = missing.iter().map(|path| path.display().to_string()).collect();
        let mut advice = Vec::new();
        if missing.contains(&self.server()) {
            advice.push(if cfg!(target_os = "macos") {
                "The program is built with the app: run `npm run build:runtime` in app/ (it needs Xcode's command line tools and CMake)."
            } else {
                "The program is built with the app: run `npm run build:runtime` in app/ (it needs the Vulkan SDK, or --backend=cpu)."
            });
        }
        if missing.iter().any(|path| path.starts_with(&self.models)) {
            advice.push("Let SeekGrain download the model, or put its .gguf files in that folder.");
        }
        Some(format!(
            "The embedding model isn't set up; missing: {}. {}",
            list.join(", "),
            advice.join(" ")
        ))
    }
}

fn choose_runtime(candidates: &[PathBuf]) -> Option<PathBuf> {
    candidates
        .iter()
        .find(|dir| dir.join(SERVER).is_file())
        .or_else(|| candidates.first())
        .cloned()
}

#[derive(Clone)]
struct Connection {
    agent: ureq::Agent,
    url: String,
    key: String,
    generation: u64,
}

struct Running {
    _pins: Vec<File>,
    child: Option<Child>,
    connection: Connection,
}

impl Drop for Running {
    fn drop(&mut self) {
        if let Some(child) = &mut self.child {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

pub struct LlamaServer {
    locations: Locations,
    device: Mutex<Device>,
    running: Mutex<Option<Running>>,
    generation: AtomicU64,
    gpu: OnceLock<Option<FoundGpu>>,
    model: Arc<ModelState>,
    source: Option<model::Sources>,
    files: Vec<model::ModelFile>,
    more: Vec<model::Group>,
    files_ok: AtomicBool,
    setting_up: Mutex<()>,
    /// SeekGrain: requests in flight, and when the last one ended (`release_if_idle`).
    busy: AtomicUsize,
    last_used: Mutex<Instant>,
    disagrees: Arc<AtomicBool>,
    on_gpu: AtomicBool,
    gate: Arc<CheckGate>,
    gpu_distrusted: Arc<AtomicBool>,
}

#[derive(Default)]
struct CheckGate {
    running: Mutex<Option<u64>>,
    changed: Condvar,
    outcome: Mutex<Option<&'static str>>,
}

impl CheckGate {
    fn start(&self, generation: u64) {
        *self.running.lock().unwrap_or_else(PoisonError::into_inner) = Some(generation);
        self.tell("running");
    }

    fn tell(&self, outcome: &'static str) {
        *self.outcome.lock().unwrap_or_else(PoisonError::into_inner) = Some(outcome);
    }

    fn outcome(&self) -> Option<&'static str> {
        *self.outcome.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// True if `generation`'s check was still the one running (and is now over).
    fn finish(&self, generation: u64) -> bool {
        let mut running = self.running.lock().unwrap_or_else(PoisonError::into_inner);
        let ours = *running == Some(generation);
        if ours {
            *running = None;
            self.changed.notify_all();
        }
        ours
    }
}

const CHECK_WAIT: Duration = Duration::from_secs(START_TIMEOUT.as_secs() + 60);

/// SeekGrain: counts a request in flight for as long as it lives.
struct InFlight<'a>(&'a LlamaServer);

impl Drop for InFlight<'_> {
    fn drop(&mut self) {
        *lock(&self.0.last_used) = Instant::now();
        self.0.busy.fetch_sub(1, Ordering::SeqCst);
    }
}

#[cfg(test)]
pub(super) static RETRIED: AtomicUsize = AtomicUsize::new(0);
const RETRIES_AFTER_A_CHANGE: usize = 3;

impl LlamaServer {
    pub fn new(locations: Locations) -> Self {
        Self {
            locations,
            device: Mutex::new(Device::Auto),
            running: Mutex::new(None),
            generation: AtomicU64::new(0),
            gpu: OnceLock::new(),
            model: Arc::new(ModelState::new(ModelStatus::Starting)),
            source: None,
            files: model::FILES.to_vec(),
            more: Vec::new(),
            files_ok: AtomicBool::new(false),
            setting_up: Mutex::new(()),
            busy: AtomicUsize::new(0),
            last_used: Mutex::new(Instant::now()),
            disagrees: Arc::new(AtomicBool::new(false)),
            on_gpu: AtomicBool::new(false),
            gate: Arc::new(CheckGate::default()),
            gpu_distrusted: Arc::new(AtomicBool::new(false)),
        }
    }

    fn wait_for_the_check(&self) {
        self.wait_for_the_check_within(CHECK_WAIT);
    }

    fn wait_for_the_check_within(&self, limit: Duration) {
        let started = Instant::now();
        let mut running = self.gate.running.lock().unwrap_or_else(PoisonError::into_inner);
        while running.is_some() {
            let left = limit.saturating_sub(started.elapsed());
            if left.is_zero() {
                eprintln!(
                    "SeekGrain: the GPU check didn't finish within {} s, so the processor is used until SeekGrain starts again",
                    limit.as_secs()
                );
                self.gpu_distrusted.store(true, Ordering::SeqCst);
                *running = None;
                self.gate.tell("timedOut");
                self.gate.changed.notify_all();
                break;
            }
            running = self
                .gate
                .changed
                .wait_timeout(running, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }

    fn gpu_unusable(&self) -> bool {
        self.disagrees.load(Ordering::SeqCst) || self.gpu_distrusted.load(Ordering::SeqCst)
    }

    pub fn download_from(mut self, sources: model::Sources) -> Self {
        self.source = Some(sources);
        self.model.set(model::initial_status_of(&self.groups()));
        self
    }

    pub fn download_too(mut self, group: model::Group) -> Self {
        self.more.push(group);
        if self.source.is_some() {
            self.model.set(model::initial_status_of(&self.groups()));
        }
        self
    }

    pub fn managed(mut self,groups:Vec<model::Group>)->Self{
        self.source=Some(model::Sources::ours());
        self.more=groups;
        self.model.set(model::initial_status_of(&self.groups()));
        self
    }

    fn groups(&self) -> Vec<model::Group> {
        if self.locations.selection.is_some(){return self.more.clone()}
        let Some(sources) = &self.source else { return Vec::new() };
        let mut groups = self.more.clone();
        groups.push(model::Group {
            dir: self.locations.models.clone(),
            files: self.files.clone(),
            sources: sources.clone(),
            optional: false,
        });
        groups
    }

    fn ensure_model(&self) -> Result<(), Error> {
        if self.source.is_none() {
            return Ok(());
        }
        if self.files_ok.load(Ordering::Acquire) {
            return Ok(());
        }
        let _turn = lock(&self.setting_up);
        if self.files_ok.load(Ordering::Acquire) {
            return Ok(());
        }
        if let ModelStatus::Failed { reason, setup: true } = self.model.get() {
            return Err(Error(reason));
        }
        // A saved selection must never authorize an experimental model, or
        // silently download a different main model when its file disappears.
        if let Some((pair, paths)) = &self.locations.selection {
            let check = || -> Result<(), String> {
                super::profiles::authorize(pair)?;
                for (i, path) in paths.iter().enumerate() {
                    if pair.0[i] != model::FILES[i].sha256 && pair.0[i] != model::BF16[i].sha256 {
                        super::profiles::checked(path, &pair.0[i])
                            .map_err(|why| format!("{}: {why}", if i == 0 { "EmbeddingGemma 2" } else { "mmproj" }))?;
                    }
                }
                Ok(())
            };
            if let Err(reason) = check() {
                self.model.set(ModelStatus::Failed { reason: reason.clone(), setup: true });
                return Err(Error(reason));
            }
        }
        let getting = matches!(
            self.model.get(),
            ModelStatus::Downloading { .. } | ModelStatus::Verifying
        );
        match model::ensure_all(&self.groups(), &self.model) {
            Ok(()) => {
                if getting {
                    crate::estimate::before_model_starts(&self.model);
                }
                self.files_ok.store(true, Ordering::Release);
                self.model.set(ModelStatus::Starting);
                Ok(())
            }
            Err(reason) if reason == model::AWAITING_CONSENT => Err(Error(reason)),
            Err(reason) => {
                self.model.set(ModelStatus::Failed {
                    reason: reason.clone(),
                    setup: true,
                });
                Err(Error(reason))
            }
        }
    }

    pub fn choose_device(&self, device: Device) {
        *lock(&self.device) = device;
    }

    fn connection(&self) -> Result<Connection, Error> {
        self.ensure_model()?;
        let mut running = lock(&self.running);
        if let Some(server) = running.as_mut() {
            let alive = server
                .child
                .as_mut()
                .is_none_or(|child| matches!(child.try_wait(), Ok(None)));
            let wrong_device = self.on_gpu.load(Ordering::SeqCst) && self.gpu_unusable();
            if alive && !wrong_device {
                return Ok(server.connection.clone());
            }
            if wrong_device {
                eprintln!("SeekGrain: the GPU's vectors differ from the processor's, so the model moves to the processor");
                self.generation.fetch_add(1, Ordering::SeqCst);
            }
            *running = None;
        }
        let (server, used) = start_or_fall_back(*lock(&self.device), |device| self.launch_new(device))?;
        *lock(&self.device) = used;
        let connection = server.connection.clone();
        *running = Some(server);
        Ok(connection)
    }

    fn found_gpu(&self) -> Option<FoundGpu> {
        self.gpu.get_or_init(|| find_gpu(&self.locations)).clone()
    }

    fn launch_new(&self, device: Device) -> Result<Running, Error> {
        let device = if self.shared_gpu().is_some() || self.gpu_unusable() {
            Device::Cpu
        } else {
            device
        };
        let gpu = self.found_gpu();
        let pinned = gpu.as_ref().filter(|gpu| gpu.pinned || !gpu.integrated).map(|gpu| gpu.id.as_str());
        self.model.set(ModelStatus::Starting);
        let mut server = launch(&self.locations, device, pinned).inspect_err(|e| {
            self.model.set(ModelStatus::Failed {
                reason: e.0.clone(),
                setup: self.locations.selection.is_some(),
            });
        })?;
        server.connection.generation = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        #[cfg(windows)]
        if let Some(child) = &server.child {
            crate::power::never_throttle(child);
        }
        let on_gpu = device == Device::Auto && self.gpu().is_some();
        self.on_gpu.store(on_gpu, Ordering::SeqCst);
        if on_gpu {
            self.model.set(ModelStatus::Preparing);
            self.gate.start(server.connection.generation);
            let check = Check {
                locations: self.locations.clone(),
                gpu: self.gpu().unwrap_or_default(),
                disagrees: self.disagrees.clone(),
                distrusted: self.gpu_distrusted.clone(),
                gate: self.gate.clone(),
                generation: server.connection.generation,
            };
            prime_in_the_background(server.connection.clone(), self.model.clone(), Some(check));
        } else {
            self.model.set(ModelStatus::Ready);
        }
        Ok(server)
    }

    fn lost(&self, generation: u64) {
        let mut running = lock(&self.running);
        if running
            .as_ref()
            .is_some_and(|server| server.connection.generation == generation)
        {
            *running = None;
        }
    }

    fn attempt(&self, batch: &[&Prepared]) -> Result<Vec<Result<Vec<f32>, String>>, Error> {
        let connection = self.connection()?;
        match self.post(&connection, batch)? {
            Ok(vectors) => Ok(vectors.into_iter().map(Ok).collect()),
            Err(_) if batch.len() > 1 => batch
                .iter()
                .map(|one| {
                    Ok(match self.post(&connection, &[*one])? {
                        Ok(mut vectors) => Ok(vectors.remove(0)),
                        Err(why) => Err(why),
                    })
                })
                .collect(),
            Err(why) => Ok(vec![Err(why)]),
        }
    }

    fn post(&self, connection: &Connection, batch: &[&Prepared]) -> Result<Result<Vec<Vec<f32>>, String>, Error> {
        request(connection, batch).map_err(|what| {
            self.lost(connection.generation);
            Error(format!("lost contact with the embedding server: {what}"))
        })
    }
}

fn request(connection: &Connection, batch: &[&Prepared]) -> Result<Result<Vec<Vec<f32>>, String>, String> {
    let inputs: Vec<Value> = batch
        .iter()
        .map(|prepared| match prepared {
            Prepared::Image(bytes) => json!({"content": [{
                "type": "image_url",
                "image_url": {"url": format!("data:image/bmp;base64,{}", STANDARD.encode(bytes))},
            }]}),
            Prepared::Audio(bytes) => json!({"content": [{
                "type": "input_audio",
                "input_audio": {"data": STANDARD.encode(bytes), "format": "wav"},
            }]}),
            Prepared::Text(text) => json!({"content": [{"type": "text", "text": text}]}),
        })
        .collect();
    let body = json!({"input": inputs, "encoding_format": "float"}).to_string();

    let mut response = connection
        .agent
        .post(&format!("{}/v1/embeddings", connection.url))
        .header("Authorization", &format!("Bearer {}", connection.key))
        .header("Content-Type", "application/json")
        .send(body.as_bytes())
        .map_err(|e| e.to_string())?;
    let status = response.status().as_u16();
    let reply = response.body_mut().with_config().limit(4<<20).read_to_string().map_err(|e| e.to_string())?;
    if status != 200 {
        return Ok(Err(format!("the model turned it down ({status}): {}", brief(&reply))));
    }
    parse_embeddings(&reply, batch.len()).map(Ok)
}

fn prime_in_the_background(connection: Connection, model: Arc<ModelState>, check: Option<Check>) {
    let spawned = thread::Builder::new().name("embedder-prime".into()).spawn({
        let model = model.clone();
        move || {
            let started = Instant::now();
            for batch in prime::batches() {
                let batch: Vec<&Prepared> = batch.iter().collect();
                if request(&connection, &batch).is_err() {
                    break;
                }
            }
            eprintln!("SeekGrain: the model is primed ({} ms)", started.elapsed().as_millis());
            if let Some(check) = check {
                let verdict = check_against_the_processor(&connection, &check);
                check.settle(verdict);
            }
            model.finish_preparing();
        }
    });
    if spawned.is_err() {
        model.finish_preparing();
    }
}

#[derive(Debug, PartialEq)]
enum Verdict {
    Agrees,
    Disagrees,
    /// The GPU didn't embed the check's inputs: it isn't used this time.
    GpuFailed(String),
    Unchecked(String),
}

struct Check {
    locations: Locations,
    gpu: String,
    disagrees: Arc<AtomicBool>,
    distrusted: Arc<AtomicBool>,
    gate: Arc<CheckGate>,
    generation: u64,
}

impl Check {
    /// Acts on the verdict, unless a newer server has taken over meanwhile, then lets requests through.
    fn settle(&self, verdict: Verdict) {
        let current = *self.gate.running.lock().unwrap_or_else(PoisonError::into_inner) == Some(self.generation);
        if current {
            match &verdict {
                Verdict::Agrees => self.gate.tell("agrees"),
                Verdict::Disagrees => {
                    self.disagrees.store(true, Ordering::SeqCst);
                    self.gate.tell("disagrees");
                }
                Verdict::GpuFailed(why) => {
                    eprintln!("SeekGrain: the GPU failed the check ({why}), so the processor is used until SeekGrain starts again");
                    self.distrusted.store(true, Ordering::SeqCst);
                    self.gate.tell("failed");
                }
                Verdict::Unchecked(why) => {
                    eprintln!(
                        "SeekGrain: the GPU couldn't be checked ({why}), so its vectors aren't trusted: the processor is used until SeekGrain starts again, and the check runs again then"
                    );
                    self.distrusted.store(true, Ordering::SeqCst);
                    self.gate.tell("unchecked");
                }
            }
        }
        self.gate.finish(self.generation);
    }
}

fn check_key(locations: &Locations, gpu: &str) -> String {
    format!(
        "{gpu}\t{}\t{}\t{}",
        gpu_driver(gpu).unwrap_or_else(|| "driver ?".into()),
        runtime_identity(&locations.runtime),
        locations.selection.as_ref().map_or_else(|| model_identity(&locations.models), |(pair,_)|pair.identity())
    )
}

fn runtime_identity(runtime: &Path) -> String {
    use sha2::{Digest, Sha256};
    let mut files: Vec<PathBuf> = fs::read_dir(runtime)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("dll") || e.eq_ignore_ascii_case("exe"))
        })
        .collect();
    files.sort();
    let mut hash = Sha256::new();
    for file in &files {
        let Ok(bytes) = fs::read(file) else { continue };
        hash.update(file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default().as_bytes());
        hash.update((bytes.len() as u64).to_le_bytes());
        hash.update(&bytes);
    }
    let digest = hash.finalize();
    format!("runtime {}", digest[..8].iter().map(|b| format!("{b:02x}")).collect::<String>())
}

fn model_identity(models: &Path) -> String {
    let of = |name: &str| {
        if let Some(pinned) = model::FILES.iter().find(|file| file.name == name)
            && let Some(hash) = model::verified_hash(models, pinned)
        {
            return format!("sha256:{}", &hash[..16]);
        }
        fs::metadata(models.join(name)).map_or_else(
            |_| "-".to_owned(),
            |meta| {
                let modified = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map_or(0, |d| d.as_secs());
                format!("{}@{modified}", meta.len())
            },
        )
    };
    format!("model {} {}", of(TEXT_MODEL), of(PICTURE_MODEL))
}

/// The GPU's vendor:device:revision and user-mode driver version, from DXGI (Windows' own list of
/// graphics adapters), for the adapter with the name llama.cpp reported.
#[cfg(windows)]
fn gpu_driver(name: &str) -> Option<String> {
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIDevice, IDXGIFactory1};
    use windows::core::Interface;
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
        let mut n = 0;
        while let Ok(adapter) = factory.EnumAdapters1(n) {
            n += 1;
            let Ok(desc) = adapter.GetDesc1() else { continue };
            let end = desc.Description.iter().position(|&c| c == 0).unwrap_or(desc.Description.len());
            let description = String::from_utf16_lossy(&desc.Description[..end]);
            if tidy_gpu_name(&description) != name && !description.contains(name) {
                continue;
            }
            let umd = adapter.CheckInterfaceSupport(&IDXGIDevice::IID).map_or(0, |v| v as u64);
            return Some(format!(
                "pci {:04x}:{:04x}:{:02x} driver {}.{}.{}.{}",
                desc.VendorId,
                desc.DeviceId,
                desc.Revision,
                umd >> 48,
                (umd >> 32) & 0xffff,
                (umd >> 16) & 0xffff,
                umd & 0xffff
            ));
        }
        None
    }
}

#[cfg(not(windows))]
fn gpu_driver(_name: &str) -> Option<String> {
    None
}

const AGREEMENT: f64 = 0.999;

fn check_against_the_processor(gpu: &Connection, check: &Check) -> Verdict {
    let file = check.locations.log.parent().and_then(Path::parent).map(|dir| dir.join("gpu-check.txt"));
    let key = check_key(&check.locations, &check.gpu);
    let known = file.as_ref().and_then(|file| std::fs::read_to_string(file).ok()).unwrap_or_default();
    if let Some(line) = known.lines().find(|line| line.starts_with(&format!("{key}\t"))) {
        return if line.ends_with("\tdisagrees") { Verdict::Disagrees } else { Verdict::Agrees };
    }
    let started = Instant::now();
    let processor = match launch(&check.locations, Device::Cpu, None) {
        Ok(server) => server,
        Err(e) => return Verdict::Unchecked(format!("the processor-only server didn't start: {}", e.0)),
    };
    let mut least = 1.0f64;
    for input in prime::agreement_inputs() {
        let on_gpu = match request(gpu, &[&input]) {
            Ok(Ok(mut vectors)) if !vectors.is_empty() => vectors.remove(0),
            Ok(Err(why)) | Err(why) => return Verdict::GpuFailed(why),
            Ok(Ok(_)) => return Verdict::GpuFailed("no vector".into()),
        };
        let on_cpu = match request(&processor.connection, &[&input]) {
            Ok(Ok(mut vectors)) if !vectors.is_empty() => vectors.remove(0),
            Ok(Err(why)) | Err(why) => return Verdict::Unchecked(format!("the processor didn't embed: {why}")),
            Ok(Ok(_)) => return Verdict::Unchecked("the processor gave no vector".into()),
        };
        least = least.min(cosine(&on_gpu, &on_cpu));
    }
    drop(processor);
    let agrees = least >= AGREEMENT;
    eprintln!(
        "SeekGrain: {} against the processor: least cosine {least:.6} ({}; {} ms)",
        check.gpu,
        if agrees { "the GPU is kept" } else { "the processor is used" },
        started.elapsed().as_millis()
    );
    let line = format!("{key}\t{least:.6}\t{}\n", if agrees { "agrees" } else { "disagrees" });
    if let Some(file) = file {
        let _ = std::fs::write(&file, known + &line);
    }
    if agrees { Verdict::Agrees } else { Verdict::Disagrees }
}

fn cosine(a: &[f32], b: &[f32]) -> f64 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    let dot: f64 = a.iter().zip(b).map(|(x, y)| f64::from(*x) * f64::from(*y)).sum();
    let norm = |v: &[f32]| v.iter().map(|x| f64::from(*x).powi(2)).sum::<f64>().sqrt();
    let norms = norm(a) * norm(b);
    if norms > 0.0 { dot / norms } else { 0.0 }
}

impl Backend for LlamaServer {
    fn start(&self) -> Result<(), Error> {
        self.connection().map(drop)
    }

    fn embed_batch(&self, batch: &[&Prepared]) -> Result<Vec<Result<Vec<f32>, String>>, Error> {
        // Counted before the server is looked up, so `release_if_idle` (which checks under the same lock
        // as `connection`) never stops a server a request is about to use or is using.
        self.busy.fetch_add(1, Ordering::SeqCst);
        let _in_flight = InFlight(self);
        self.wait_for_the_check();
        for _ in 0..RETRIES_AFTER_A_CHANGE {
            let before = self.generation.load(Ordering::SeqCst);
            match self.attempt(batch) {
                Err(_) if self.generation.load(Ordering::SeqCst) != before => {
                    #[cfg(test)]
                    RETRIED.fetch_add(1, Ordering::SeqCst);
                    continue;
                }
                result => return result,
            }
        }
        self.attempt(batch)
    }

    fn stop(&self) {
        *lock(&self.running) = None;
    }

    fn release_if_idle(&self, idle: Duration) -> bool {
        let mut running = lock(&self.running);
        if running.is_none() || self.busy.load(Ordering::SeqCst) > 0 || lock(&self.last_used).elapsed() < idle {
            return false;
        }
        if matches!(self.model.get(), ModelStatus::Preparing) {
            return false;
        }
        *running = None;
        true
    }

    fn is_running(&self) -> bool {
        lock(&self.running).is_some()
    }

    #[cfg(test)]
    fn process_id(&self) -> Option<u32> {
        lock(&self.running).as_ref().and_then(|server| server.child.as_ref()).map(std::process::Child::id)
    }

    fn set_device(&self, device: Device) -> Result<(), Error> {
        let mut running = lock(&self.running);
        let mut current = lock(&self.device);
        let alive = running.as_mut().is_some_and(|server| {
            server
                .child
                .as_mut()
                .is_none_or(|child| matches!(child.try_wait(), Ok(None)))
        });
        if *current == device && alive {
            return Ok(());
        }
        *current = device;
        self.generation.fetch_add(1, Ordering::SeqCst);
        *running = None;
        *running = Some(self.launch_new(device)?);
        Ok(())
    }

    fn gpu(&self) -> Option<String> {
        self.found_gpu()
            .filter(|gpu| !gpu.integrated || gpu.pinned)
            .map(|gpu| gpu.name)
    }

    fn shared_gpu(&self) -> Option<String> {
        self.found_gpu()
            .filter(|gpu| gpu.integrated && !gpu.pinned)
            .map(|gpu| gpu.name)
    }

    fn gpu_check(&self) -> Option<String> {
        self.gate.outcome().map(str::to_owned)
    }

    fn model_status(&self) -> ModelStatus {
        self.model.get()
    }

    fn retry_setup(&self) -> bool {
        match self.model.get() {
            ModelStatus::Failed { setup: true, .. } | ModelStatus::AwaitingConsent { .. } if self.source.is_some() => {
                self.model.set(model::initial_status_of(&self.groups()));
            }
            ModelStatus::Failed { setup: false, .. } => self.model.set(ModelStatus::Starting),
            _ => return false,
        }
        true
    }

    fn max_batch(&self) -> usize {
        SLOTS
    }
}

fn start_or_fall_back<T>(
    device: Device,
    mut start: impl FnMut(Device) -> Result<T, Error>,
) -> Result<(T, Device), Error> {
    match start(device) {
        Ok(server) => Ok((server, device)),
        Err(first) if device == Device::Auto => {
            eprintln!("SeekGrain: the embedding model couldn't start on the GPU, so the processor is used: {first}");
            start(Device::Cpu)
                .map(|server| (server, Device::Cpu))
                .map_err(|_| first)
        }
        Err(e) => Err(e),
    }
}

fn device_args(device: Device, pinned: Option<&str>) -> Vec<String> {
    match device {
        Device::Auto => {
            let mut args = Vec::with_capacity(4);
            if let Some(id) = pinned {
                args.extend(["-dev".to_owned(), id.to_owned()]);
            }
            args.extend(["-ngl".to_owned(), "all".to_owned()]);
            args
        }
        Device::Cpu => ["-dev", "none", "-ngl", "0"].map(str::to_owned).to_vec(),
    }
}

#[derive(Clone, Debug, PartialEq)]
struct FoundGpu {
    id: String,
    name: String,
    integrated: bool,
    /// Chosen with `SEEKGRAIN_LLAMA_DEVICE` instead of picked automatically, so `-dev` is passed to
    /// llama.cpp to make it use this one.
    pinned: bool,
}

fn device_override() -> Option<String> {
    if cfg!(any(test, feature = "device-override")) {
        std::env::var("SEEKGRAIN_LLAMA_DEVICE").ok()
    } else {
        None
    }
}

fn find_gpu(locations: &Locations) -> Option<FoundGpu> {
    let mut command = Command::new(locations.server());
    command
        .current_dir(&locations.runtime)
        .arg("--list-devices")
        .stdin(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let output = command.output().ok()?;
    let gpus: Vec<FoundGpu> = listed_devices(&String::from_utf8_lossy(&output.stdout))
        .into_iter()
        .map(|device| FoundGpu {
            integrated: is_integrated(&device.name),
            name: tidy_gpu_name(&device.name),
            id: device.id,
            pinned: false,
        })
        .collect();
    let wanted = device_override();
    let (chosen, pinned) = choose(&gpus, wanted.as_deref())?;
    let mut gpu = chosen.clone();
    gpu.pinned = pinned;
    Some(gpu)
}

/// Picks the GPU to tell the user about. A discrete GPU is preferred over an integrated one, and
/// `SEEKGRAIN_LLAMA_DEVICE` (a device id like `Vulkan1`, an index, or part of a name) wins
/// over both.
fn choose<'a>(gpus: &'a [FoundGpu], wanted: Option<&str>) -> Option<(&'a FoundGpu, bool)> {
    if let Some(wanted) = wanted.map(str::trim).filter(|wanted| !wanted.is_empty()) {
        let found = gpus
            .iter()
            .find(|gpu| gpu.id.eq_ignore_ascii_case(wanted))
            .or_else(|| wanted.parse::<usize>().ok().and_then(|index| gpus.get(index)))
            .or_else(|| {
                let wanted = wanted.to_lowercase();
                gpus.iter().find(|gpu| gpu.name.to_lowercase().contains(&wanted))
            });
        if let Some(found) = found {
            return Some((found, true));
        }
        eprintln!("SeekGrain: no GPU matches SEEKGRAIN_LLAMA_DEVICE={wanted}; picking one automatically");
    }
    gpus.iter()
        .find(|gpu| !gpu.integrated)
        .or_else(|| gpus.first())
        .map(|gpu| (gpu, false))
}

#[cfg(any(target_os = "linux", windows))]
fn is_integrated(name: &str) -> bool {
    use ash::vk;
    unsafe {
        let Ok(entry) = ash::Entry::load() else { return false };
        let app = vk::ApplicationInfo::default().api_version(vk::API_VERSION_1_0);
        let Ok(instance) = entry.create_instance(&vk::InstanceCreateInfo::default().application_info(&app), None)
        else {
            return false;
        };
        let integrated = instance
            .enumerate_physical_devices()
            .unwrap_or_default()
            .into_iter()
            .find_map(|device| {
                let properties = instance.get_physical_device_properties(device);
                let device_name = properties.device_name_as_c_str().ok()?.to_str().ok()?;
                same_gpu(device_name, name).then_some(properties.device_type == vk::PhysicalDeviceType::INTEGRATED_GPU)
            });
        instance.destroy_instance(None);
        integrated.unwrap_or(false)
    }
}

#[cfg(not(any(target_os = "linux", windows)))]
fn is_integrated(_name: &str) -> bool {
    false
}

/// The same card is spelled differently by each backend (`Arc(tm)` against `Arc(TM)`, or with the
/// chip's code added, `... A770 Graphics (DG2)`), so compare names by their letters and digits only.
fn same_gpu(a: &str, b: &str) -> bool {
    let (a, b) = (gpu_key(a), gpu_key(b));
    a == b || (a.len() >= 12 && b.len() >= 12 && (a.starts_with(&b) || b.starts_with(&a)))
}

fn gpu_key(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ListedDevice {
    id: String,
    name: String,
}

fn listed_devices(listing: &str) -> Vec<ListedDevice> {
    listing
        .lines()
        .skip_while(|line| !line.trim().starts_with("Available devices"))
        .skip(1)
        .filter_map(|line| {
            let (id, rest) = line.trim().split_once(": ")?;
            if id.is_empty() || id.starts_with("CPU") || id.starts_with("BLAS") || id.contains(char::is_whitespace) {
                return None;
            }
            let name = rest.rfind(" (").map_or(rest, |end| &rest[..end]).trim();
            (!name.is_empty()).then(|| ListedDevice {
                id: id.to_owned(),
                name: name.to_owned(),
            })
        })
        .collect()
}

fn tidy_gpu_name(name: &str) -> String {
    let Some((product, chip)) = name.strip_suffix(')').and_then(|rest| rest.rsplit_once(" (RADV ")) else {
        return name.to_owned();
    };
    let known: Vec<&str> = product.split_whitespace().filter(|word| *word != "Unknown").collect();
    let is_named = product.split_whitespace().count() == known.len() && !known.is_empty();
    if is_named {
        return known.join(" ");
    }
    known
        .into_iter()
        .chain([chip.trim()])
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn parse_embeddings(reply: &str, expected: usize) -> Result<Vec<Vec<f32>>, String> {
    let reply: Value = serde_json::from_str(reply).map_err(|e| format!("unreadable reply: {e}"))?;
    let data = reply["data"].as_array().ok_or("the reply has no data")?;
    if data.len() != expected {
        return Err(format!("{} vectors came back for {expected} inputs", data.len()));
    }
    let mut vectors = vec![Vec::new(); expected];
    for entry in data {
        let index = entry["index"].as_u64().ok_or("a vector has no index")? as usize;
        let numbers = entry["embedding"].as_array().ok_or("a vector has no numbers")?;
        let slot = vectors.get_mut(index).ok_or("a vector has an index out of range")?;
        *slot = numbers.iter().map(|n| n.as_f64().unwrap_or(f64::NAN) as f32).collect();
    }
    Ok(vectors)
}

fn brief(text: &str) -> String {
    let text = text.trim();
    match text.char_indices().nth(200) {
        Some((end, _)) => format!("{}...", &text[..end]),
        None => text.to_owned(),
    }
}

fn server_threads() -> usize {
    thread::available_parallelism().map_or(4, |n| n.get()).min(8)
}

enum Start {
    PortTaken(Error),
    Failed(Error),
}

impl From<Error> for Start {
    fn from(error: Error) -> Self {
        Start::Failed(error)
    }
}

fn launch(locations: &Locations, device: Device, pinned: Option<&str>) -> Result<Running, Error> {
    if let Some(problem) = locations.problem() {
        return Err(Error(problem));
    }
    let mut tries = 1;
    loop {
        match start(locations, device, pinned) {
            Ok(server) => return Ok(server),
            Err(Start::PortTaken(_)) if tries < PORT_TRIES => tries += 1,
            Err(Start::PortTaken(error) | Start::Failed(error)) => return Err(error),
        }
    }
}

pub(super) fn probe(locations:&Locations)->Result<(),String>{
    let mut loc=locations.clone();
    loc.log.set_file_name("model-probe.log");
    let mut server=launch(&loc,Device::Cpu,None).map_err(|e|e.0)?;
    server.connection.agent=loopback_agent(Some(Duration::from_secs(35)));
    let mut vectors:Vec<Vec<f32>>=Vec::new();
    let mut inputs=prime::agreement_inputs();
    inputs.push(Prepared::Text(super::documents::query_prompt("water flowing through a mountain river")));
    for (input,label) in inputs.iter().zip(["text","image","audio","query"]) {
        let v=request(&server.connection,&[input]).and_then(|r|r).map_err(|e|format!("{label}: {e}"))?.remove(0);
        if v.len()!=768 || !v.iter().all(|x|x.is_finite()) || crate::vectors::record_from(&v).is_none(){
            return Err(format!("{label}: expected 768 finite values and usable 256-dimensional prefix"))
        }
        for other in &vectors {
            let c=cosine(&v[..256],&other[..256]);
            if !c.is_finite() || c.abs()>=0.99999{return Err(format!("{label}: degenerate cross-modal embeddings"))}
        }
        vectors.push(v);
    }
    Ok(())
}

fn start(locations: &Locations, device: Device, pinned: Option<&str>) -> Result<Running, Start> {
    let mut pins=Vec::new();
    if let Some((pair,paths))=&locations.selection{
        if !locations.log.ends_with("model-probe.log"){super::profiles::authorize(pair).map_err(Error)?;}
        for (path,hash) in paths.iter().zip(&pair.0) {
            pins.push(super::profiles::checked(path,hash).map_err(Error)?);
        }
    }
    let port = TcpListener::bind(("127.0.0.1", 0))
        .and_then(|listener| listener.local_addr())
        .map_err(|e| Error(format!("no free port for the embedding server: {e}")))?
        .port();
    let key = secret();

    if let Some(folder) = locations.log.parent() {
        let _ = fs::create_dir_all(folder);
    }
    let log =
        File::create(&locations.log).map_err(|e| Error(format!("can't write {}: {e}", locations.log.display())))?;
    let log_for_errors = log.try_clone().map_err(|e| Error(e.to_string()))?;

    let threads = server_threads().to_string();
    let mut command = Command::new(locations.server());
    command
        .current_dir(&locations.runtime)
        .args(["-m"])
        .arg(locations.model_path(0))
        .arg("--mmproj")
        .arg(locations.model_path(1))
        .args(["--embedding", "--pooling", "mean"])
        .args(device_args(device, pinned))
        .args(["-np", &SLOTS.to_string(), "-c", &(SLOTS * TOKENS_PER_SLOT).to_string()])
        .args(["-b", &TOKENS_PER_SLOT.to_string(), "-ub", &TOKENS_PER_SLOT.to_string()])
        .args(["--image-min-tokens", "1", "--image-max-tokens", "1024"])
        .args(["-t", &threads, "-tb", &threads])
        .args(["--host", "127.0.0.1", "--port", &port.to_string()])
        .env("LLAMA_API_KEY", &key)
        .args(["--no-webui", "--no-slots", "-lv", "2"])
        // Skip the fit check and the warm-up run: together they cost 0.4 s of a 1.6 s start.
        .args(["--fit", "off", "--no-warmup"])
        .stdin(Stdio::null())
        .stdout(log)
        .stderr(log_for_errors);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x0000_4000;
        command.creation_flags(CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // SAFETY: only `setpriority` is called between the fork and the exec, which is safe there.
        unsafe {
            command.pre_exec(|| {
                libc::setpriority(libc::PRIO_PROCESS, 0, 5);
                Ok(())
            });
        }
    }
    let mut child = command
        .spawn()
        .map_err(|e| Error(format!("can't start {}: {e}", locations.server().display())))?;
    #[cfg(windows)]
    if locations.selection.is_some() {
        if !super::process_group::limit(&child){
            let _=child.kill();let _=child.wait();
            return Err(Error("Model process limits unavailable".into()).into())
        }
    }else{super::process_group::tie_to_app(&child);}
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    super::watchdog::tie_to_app(&child);

    let mut server = Running {
        _pins: pins,
        child: Some(child),
        connection: Connection {
            agent: loopback_agent(Some(Duration::from_secs(300))),
            url: format!("http://127.0.0.1:{port}"),
            key,
            generation: 0,
        },
    };

    let probe = loopback_agent(Some(Duration::from_secs(2)));
    let started = Instant::now();
    loop {
        if let Some(status) = server.child.as_mut().and_then(|child| child.try_wait().ok().flatten()) {
            let tail = tail_of(&locations.log);
            let error = Error(format!(
                "the embedding server stopped while starting ({status}); its log, {}, ends: {tail}",
                locations.log.display(),
            ));
            return Err(if tail.contains(PORT_TAKEN) {
                Start::PortTaken(error)
            } else {
                Start::Failed(error)
            });
        }
        let ready = probe
            .get(&format!("{}/health", server.connection.url))
            .call()
            .is_ok_and(|response| response.status().as_u16() == 200);
        if ready {
            let ours = probe
                .get(&format!("{}/v1/models", server.connection.url))
                .header("Authorization", &format!("Bearer {}", server.connection.key))
                .call()
                .is_ok_and(|response| response.status().as_u16() == 200);
            if ours {
                return Ok(server);
            }
            return Err(Start::PortTaken(Error(format!(
                "another program answered on port {port}"
            ))));
        }
        if started.elapsed() > if locations.log.ends_with("model-probe.log"){ Duration::from_secs(40) }else{START_TIMEOUT} {
            return Err(Error(format!(
                "the embedding server didn't get ready within {START_TIMEOUT:?}"
            ))
            .into());
        }
        thread::sleep(Duration::from_millis(100));
    }
}

pub(crate) fn secret() -> String {
    (0..4)
        .map(|round| {
            let mut hasher = RandomState::new().build_hasher();
            hasher.write_u32(round);
            format!("{:016x}", hasher.finish())
        })
        .collect()
}

fn tail_of(path: &Path) -> String {
    let read = || -> std::io::Result<String> {
        let mut file = File::open(path)?;
        let length = file.metadata()?.len();
        file.seek(SeekFrom::Start(length.saturating_sub(600)))?;
        let mut text = String::new();
        let _ = file.take(600).read_to_string(&mut text);
        Ok(text)
    };
    read().map(|text| text.trim().replace('\n', " | ")).unwrap_or_default()
}

fn loopback_agent(timeout: Option<Duration>) -> ureq::Agent {
    ureq::Agent::config_builder()
        .proxy(None)
        .max_redirects(0)
        .timeout_global(timeout)
        .http_status_as_error(false)
        .build()
        .into()
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_local_server_is_reached_without_a_proxy() {
        assert!(super::loopback_agent(Some(Duration::from_secs(2))).config().proxy().is_none());
        assert!(super::loopback_agent(None).config().proxy().is_none());
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/health", listener.local_addr().unwrap());
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(&mut stream);
            let mut headers = String::new();
            while !headers.ends_with("\r\n\r\n") {
                assert_ne!(reader.read_line(&mut headers).unwrap(), 0);
            }
            assert!(headers.starts_with("GET /health HTTP/1.1"));
            write!(stream, "HTTP/1.1 302 Found\r\nLocation: /other\r\nContent-Length: 0\r\n\r\n").unwrap();
        });
        let response = super::loopback_agent(Some(Duration::from_secs(2))).get(&url).call().unwrap();
        assert_eq!(response.status().as_u16(), 302);
        server.join().unwrap();
    }

    use std::{
        io::{BufRead, BufReader, Write},
        sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        },
    };

    use super::*;

    fn bare_server(tag: &str) -> LlamaServer {
        let dir = std::env::temp_dir().join(format!("seekgrain-llama-{tag}"));
        LlamaServer::new(Locations { selection: None, runtime: dir.clone(), models: dir.clone(), log: dir.join("logs").join("x.log") })
    }

    #[test]
    fn requests_wait_for_the_gpu_check() {
        let server = Arc::new(bare_server("gate"));
        server.gate.start(7);
        let waiter = {
            let server = server.clone();
            std::thread::spawn(move || {
                let started = Instant::now();
                server.wait_for_the_check_within(Duration::from_secs(20));
                started.elapsed()
            })
        };
        std::thread::sleep(Duration::from_millis(150));
        assert!(!server.gate.finish(6), "an older server's check is not the one running");
        std::thread::sleep(Duration::from_millis(150));
        assert!(!waiter.is_finished(), "the request still waits");
        assert!(server.gate.finish(7));
        let waited = waiter.join().unwrap();
        assert!(waited >= Duration::from_millis(250), "{waited:?}");
        assert!(!server.gpu_unusable());
    }

    #[test]
    fn a_check_that_takes_too_long_moves_the_model_to_the_processor() {
        let server = bare_server("gate-timeout");
        server.gate.start(1);
        server.wait_for_the_check_within(Duration::from_millis(100));
        assert!(server.gpu_unusable());
        assert!(server.gate.running.lock().unwrap().is_none());
    }

    #[test]
    fn a_gpu_that_could_not_be_checked_is_not_used() {
        for (verdict, outcome, unusable) in [
            (Verdict::Agrees, "agrees", false),
            (Verdict::Disagrees, "disagrees", true),
            (Verdict::GpuFailed("no vector".into()), "failed", true),
            (Verdict::Unchecked("the processor-only server didn't start".into()), "unchecked", true),
        ] {
            let server = bare_server("unchecked");
            server.gate.start(3);
            assert_eq!(server.gpu_check().as_deref(), Some("running"));
            let check = Check {
                locations: server.locations.clone(),
                gpu: "Some GPU".into(),
                disagrees: server.disagrees.clone(),
                distrusted: server.gpu_distrusted.clone(),
                gate: server.gate.clone(),
                generation: 3,
            };
            check.settle(verdict);
            assert_eq!(server.gpu_unusable(), unusable, "{outcome}");
            assert_eq!(server.gpu_check().as_deref(), Some(outcome));
            // Requests no longer wait, whatever the verdict.
            assert!(server.gate.running.lock().unwrap().is_none());
        }
        let server = bare_server("unchecked-timeout");
        server.gate.start(1);
        server.wait_for_the_check_within(Duration::from_millis(50));
        assert_eq!(server.gpu_check().as_deref(), Some("timedOut"));
    }

    #[test]
    fn a_verified_model_is_named_by_its_pinned_hash() {
        let dir = std::env::temp_dir().join("seekgrain-llama-model-key");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(TEXT_MODEL), b"not the real model").unwrap();
        let unverified = model_identity(&dir);
        assert!(unverified.contains("18@"), "{unverified}");
        assert!(!unverified.contains("sha256:"), "{unverified}");
    }

    #[test]
    fn the_check_is_remembered_per_driver_build_and_model() {
        let dir = std::env::temp_dir().join("seekgrain-llama-key");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("llama-server.exe"), b"one").unwrap();
        fs::write(dir.join("ggml-vulkan.dll"), b"vulkan 1").unwrap();
        fs::write(dir.join(TEXT_MODEL), b"model").unwrap();
        let locations = Locations { selection: None, runtime: dir.clone(), models: dir.clone(), log: dir.join("logs").join("x.log") };
        let first = check_key(&locations, "Some GPU");
        assert_eq!(first, check_key(&locations, "Some GPU"));
        // A rebuilt Vulkan backend of the same size is another build.
        fs::write(dir.join("ggml-vulkan.dll"), b"vulkan 2").unwrap();
        let second = check_key(&locations, "Some GPU");
        assert_ne!(first, second);
        assert!(second.starts_with("Some GPU	"));
    }

    #[test]
    fn replies_reordered_by_index() {
        let reply = r#"{"data":[{"index":1,"embedding":[3,4]},{"index":0,"embedding":[1.5,2]}]}"#;
        assert_eq!(parse_embeddings(reply, 2).unwrap(), [vec![1.5, 2.0], vec![3.0, 4.0]]);
        assert!(parse_embeddings(reply, 3).is_err());
        assert!(parse_embeddings("not json", 1).is_err());
        assert!(parse_embeddings(r#"{"data":[{"index":5,"embedding":[1]}]}"#, 1).is_err());
    }

    #[test]
    fn parses_gpu_name() {
        let listing = "Available devices:\n  Vulkan0: NVIDIA GeForce RTX 3070 Ti (8017 MiB, 7249 MiB free)\n";
        let devices = listed_devices(listing);
        assert_eq!(devices.len(), 1);
        assert_eq!(devices[0].id, "Vulkan0");
        assert_eq!(devices[0].name, "NVIDIA GeForce RTX 3070 Ti");

        let two = "Available devices:\n  Vulkan0: AMD Radeon(TM) Graphics (2048 MiB, 1900 MiB free)\n  Vulkan1: Other (1 MiB, 1 MiB free)\n  CPU: Some CPU (0 MiB, 0 MiB free)\n";
        let devices = listed_devices(two);
        assert_eq!(devices.len(), 2, "{devices:?}");
        assert_eq!(devices[0].name, "AMD Radeon(TM) Graphics");
        assert_eq!(devices[1].name, "Other");
        assert_eq!(
            tidy_gpu_name("AMD Radeon Graphics (RADV RENOIR)"),
            "AMD Radeon Graphics"
        );
        assert_eq!(
            tidy_gpu_name("Intel(R) Arc(tm) A770 Graphics"),
            "Intel(R) Arc(tm) A770 Graphics"
        );
        assert_eq!(
            gpu_key("Intel(R) Arc(tm) A770 Graphics"),
            gpu_key("Intel(R) Arc(TM) A770 Graphics")
        );
        assert!(same_gpu(
            "Intel(R) Arc(tm) A770 Graphics (DG2)",
            "Intel(R) Arc(TM) A770 Graphics"
        ));
    }

    #[test]
    fn prefers_a_discrete_gpu() {
        let gpus = [
            FoundGpu {
                id: "Vulkan0".into(),
                name: "AMD Radeon Graphics".into(),
                integrated: true,
                pinned: false,
            },
            FoundGpu {
                id: "Vulkan1".into(),
                name: "Intel(R) Arc(tm) A770 Graphics".into(),
                integrated: false,
                pinned: false,
            },
        ];
        assert_eq!(
            choose(&gpus, None).map(|(gpu, pinned)| (gpu.id.as_str(), pinned)),
            Some(("Vulkan1", false))
        );
        assert_eq!(
            choose(&gpus, Some("Vulkan0")).map(|(gpu, pinned)| (gpu.id.as_str(), pinned)),
            Some(("Vulkan0", true))
        );
        assert_eq!(
            choose(&gpus, Some("arc")).map(|(gpu, pinned)| (gpu.id.as_str(), pinned)),
            Some(("Vulkan1", true))
        );
        assert_eq!(
            choose(&gpus, Some("1")).map(|(gpu, pinned)| (gpu.id.as_str(), pinned)),
            Some(("Vulkan1", true))
        );
        assert_eq!(
            choose(&gpus, Some("nothing")).map(|(gpu, _)| gpu.id.as_str()),
            Some("Vulkan1")
        );
        assert_eq!(
            choose(&gpus[..1], None).map(|(gpu, _)| gpu.id.as_str()),
            Some("Vulkan0")
        );
    }

    fn fake_server(requests: Arc<AtomicUsize>) -> Connection {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                let requests = requests.clone();
                thread::spawn(move || {
                    let mut reader = BufReader::new(stream.try_clone().unwrap());
                    loop {
                        let mut length = 0;
                        let mut line = String::new();
                        loop {
                            line.clear();
                            if reader.read_line(&mut line).unwrap_or(0) == 0 {
                                return;
                            }
                            if line == "\r\n" {
                                break;
                            }
                            if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                                length = value.trim().parse().unwrap();
                            }
                        }
                        let mut body = vec![0; length];
                        reader.read_exact(&mut body).unwrap();
                        let body = String::from_utf8(body).unwrap();
                        requests.fetch_add(1, Ordering::SeqCst);
                        if body.contains("crash") {
                            return;
                        }
                        let (status, reply) = if body.contains("reject") {
                            ("400 Bad Request", r#"{"error":"no good"}"#.to_owned())
                        } else {
                            let inputs = body.matches("\"content\"").count();
                            let data: Vec<_> = (0..inputs)
                                .map(|i| json!({"index": i, "embedding": vec![i as f64 + 1.0; 4]}))
                                .collect();
                            ("200 OK", json!({"data": data}).to_string())
                        };
                        write!(
                            stream,
                            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{reply}",
                            reply.len()
                        )
                        .unwrap();
                    }
                });
            }
        });
        Connection {
            agent: loopback_agent(None),
            url: format!("http://127.0.0.1:{port}"),
            key: "k".into(),
            generation: 0,
        }
    }

    fn server_at(connection: Connection) -> LlamaServer {
        let server = LlamaServer::new(Locations {
            selection: None,
            runtime: PathBuf::new(),
            models: PathBuf::new(),
            log: PathBuf::new(),
        });
        *lock(&server.running) = Some(Running {
            _pins: vec![],
            child: None,
            connection,
        });
        server
    }

    fn text(content: &str) -> Prepared {
        Prepared::Text(content.to_owned())
    }

    #[test]
    fn rejected_batch_retried_one_by_one() {
        let requests = Arc::new(AtomicUsize::new(0));
        let server = server_at(fake_server(requests.clone()));
        let (good, bad, also_good) = (text("fine"), text("reject me"), text("fine too"));
        let out = server.embed_batch(&[&good, &bad, &also_good]).unwrap();
        assert!(out[0].is_ok() && out[2].is_ok());
        assert!(out[1].as_ref().unwrap_err().contains("400"), "{:?}", out[1]);
        assert_eq!(requests.load(Ordering::SeqCst), 1 + 3);
    }

    #[test]
    fn released_only_when_idle_and_not_in_use() {
        let requests = Arc::new(AtomicUsize::new(0));
        let server = server_at(fake_server(requests.clone()));
        server.embed_batch(&[&text("fine")]).unwrap();
        assert!(!server.release_if_idle(Duration::from_secs(3600)), "used a moment ago");
        server.busy.fetch_add(1, Ordering::SeqCst);
        assert!(!server.release_if_idle(Duration::ZERO), "a request is in flight");
        server.busy.fetch_sub(1, Ordering::SeqCst);
        assert!(server.is_running());
        assert!(server.release_if_idle(Duration::ZERO));
        assert!(!server.is_running());
        assert!(!server.release_if_idle(Duration::ZERO), "nothing left to release");
    }
}
