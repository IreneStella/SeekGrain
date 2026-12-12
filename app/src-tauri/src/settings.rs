//! Saving writes a new file and renames it into place, so a crash can't leave half a file.

use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::Mutex,
};

use serde::{Deserialize, Serialize};

use crate::{
    browse::{Categories, Category},
    embed::Device,
    index::lock,
};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    #[serde(default = "crate::locale::legacy", deserialize_with = "lenient")]
    pub language: crate::locale::Language,
    pub gpu_acceleration: bool,
    #[serde(skip_serializing)]
    pub indexed_types: Option<Vec<Category>>,
    pub search_hotkey: Option<String>,
    pub always_full_speed: bool,
    pub start_at_sign_in: bool,
    pub sign_in_entry_made: bool,
    /// Kept only so old settings files still read; SeekGrain never checks for updates (see `update.rs`).
    pub check_for_updates: bool,
    /// SeekGrain: the user agreed to download the models from the sources the app names.
    pub model_download_approved: bool,
    #[serde(deserialize_with = "lenient")]
    pub index_hours: Option<crate::hours::Hours>,
    #[serde(deserialize_with = "lenient")]
    pub tray_click: TrayClick,
}

fn lenient<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::de::DeserializeOwned + Default,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum TrayClick {
    #[default]
    Window,
    Search,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: crate::locale::Language::System,
            gpu_acceleration: true,
            indexed_types: None,
            search_hotkey: None,
            always_full_speed: false,
            start_at_sign_in: true,
            sign_in_entry_made: false,
            check_for_updates: false,
            model_download_approved: false,
            index_hours: None,
            tray_click: TrayClick::Window,
        }
    }
}

impl Settings {
    pub fn indexed_before(&self) -> Option<Categories> {
        self.indexed_types.as_deref().map(Categories::of)
    }

    pub fn device(&self) -> Device {
        if self.gpu_acceleration {
            Device::Auto
        } else {
            Device::Cpu
        }
    }
}

const FILE: &str = "settings.json";
const UNREADABLE: &str = "settings.unreadable";
/// How many kept copies there may be; past this, a new unreadable file is held (not written over) instead.
const MOST_KEPT: u32 = 100;

fn read_file(bytes: &[u8]) -> Option<Settings> {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    serde_json::from_slice(bytes).ok()
}

pub fn language_before_start(dir: &Path) -> crate::locale::Language {
    fs::read(dir.join(FILE)).ok().and_then(|bytes| read_file(&bytes)).map(|s| s.language).unwrap_or_default()
}

fn kept_name(n: u32) -> String {
    if n == 1 { format!("{UNREADABLE}.json") } else { format!("{UNREADABLE}-{n}.json") }
}

fn keep_unreadable(dir: &Path, bytes: &[u8]) -> io::Result<PathBuf> {
    use std::io::Write;
    for n in 1..=MOST_KEPT {
        let path = dir.join(kept_name(n));
        match fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut file) => {
                let written = file.write_all(bytes).and_then(|()| file.sync_all());
                if let Err(e) = written {
                    drop(file);
                    let _ = fs::remove_file(&path);
                    return Err(e);
                }
                return Ok(path);
            }
            // The name is taken (Windows answers "access denied" when it is a folder): by this very copy, or by
            // something else, which is left alone.
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists || fs::symlink_metadata(&path).is_ok() => {
                if fs::read(&path).is_ok_and(|kept| kept == bytes) {
                    return Ok(path);
                }
            }
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::other(format!("{MOST_KEPT} unreadable settings files are already kept")))
}

/// What reading the settings file found.
enum Loaded {
    Read(Settings),
    /// No file (the first start).
    Missing,
    /// A file that isn't settings, and it was kept aside (`keep_unreadable`): it may be written over.
    KeptAside,
    /// A file that couldn't be opened, or was unreadable and couldn't be kept aside: it must not be written over.
    Held(io::Error),
}

