mod audio;
#[cfg(target_os = "macos")]
mod avfoundation;
pub mod code;
mod demux;
mod documents;
mod epub;
#[cfg(test)]
pub(crate) mod fixtures;
#[cfg(target_os = "linux")]
pub mod gstreamer;
#[cfg(target_os = "linux")]
pub mod heif;
#[cfg(target_os = "macos")]
mod imageio;
mod iwork;
mod llama;
mod gguf;
mod switch_dialog;
pub mod profiles;
pub mod model;
mod office;
mod opendocument;
pub(crate) mod outline;
pub(crate) mod overview;
mod picture;
mod pipeline;
mod prepare;
mod prime;
#[cfg(windows)]
mod process_group;
mod raw;
mod resample;
mod rtf;
mod scans;
pub mod standin;
#[cfg(windows)]
mod video;
#[cfg(any(target_os = "macos", target_os = "linux"))]
pub mod watchdog;
#[cfg(windows)]
mod wic;

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use crate::vectors::{Located, Record};

pub(crate) use documents::entity;
pub use llama::Locations;
pub(crate) use llama::secret;
pub use model::{ModelState, ModelStatus};
pub use office::shown_sheets;
pub(crate) use opendocument::is_encrypted;
#[cfg(target_os = "linux")]
pub use picture::decode_within_limits;
pub use pipeline::{GENTLE_SLOWDOWN, Pipeline};
pub use prepare::{MOST_PIECES, Prepared, ReadText, Unit, passages, prepare, sample};
#[cfg(target_os = "linux")]
pub use raw::{EXTENSIONS as RAW_EXTENSIONS, decode as raw_photo};

#[cfg(target_os = "macos")]
pub fn video_frame(path: &std::path::Path) -> Option<Vec<u8>> {
    let mut frame = None;
    avfoundation::frames_at(path, &[0.1], &mut |unit| {
        if let prepare::Prepared::Image(bytes) = unit.input {
            frame = Some(bytes);
        }
        false
    })
    .ok()?;
    frame
}

pub fn content_identity() -> ContentIdentity {
    let pins = |files: &[model::ModelFile]| files.iter().map(|file| file.sha256).collect::<Vec<_>>().join("+");
    ContentIdentity {
        ocr: pins(&model::OCR_FILES),
        text: documents::identity(),
        code: code::identity(),
        sound: audio::identity(),
        #[cfg(windows)]
        video: video::identity(),
        #[cfg(not(windows))]
        video: String::new(),
        #[cfg(windows)]
        legacy_video: video::LEGACY_IDENTITY,
        #[cfg(not(windows))]
        legacy_video: "",
    }
}

pub struct ContentIdentity {
    pub ocr: String,
    pub text: String,
    pub code: String,
    pub sound: String,
    pub video: String,
    pub legacy_video: &'static str,
}

pub const DEFAULT_MODEL_NAME: &str = "google/embeddinggemma-2, Q8_0, llama.cpp, 140 image tokens, 256 dimensions; pictures, a video frame per shot, 30 s of sound every 25 s, passages of text";
pub const IMAGE_TOKENS: u32 = 140;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Device {
    Auto,
    Cpu,
}

#[derive(Clone, Debug)]
pub struct Item {
    pub path: PathBuf,
    pub words_only: bool,
    pub shallow: bool,
}

fn display_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

#[derive(Debug, PartialEq)]
pub enum Outcome {
    Vectors(Vec<Located>, Option<String>, PageTexts),
    NoVector(String),
    Words(Option<String>, PageTexts),
}

pub type PageTexts = Vec<(u64, String)>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(pub String);

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

pub trait Embedder: Send + Sync {
    fn embed(
        &self,
        items: &[Item],
        stop: &(dyn Fn() -> bool + Sync),
        done: &mut dyn FnMut(usize, Outcome),
    ) -> Result<(), Error>;

    fn embed_query(&self, _text: &str) -> Result<Record, Error> {
        Err(Error("Searching isn't available.".into()))
    }

    fn embed_sound_query(&self, text: &str) -> Result<Record, Error> {
        self.embed_query(text)
    }