fn load(dir: &Path) -> Loaded {
    match fs::read(dir.join(FILE)) {
        Ok(bytes) => match read_file(&bytes) {
            Some(settings) => Loaded::Read(settings),
            None => match keep_unreadable(dir, &bytes) {
                Ok(kept) => {
                    eprintln!("SeekGrain: the settings file couldn't be read; it was kept as {}", kept.display());
                    Loaded::KeptAside
                }
                Err(e) => Loaded::Held(e),
            },
        },
        Err(e) if e.kind() == io::ErrorKind::NotFound => Loaded::Missing,
        Err(e) => Loaded::Held(e),
    }
}

impl Settings {
    fn not_from_file() -> Self {
        Self {
            sign_in_entry_made: true,
            ..Self::default()
        }
    }

    #[cfg(test)]
    pub fn unread_for_tests() -> Self {
        Self::not_from_file()
    }
}

pub struct SettingsStore {
    dir: PathBuf,
    current: Mutex<Current>,
}

struct Current {
    settings: Settings,
    held: bool,
}

impl SettingsStore {
    pub fn open(dir: &Path) -> Self {
        let (settings, held) = match load(dir) {
            Loaded::Read(settings) => (settings, false),
            Loaded::Missing => (Settings::default(), false),
            Loaded::KeptAside => (Settings::not_from_file(), false),
            Loaded::Held(e) => {
                eprintln!("SeekGrain: the settings file couldn't be read or kept aside ({e}); it is left as it is");
                (Settings::not_from_file(), true)
            }
        };
        Self {
            dir: dir.to_owned(),
            current: Mutex::new(Current { settings, held }),
        }
    }

    pub fn get(&self) -> Settings {
        lock(&self.current).settings.clone()
    }