    fn embed_example(&self, path: &Path, from: usize, to: usize) -> Result<(Vec<Record>, usize), Error> {
        let mut outcome = None;
        self.embed(
            &[Item {
                path: path.to_owned(),
                words_only: false,
                shallow: false,
            }],
            &|| false,
            &mut |_, made| outcome = Some(made),
        )?;
        match outcome {
            Some(Outcome::Vectors(vectors, ..)) if vectors.is_empty() => Err(Error(format!(
                "{} has too little text to search with",
                display_name(path)
            ))),
            Some(Outcome::Vectors(vectors, ..)) => {
                let (picked, slots) = prepare::chosen(vectors.len(), from, to);
                Ok((picked.into_iter().map(|index| vectors[index].record).collect(), slots))
            }
            Some(Outcome::NoVector(why)) => Err(Error(format!("{} can't be searched with: {why}", display_name(path)))),
            Some(Outcome::Words(..)) | None => {
                Err(Error(format!("the model gave no answer for {}", display_name(path))))
            }
        }
    }

    fn embed_example_each(
        &self,
        path: &Path,
        from: usize,
        to: usize,
        each: &mut dyn FnMut(Vec<Record>),
    ) -> Result<usize, Error> {
        let (records, slots) = self.embed_example(path, from, to)?;
        each(records);
        Ok(slots)
    }

    fn embed_sound_pieces(
        &self,
        _path: &Path,
        _start: f64,
        _window: f64,
        _hop: f64,
        _stop: &dyn Fn() -> bool,
    ) -> Result<Vec<(u64, Record)>, Error> {
        Err(Error("Finding the moment isn't available.".into()))
    }

    fn warm_up(&self) {}

    fn read_text(&self, _path: &Path) -> Option<String> {
        None
    }

    fn reads_text(&self) -> bool {
        true
    }

    fn release(&self) {}

    /// SeekGrain: release the embedding model and the OCR engine if unused for `idle` (which were released).
    fn release_if_idle(&self, _idle: std::time::Duration) -> (bool, bool) {
        (false, false)
    }

    /// SeekGrain: whether the embedding model and the OCR engine are loaded now.
    fn resources(&self) -> (bool, bool) {
        (false, false)
    }

    #[cfg(test)]
    fn model_process(&self) -> Option<u32> {
        None
    }

    fn set_device(&self, _device: Device) -> Result<(), Error> {
        Ok(())
    }

    fn set_eco(&self, _eco: bool) {}

    fn gpu(&self) -> Option<String> {
        None
    }

    fn shared_gpu(&self) -> Option<String> {
        None
    }

    fn gpu_check(&self) -> Option<String> {
        None
    }

    fn model_status(&self) -> ModelStatus {
        ModelStatus::Ready
    }

    fn retry_model_setup(&self) {}
}

pub fn for_this_platform(data_dir: &Path, resource_dir: Option<&Path>, device: Device) -> Arc<dyn Embedder> {
    let mut server = llama::LlamaServer::new(Locations::new(data_dir, resource_dir));
    let reading = !(cfg!(test) && std::env::var_os("SEEKGRAIN_REAL_NO_OCR").is_some());
    if crate::startup::development_path("SEEKGRAIN_MODELS_DIR").is_none_or(|dir| dir.is_empty()) {
        server = server.download_from(model::Sources::ours());
    }
    if reading && crate::startup::development_path("SEEKGRAIN_MODELS_DIR").is_none_or(|dir| dir.is_empty()) {
        server = server.download_too(model::Group {
            dir: crate::ocr::folder(data_dir),
            files: model::OCR_FILES.to_vec(),
            sources: model::Sources {
                packed: Some(model::OCR_PACKED_SOURCE.to_owned()),
                plain: String::new(),
            },
            optional: true,
        });
    }
    server.choose_device(device);
    let pipeline = Pipeline::new(server);
    Arc::new(if reading {
        pipeline.reading_text(crate::ocr::Lazy::new(
            crate::ocr::folder(data_dir),
            device == Device::Auto,
        ))
    } else {
        pipeline
    })
}

#[cfg(test)]
pub mod testing {
    use super::*;

    pub struct Everything;