    pub fn update(&self, change: impl FnOnce(&mut Settings)) -> io::Result<Settings> {
        let mut current = lock(&self.current);
        if current.held {
            // Look at the file again: readable now (taken in, the change made on it), or kept aside now.
            match load(&self.dir) {
                Loaded::Read(settings) => current.settings = settings,
                Loaded::Missing | Loaded::KeptAside => {}
                Loaded::Held(e) => {
                    return Err(io::Error::other(crate::locale::message!(
                        "设置文件 {FILE} 无法读取，也无法另存一份；为保护其中原有的设置，本次更改没有写入。（{e}）", "Could not read or back up {FILE}. To protect your existing settings, this change was not saved. ({e})", "{FILE} を読み取れず、バックアップも作成できません。既存の設定を保護するため変更を保存しませんでした。（{e}）", "設定檔案 {FILE} 無法讀取，也無法另存一份；為保護其中原有的設定，本次更改沒有寫入。（{e}）", "設定檔案 {FILE} 無法讀取，也無法另存一份；為保護其中原有的設定，本次更改沒有寫入。（{e}）"
                    )));
                }
            }
            current.held = false;
        }
        let mut next = current.settings.clone();
        change(&mut next);
        fs::create_dir_all(&self.dir)?;
        let temporary = self.dir.join(format!("{FILE}.new"));
        {
            use std::io::Write;
            let mut file = fs::File::create(&temporary)?;
            file.write_all(&serde_json::to_vec_pretty(&next).map_err(io::Error::other)?)?;
            file.sync_all()?;
        }
        fs::rename(&temporary, self.dir.join(FILE))?;
        current.settings = next.clone();
        Ok(next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("mesa-settings-{tag}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn corrupt_file_gives_defaults() {
        let dir = temp_dir("broken");
        fs::write(dir.join(FILE), "{ \"gpuAcceleration\": fal").unwrap();
        let store = SettingsStore::open(&dir);
        assert_eq!(store.get(), Settings::not_from_file());
        assert!(store.get().sign_in_entry_made && !Settings::default().sign_in_entry_made);
        store.update(|settings| settings.gpu_acceleration = false).unwrap();
        assert!(!SettingsStore::open(&dir).get().gpu_acceleration);
        assert_eq!(fs::read_to_string(dir.join(kept_name(1))).unwrap(), "{ \"gpuAcceleration\": fal");
    }

    #[test]
    fn a_byte_order_mark_is_read_past() {
        let dir = temp_dir("bom");
        let text = "\u{feff}{\"gpuAcceleration\": false, \"searchHotkey\": \"control+alt+KeyN\", \"alwaysFullSpeed\": true, \"signInEntryMade\": true, \"trayClick\": 42}";
        fs::write(dir.join(FILE), text).unwrap();
        let read = SettingsStore::open(&dir).get();
        assert!(!read.gpu_acceleration && read.always_full_speed && read.sign_in_entry_made);
        assert_eq!(read.search_hotkey.as_deref(), Some("control+alt+KeyN"));
        assert_eq!(read.tray_click, TrayClick::Window);
        assert!(!dir.join(kept_name(1)).exists());
        assert_eq!(fs::read_to_string(dir.join(FILE)).unwrap(), text);
    }

    #[test]
    fn fresh_and_upgraded_language_preferences() {
        use crate::locale::Language;
        let dir = temp_dir("language-migration");
        assert_eq!(SettingsStore::open(&dir).get().language, Language::System);
        fs::write(dir.join(FILE), r#"{"alwaysFullSpeed":true,"startAtSignIn":false}"#).unwrap();
        let store = SettingsStore::open(&dir);
        assert_eq!(store.get().language, Language::Chinese);
        store.update(|s| s.language = Language::Japanese).unwrap();
        let saved = SettingsStore::open(&dir).get();
        assert!(saved.always_full_speed && !saved.start_at_sign_in);
        assert_eq!(saved.language, Language::Japanese);
        assert_eq!(language_before_start(&dir), Language::Japanese);
        for language in [Language::HongKong, Language::Taiwan, Language::English, Language::Chinese, Language::System] {
            let mut expected = store.get();
            expected.language = language;
            store.update(|s| s.language = language).unwrap();
            assert_eq!(SettingsStore::open(&dir).get(), expected);
            assert_eq!(language_before_start(&dir), language);
        }
        fs::write(dir.join(FILE), r#"{"language":"unknown","alwaysFullSpeed":true}"#).unwrap();
        let saved = SettingsStore::open(&dir).get();
        assert_eq!(saved.language, Language::System);
        assert!(saved.always_full_speed);
    }

    #[test]
    fn changes_made_at_once_are_all_kept() {
        let dir = temp_dir("at-once");
        let store = std::sync::Arc::new(SettingsStore::open(&dir));
        for round in 0..50 {
            let on = round % 2 == 0;
            let start = std::sync::Arc::new(std::sync::Barrier::new(2));
            let speed = std::thread::spawn({
                let (store, start) = (store.clone(), start.clone());
                move || {
                    start.wait();
                    store.update(|settings| settings.always_full_speed = on).unwrap();
                }
            });
            let updates = std::thread::spawn({
                let (store, start) = (store.clone(), start.clone());
                move || {
                    start.wait();
                    store.update(|settings| settings.check_for_updates = on).unwrap();
                }
            });
            speed.join().unwrap();
            updates.join().unwrap();
            let kept = SettingsStore::open(&dir).get();
            assert_eq!(
                (kept.always_full_speed, kept.check_for_updates),
                (on, on),
                "round {round}"
            );
        }
    }

    #[test]
    fn unknown_settings_ignored() {
        let dir = temp_dir("unknown");
        fs::write(dir.join(FILE), r#"{"gpuAcceleration": false, "fromTheFuture": 7}"#).unwrap();
        assert_eq!(
            SettingsStore::open(&dir).get(),
            Settings {
                gpu_acceleration: false,
                language: crate::locale::Language::Chinese,
                ..Settings::default()
            }
        );
        fs::write(dir.join(FILE), r#"{"fromTheFuture": 7}"#).unwrap();
        assert_eq!(SettingsStore::open(&dir).get(), Settings { language: crate::locale::Language::Chinese, ..Settings::default() });
    }

    #[test]
    fn an_legacy_settings_file_keeps_every_choice() {
        let dir = temp_dir("settings-file");
        let legacy = r#"{
  "gpuAcceleration": true,
  "searchHotkey": "control+alt+KeyP",
  "alwaysFullSpeed": false,
  "startAtSignIn": false,
  "signInEntryMade": true,
  "checkForUpdates": false,
  "modelDownloadApproved": false
}"#;
        fs::write(dir.join(FILE), legacy).unwrap();
        let read = SettingsStore::open(&dir).get();
        assert_eq!(read.search_hotkey.as_deref(), Some("control+alt+KeyP"));
        assert!(!read.start_at_sign_in && read.sign_in_entry_made);
        assert_eq!((read.index_hours, read.tray_click), (None, TrayClick::Window));

        let odd = r#"{"searchHotkey": "control+alt+KeyP", "startAtSignIn": false, "indexHours": {"start": "1"}, "trayClick": "panel"}"#;
        fs::write(dir.join(FILE), odd).unwrap();
        let store = SettingsStore::open(&dir);
        let read = store.get();
        assert_eq!(read.search_hotkey.as_deref(), Some("control+alt+KeyP"));
        assert!(!read.start_at_sign_in);
        assert_eq!((read.index_hours, read.tray_click), (None, TrayClick::Window));

        store.update(|s| s.index_hours = Some(crate::hours::Hours { start: 60, end: 420 })).unwrap();
        let again = SettingsStore::open(&dir).get();
        assert_eq!(again.search_hotkey.as_deref(), Some("control+alt+KeyP"));
        assert_eq!(again.index_hours, Some(crate::hours::Hours { start: 60, end: 420 }));
    }

    #[test]
    fn every_unreadable_file_is_kept_apart() {
        let dir = temp_dir("kept-apart");
        fs::write(dir.join(FILE), "first {").unwrap();
        let store = SettingsStore::open(&dir);
        store.update(|s| s.always_full_speed = true).unwrap();
        fs::write(dir.join(FILE), "second {").unwrap();
        drop(SettingsStore::open(&dir));
        drop(SettingsStore::open(&dir));
        assert_eq!(fs::read_to_string(dir.join(kept_name(1))).unwrap(), "first {");
        assert_eq!(fs::read_to_string(dir.join(kept_name(2))).unwrap(), "second {");
        assert!(!dir.join(kept_name(3)).exists(), "the same file is kept once");
    }

    #[test]
    fn a_file_that_cant_be_kept_is_not_written_over() {
        let dir = temp_dir("cant-keep");
        fs::write(dir.join(FILE), "not settings").unwrap();
        // Every name a copy could take is taken by something that isn't that copy.
        for n in 1..=MOST_KEPT {
            fs::create_dir(dir.join(kept_name(n))).unwrap();
        }
        let store = SettingsStore::open(&dir);
        assert_eq!(store.get(), Settings::not_from_file());
        let error = store.update(|s| s.always_full_speed = true).err().expect("not written over");
        assert!(error.to_string().contains("没有写入"), "{error}");
        assert_eq!(fs::read_to_string(dir.join(FILE)).unwrap(), "not settings");
        assert!(!store.get().always_full_speed);

        fs::remove_dir(dir.join(kept_name(7))).unwrap();
        store.update(|s| s.always_full_speed = true).unwrap();
        assert_eq!(fs::read_to_string(dir.join(kept_name(7))).unwrap(), "not settings");
        assert!(SettingsStore::open(&dir).get().always_full_speed);
    }

    #[test]
    fn a_file_that_cant_be_opened_keeps_its_choices() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = temp_dir("cant-open");
        let text = r#"{"gpuAcceleration": false, "searchHotkey": "control+alt+KeyN"}"#;
        fs::write(dir.join(FILE), text).unwrap();
        let locked = fs::OpenOptions::new().read(true).share_mode(0).open(dir.join(FILE)).unwrap();
        let store = SettingsStore::open(&dir);
        assert!(store.update(|s| s.always_full_speed = true).is_err());
        drop(locked);
        assert_eq!(fs::read_to_string(dir.join(FILE)).unwrap(), text);

        let saved = store.update(|s| s.always_full_speed = true).unwrap();
        assert!(!saved.gpu_acceleration && saved.always_full_speed);
        assert_eq!(saved.search_hotkey.as_deref(), Some("control+alt+KeyN"));
        assert_eq!(SettingsStore::open(&dir).get(), saved);
        assert!(!dir.join(kept_name(1)).exists());
    }
}