    impl Embedder for Everything {
        fn embed(
            &self,
            items: &[Item],
            _: &(dyn Fn() -> bool + Sync),
            done: &mut dyn FnMut(usize, Outcome),
        ) -> Result<(), Error> {
            for i in 0..items.len() {
                done(
                    i,
                    Outcome::Vectors(
                        vec![Located {
                            locator: 0,
                            record: crate::vectors::random_record(),
                        }],
                        None,
                        Vec::new(),
                    ),
                );
            }
            Ok(())
        }

        fn embed_query(&self, _: &str) -> Result<Record, Error> {
            Ok(crate::vectors::random_record())
        }
    }

    pub struct Wordy;

    pub static WORDY_EMBEDDED: std::sync::Mutex<Vec<std::path::PathBuf>> = std::sync::Mutex::new(Vec::new());

    pub fn wordy_embedded_under(folder: &Path) -> usize {
        WORDY_EMBEDDED.lock().unwrap_or_else(std::sync::PoisonError::into_inner).iter().filter(|path| path.starts_with(folder)).count()
    }

    impl Embedder for Wordy {
        fn embed(
            &self,
            items: &[Item],
            _: &(dyn Fn() -> bool + Sync),
            done: &mut dyn FnMut(usize, Outcome),
        ) -> Result<(), Error> {
            for (i, item) in items.iter().enumerate() {
                WORDY_EMBEDDED.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push(item.path.clone());
                let text = item.path.extension().is_some_and(|extension| extension == "txt");
                let words = text.then(|| (0..20_000).map(|n| format!("w{i}x{n}")).collect::<Vec<_>>().join(" "));
                done(
                    i,
                    Outcome::Vectors(
                        vec![Located {
                            locator: 0,
                            record: crate::vectors::random_record(),
                        }],
                        words,
                        Vec::new(),
                    ),
                );
                // Each file in a batch of its own (the indexer stores a batch once it is 250 ms old).
                std::thread::sleep(std::time::Duration::from_millis(300));
            }
            Ok(())
        }

        fn embed_query(&self, _: &str) -> Result<Record, Error> {
            Ok(crate::vectors::random_record())
        }
    }

    pub struct AllButBroken;

    impl Embedder for AllButBroken {
        fn embed(
            &self,
            items: &[Item],
            stop: &(dyn Fn() -> bool + Sync),
            done: &mut dyn FnMut(usize, Outcome),
        ) -> Result<(), Error> {
            for (i, item) in items.iter().enumerate() {
                if item.path.file_name().is_some_and(|name| name.to_string_lossy().starts_with("broken")) {
                    done(i, Outcome::NoVector("the picture is damaged or cut off".into()));
                } else {
                    Everything.embed(std::slice::from_ref(item), stop, &mut |_, outcome| done(i, outcome))?;
                }
            }
            Ok(())
        }

        fn embed_query(&self, _: &str) -> Result<Record, Error> {
            Ok(crate::vectors::random_record())
        }
    }

    #[derive(Default)]
    pub struct Held {
        state: std::sync::Mutex<(bool, bool)>,
        changed: std::sync::Condvar,
    }

    impl Held {
        pub fn wait_until_embedding(&self) {
            let state = self.state.lock().unwrap();
            let (state, waited) = self
                .changed
                .wait_timeout_while(state, std::time::Duration::from_secs(10), |(entered, _)| !*entered)
                .unwrap();
            assert!(state.0 && !waited.timed_out(), "nothing started embedding");
        }

        pub fn let_go(&self) {
            self.state.lock().unwrap().1 = true;
            self.changed.notify_all();
        }
    }

    impl Embedder for Held {
        fn embed(
            &self,
            items: &[Item],
            stop: &(dyn Fn() -> bool + Sync),
            done: &mut dyn FnMut(usize, Outcome),
        ) -> Result<(), Error> {
            let mut state = self.state.lock().unwrap();
            state.0 = true;
            self.changed.notify_all();
            drop(
                self.changed
                    .wait_timeout_while(state, std::time::Duration::from_secs(10), |(_, go)| !*go)
                    .unwrap(),
            );
            Everything.embed(items, stop, done)
        }

        fn embed_query(&self, _: &str) -> Result<Record, Error> {
            Ok(crate::vectors::random_record())
        }
    }
}
