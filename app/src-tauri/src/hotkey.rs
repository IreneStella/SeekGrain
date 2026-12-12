use std::{
    str::FromStr,
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, Wry, menu::MenuItem};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut};

use crate::index::lock;

// DigUp's Ctrl+Shift+Space (shell/src-tauri/src/options.rs, dc2651a)
// avoids Windows menu and input method shortcuts. Preserve user overrides.
#[cfg(windows)]
const DEFAULT: (Modifiers, Code) = (Modifiers::CONTROL.union(Modifiers::SHIFT), Code::Space);
#[cfg(not(windows))]
const DEFAULT: (Modifiers, Code) = (Modifiers::ALT, Code::Space);
const PAUSE_LIMIT: Duration = Duration::from_secs(60);
// A recorded shortcut is taken while its keys are still down, and holding them can press it. Its presses are ignored
// until SETTLE_LATE after the window sees the keys go up (a press can arrive late, as when the desktop starts
// `mesa-app --search` for it). Failing that, until SETTLE_FIRST after it was taken, or SETTLE_QUIET after the last
// ignored press, whichever is later.
const SETTLE_FIRST: Duration = Duration::from_secs(5);
const SETTLE_QUIET: Duration = Duration::from_millis(500);
const SETTLE_LATE: Duration = Duration::from_millis(1000);

pub struct TrayItem(pub MenuItem<Wry>);

pub const CHANGED: &str = "search-hotkey-changed";
pub const PRESSED_WHILE_RECORDING: &str = "search-hotkey-pressed-while-recording";

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Pressed {
    /// As `canonical` writes it, the way the page sends it back.
    pub shortcut: String,
    /// The key's `KeyboardEvent.code` ("Space", "KeyK").
    pub code: String,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub meta: bool,
}

impl Pressed {
    fn of(shortcut: &Shortcut) -> Self {
        Self {
            shortcut: canonical(shortcut),
            code: shortcut.key.to_string(),
            ctrl: shortcut.mods.contains(Modifiers::CONTROL),
            alt: shortcut.mods.contains(Modifiers::ALT),
            shift: shortcut.mods.contains(Modifiers::SHIFT),
            meta: shortcut.mods.contains(Modifiers::SUPER),
        }
    }
}

/// Acts on a press of the search shortcut, unless it's one to ignore (see `holds_back`) or, when Windows reported the
/// press (`shortcut`; not for `--search`), a new shortcut is being recorded: then the press goes to the recorder.
pub fn pressed(app: &AppHandle, shortcut: Option<&Shortcut>, act: impl FnOnce(&AppHandle)) {
    if let Some(hotkey) = app.try_state::<Hotkey>() {
        if let Some(shortcut) = shortcut.filter(|_| hotkey.is_recording()) {
            let _ = app.emit(PRESSED_WHILE_RECORDING, Pressed::of(shortcut));
            return;
        }
        if hotkey.holds_back() {
            return;
        }
    }
    act(app);
}

#[derive(Serialize, Clone, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Parts {
    pub keys: Vec<String>,
    pub name: String,
}

#[derive(Serialize, Clone, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub active: Option<Parts>,
    pub chosen_in: ChosenIn,
    pub missed: Option<Parts>,
    pub missed_why: Option<String>,
    pub caution: Option<String>,
}

#[derive(Serialize, Clone, PartialEq, Eq, Debug)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ChosenIn {
    Mesa,
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    Desktop,
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    Unavailable {
        desktop: Option<String>,
    },
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Reason {
    /// No Ctrl, Alt or Win with the key: typing it would open the search.
    NeedsModifier,
    /// Windows or every program uses it (Alt+F4, Ctrl+Z…), so SeekGrain doesn't take it.
    Reserved,
    /// A key Windows can't register a shortcut for (or one SeekGrain can't name).
    Unsupported,
    /// Windows says another program (or Windows itself) registered it first.
    Taken,
    /// Windows refused it for another reason, given with the error.
    System,
    /// The setting couldn't be saved; the shortcut before is still the one used.
    Save,
    /// The desktop keeps the shortcut in its own settings (Linux).
    Desktop,
}

#[derive(Serialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Error {
    /// "invalid": refused before Windows was asked (recording goes on); "failed": Windows or saving failed.
    pub kind: &'static str,
    pub reason: Reason,
    pub message: String,
}

impl Error {
    fn invalid(reason: Reason, message: String) -> Self {
        Self { kind: "invalid", reason, message }
    }

    pub fn failed(reason: Reason, message: String) -> Self {
        Self { kind: "failed", reason, message }
    }
}

impl From<Error> for String {
    fn from(error: Error) -> Self {
        error.message
    }
}

struct Inner {
    active: Option<Shortcut>,
    missed: Option<Shortcut>,
    missed_why: Option<Taken>,
    paused: Option<u64>,
    pauses: u64,
    settling: Option<Instant>,
    chosen_in: ChosenIn,
    desktop_key: Option<Parts>,
    keys: Keys,
}

impl Inner {
    fn new(active: Option<Shortcut>, chosen_in: ChosenIn, keys: Keys) -> Self {
        Self {
            active,
            missed: None,
            missed_why: None,
            paused: None,
            pauses: 0,
            settling: None,
            chosen_in,
            desktop_key: None,
            keys,
        }
    }

    fn is_mesas(&self) -> bool {
        self.chosen_in == ChosenIn::Mesa
    }

    fn shown(&self) -> Option<Parts> {
        if self.is_mesas() {
            self.active.as_ref().map(parts)
        } else {
            self.desktop_key.clone()
        }
    }

    fn switch(&mut self, keys: &impl Register, shortcut: Shortcut, save: impl FnOnce() -> Result<(), String>) -> Result<bool, Error> {
        let old = self.active;
        let same = old == Some(shortcut);
        let kept = || match old {
            Some(old) => crate::locale::message!("搜索快捷键仍是 {}。", "The search shortcut is still {}.", "検索ショートカットは {} のままです。", "搜尋快捷鍵仍是 {}。", "搜尋快速鍵仍是 {}。", parts(&old).name),
            None => crate::locale::text("目前没有可用的搜索快捷键。", "No search shortcut is currently available.", "現在、使用できる検索ショートカットはありません。", "目前沒有可用的搜尋快捷鍵。", "目前沒有可用的搜尋快速鍵。").to_owned(),
        };
        if !same {
            if let Err(taken) = keys.take(shortcut) {
                eprintln!("SeekGrain: {}", taken.log(&shortcut));
                return Err(Error::failed(taken.reason(), format!("{}{}", taken.sentence(&shortcut), kept())));
            }
        }
        if let Err(e) = save() {
            if !same {
                keys.give_back(shortcut, old);
            }
            eprintln!("SeekGrain: the search shortcut couldn't be saved: {e}");
            return Err(Error::failed(Reason::Save, crate::locale::message!("无法保存设置，{}原因：{e}", "Could not save settings. {} Reason: {e}", "設定を保存できません。{} 理由：{e}", "無法儲存設定，{}原因：{e}", "無法儲存設定，{}原因：{e}", kept())));
        }
        if !same {
            if let Some(old) = old {
                keys.let_go(old);
            }
        }
        self.active = Some(shortcut);
        self.missed = None;
        self.missed_why = None;
        Ok(!same)
    }
}

/// What registers shortcuts with the system: `Keys` in the app, a stand-in in the tests.
trait Register {
    fn take(&self, shortcut: Shortcut) -> Result<(), Taken>;
    fn release(&self, shortcut: Shortcut);
    /// Whether taking a shortcut replaces the one held before (GNOME keeps a single binding), rather than adding one.
    fn replaces(&self) -> bool {
        false
    }
    /// After `old`'s replacement was taken and saved.
    fn let_go(&self, old: Shortcut) {
        if !self.replaces() {
            self.release(old);
        }
    }
    /// Undoes taking `new` (saving it failed), leaving `old` as the one held.
    fn give_back(&self, new: Shortcut, old: Option<Shortcut>) {
        match old {
            Some(old) if self.replaces() => {
                let _ = self.take(old);
            }
            _ => self.release(new),
        }
    }
}

/// `Keys` with the app they register in.
struct On<'a> {
    keys: Keys,
    app: &'a AppHandle,
}

impl Register for On<'_> {
    fn take(&self, shortcut: Shortcut) -> Result<(), Taken> {
        self.keys.take(self.app, shortcut)
    }

    fn release(&self, shortcut: Shortcut) {
        self.keys.release(self.app, shortcut);
    }

    fn replaces(&self) -> bool {
        #[cfg(target_os = "linux")]
        if self.keys == Keys::Gnome {
            return true;
        }
        false
    }
}

pub struct Hotkey {
    inner: Arc<Mutex<Inner>>,
}

impl Hotkey {
    pub fn new(app: &AppHandle, chosen: Option<&str>) -> Self {
        let keys = Keys::here();
        #[cfg(target_os = "linux")]
        if keys == Keys::Plugin && crate::wayland::is_wayland() {
            return Self::from_the_desktop(app, chosen);
        }
        keys.free_default();
        let mut missed = None;
        let mut missed_why = None;
        let active = chosen
            .and_then(|text| match parse(text) {
                Ok(shortcut) => match keys.take(app, shortcut) {
                    Ok(()) => Some(shortcut),
                    Err(taken) => {
                        eprintln!("SeekGrain: {}", taken.log(&shortcut));
                        missed_why = Some(taken);
                        missed = Some(shortcut);
                        None
                    }
                },
                Err(e) => {
                    eprintln!("SeekGrain: the chosen search shortcut ({text}) can't be used: {}", e.message);
                    None
                }
            })
            .or_else(|| take_default(app, keys));
        if active.is_none() && missed.is_none() {
            let shortcut = default_shortcut();
            missed_why = keys.take(app, shortcut).err();
            missed = Some(shortcut);
        }
        let mut inner = Inner::new(active, ChosenIn::Mesa, keys);
        inner.missed = missed;
        inner.missed_why = missed_why;
        Self {
            inner: Arc::new(Mutex::new(inner)),
        }
    }

    #[cfg(target_os = "linux")]
    fn from_the_desktop(app: &AppHandle, chosen: Option<&str>) -> Self {
        let desktop = desktop_name(&crate::xdg::current_desktops());
        let inner = Arc::new(Mutex::new(Inner::new(
            None,
            ChosenIn::Unavailable { desktop },
            Keys::Plugin,
        )));
        let preferred = chosen
            .and_then(|text| parse(text).ok())
            .and_then(|shortcut| portal_trigger(&shortcut));
        let preferred = preferred
            .unwrap_or_else(|| portal_trigger(&default_shortcut()).expect("the default is a key the portal knows"));
        let (shared, app) = (inner.clone(), app.clone());
        let spawned = thread::Builder::new().name("hotkey-portal".into()).spawn(move || {
            let bound = |trigger: Option<String>| {
                let mut inner = lock(&shared);
                inner.chosen_in = ChosenIn::Desktop;
                inner.desktop_key = trigger.as_deref().map(desktop_parts);
                let name = inner.shown().map(|parts| parts.name);
                drop(inner);
                show_in_tray(&app, name.as_deref());
            };
            let pressed = || {
                let on_main = app.clone();
                let _ = app.run_on_main_thread(move || crate::widget::toggle(&on_main));
            };
            if let Err(e) = crate::wayland::bind_search(&preferred, bound, pressed) {
                eprintln!(
                    "SeekGrain: no search shortcut from the desktop ({e}); a shortcut of the user's own can run `{}`",
                    search_command()
                );
            }
        });
        if let Err(e) = spawned {
            eprintln!("SeekGrain: can't ask the desktop for a search shortcut: {e}");
        }
        Self { inner }
    }

    pub fn status(&self) -> Status {
        let inner = lock(&self.inner);
        let mesas = inner.is_mesas();
        Status {
            active: inner.shown(),
            chosen_in: inner.chosen_in.clone(),
            missed: inner.missed.as_ref().filter(|_| mesas).map(parts),
            missed_why: inner.missed_why.as_ref().zip(inner.missed.as_ref()).filter(|_| mesas).map(|(why, shortcut)| why.sentence(shortcut)),
            caution: inner.active.as_ref().filter(|_| mesas).and_then(caution),
        }
    }

    pub fn name(&self) -> Option<String> {
        lock(&self.inner).shown().map(|parts| parts.name)
    }

    /// Changes the search shortcut to `new` (the default if `None`) and saves it with `save`, which gets what is to be
    /// kept in the settings. See `Inner::switch`: the shortcut before stays registered unless both succeed.
    pub fn change(
        &self,
        app: &AppHandle,
        new: Option<&str>,
        save: impl FnOnce(Option<String>) -> Result<(), String>,
    ) -> Result<bool, Error> {
        let wanted = new.map(parse).transpose()?;
        let mut inner = lock(&self.inner);
        if !inner.is_mesas() {
            return Err(Error::failed(Reason::Desktop, crate::locale::text("请在桌面环境的键盘设置中修改搜索快捷键。", "Change the shortcut in your desktop keyboard settings.", "デスクトップ環境のキーボード設定で変更してください。", "請在桌面環境的鍵盤設定中修改搜尋快捷鍵。", "請在桌面環境的鍵盤設定中修改搜尋快速鍵。").into()));
        }
        let recorded = inner.paused.take().is_some();
        crate::system_menu::set_recording(false);
        let shortcut = wanted.unwrap_or_else(default_shortcut);
        let chosen = wanted.as_ref().map(canonical);
        let keys = On { keys: inner.keys, app };
        let switched = inner.switch(&keys, shortcut, || save(chosen));
        if switched.is_ok() && recorded {
            inner.settling = Some(Instant::now() + SETTLE_FIRST);
        }
        drop(inner);
        self.show_in_tray(app);
        let _ = app.emit(CHANGED, self.status());
        switched
    }

    /// Whether a new shortcut is being recorded.
    pub fn is_recording(&self) -> bool {
        lock(&self.inner).paused.is_some()
    }

    pub fn pause(&self, app: &AppHandle) {
        let mut inner = lock(&self.inner);
        if inner.paused.is_some() || !inner.is_mesas() {
            return;
        }
        inner.keys.free_default();
        inner.pauses += 1;
        let pause = inner.pauses;
        inner.paused = Some(pause);
        crate::system_menu::set_recording(true);
        drop(inner);
        let app = app.clone();
        let _ = thread::Builder::new().name("hotkey-pause-limit".into()).spawn(move || {
            thread::sleep(PAUSE_LIMIT);
            if let Some(hotkey) = app.try_state::<Hotkey>() {
                hotkey.resume_pause(&app, Some(pause));
            }
        });
    }

    /// Whether a press comes from the keys the shortcut was just recorded with. Each one ignored extends the wait,
    /// for as long as they keep repeating.
    pub fn holds_back(&self) -> bool {
        let mut inner = lock(&self.inner);
        let now = Instant::now();
        match inner.settling {
            Some(until) if now < until => {
                inner.settling = Some(until.max(now + SETTLE_QUIET));
                true
            }
            _ => {
                inner.settling = None;
                false
            }
        }
    }

    /// The keys the shortcut was recorded with have been let go, though a press from them may still be on its way.
    pub fn settle(&self) {
        lock(&self.inner).settling = Some(Instant::now() + SETTLE_LATE);
    }

    pub fn resume(&self, app: &AppHandle) {
        self.resume_pause(app, None);
    }

    fn resume_pause(&self, _app: &AppHandle, only: Option<u64>) {
        let mut inner = lock(&self.inner);
        if inner.paused.is_none() || only.is_some_and(|pause| inner.paused != Some(pause)) {
            return;
        }
        inner.paused = None;
        crate::system_menu::set_recording(false);
        // (Nothing to register again: the shortcut in use was never released while recording.)
    }

    fn show_in_tray(&self, app: &AppHandle) {
        show_in_tray(app, self.name().as_deref());
    }
}

fn show_in_tray(app: &AppHandle, name: Option<&str>) {
    if let Some(item) = app.try_state::<TrayItem>() {
        let _ = item.0.set_text(tray_text(name));
    }
}

#[cfg(target_os = "linux")]
fn search_command() -> String {
    let exe = crate::xdg::program().map_or_else(|| "mesa-app".to_owned(), |exe| exe.to_string_lossy().into_owned());
    command_line(&exe)
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn command_line(exe: &str) -> String {
    let plain = exe.chars().all(|c| c.is_ascii_alphanumeric() || "/._-+".contains(c));
    let exe = if plain {
        exe.to_owned()
    } else {
        format!("'{}'", exe.replace('\'', "'\\''"))
    };
    format!("{exe} {}", crate::startup::SEARCH_ARG)
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn desktop_name(names: &[String]) -> Option<String> {
    const KNOWN: &[(&str, &str)] = &[
        ("GNOME", "GNOME"),
        ("KDE", "KDE Plasma"),
        ("sway", "Sway"),
        ("Hyprland", "Hyprland"),
        ("COSMIC", "COSMIC"),
        ("X-Cinnamon", "Cinnamon"),
        ("Budgie", "Budgie"),
        ("XFCE", "Xfce"),
        ("LXQt", "LXQt"),
        ("MATE", "MATE"),
        ("niri", "niri"),
        ("river", "river"),
        ("Wayfire", "Wayfire"),
        ("labwc", "labwc"),
    ];
    names
        .iter()
        .find_map(|name| {
            KNOWN
                .iter()
                .find(|(id, _)| id.eq_ignore_ascii_case(name))
                .map(|(_, known)| (*known).to_owned())
        })
        .or_else(|| names.last().map(|name| (*name).to_owned()))
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn portal_trigger(shortcut: &Shortcut) -> Option<String> {
    let mut words: Vec<String> = modifiers_named(shortcut, ["CTRL", "ALT", "SHIFT", "LOGO"])
        .map(str::to_owned)
        .collect();
    words.push(keysym(shortcut.key)?);
    Some(words.join("+"))
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn modifiers_named<'a>(shortcut: &Shortcut, names: [&'a str; 4]) -> impl Iterator<Item = &'a str> {
    let held = shortcut.mods;
    [Modifiers::CONTROL, Modifiers::ALT, Modifiers::SHIFT, Modifiers::SUPER]
        .into_iter()
        .zip(names)
        .filter(move |(modifier, _)| held.contains(*modifier))
        .map(|(_, name)| name)
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn desktop_parts(trigger: &str) -> Parts {
    Parts {
        keys: trigger
            .split('+')
            .map(str::trim)
            .filter(|key| !key.is_empty())
            .map(str::to_owned)
            .collect(),
        name: trigger.to_owned(),
    }
}

pub fn tray_text(name: Option<&str>) -> String {
    name.map_or_else(|| crate::locale::text("搜索", "Search", "検索", "搜尋", "搜尋").to_owned(), |name| crate::locale::message!("搜索（{name}）", "Search ({name})", "検索（{name}）", "搜尋（{name}）", "搜尋（{name}）"))
}

fn default_shortcut() -> Shortcut {
    Shortcut::new(Some(DEFAULT.0), DEFAULT.1)
}

fn take_default(app: &AppHandle, keys: Keys) -> Option<Shortcut> {
    let shortcut = default_shortcut();
    match keys.take(app, shortcut) {
        Ok(()) => Some(shortcut),
        Err(taken) => {
            eprintln!("SeekGrain: {}", taken.log(&shortcut));
            None
        }
    }
}

/// Why registering a shortcut failed.
#[derive(Debug, PartialEq, Eq)]
enum Taken {
    /// Windows' ERROR_HOTKEY_ALREADY_REGISTERED: another program, or Windows itself, has it.
    Registered,
    /// No virtual key for it (global-hotkey's "Unknown VKCode").
    NoKey,
    /// Any other refusal, with the system's words.
    Refused(String),
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    By(String),
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    Cannot(String),
}

impl Taken {
    fn from_plugin(error: &str) -> Self {
        if error.contains("HotKey already registered") {
            Self::Registered
        } else if error.contains("Unknown VKCode") {
            Self::NoKey
        } else {
            Self::Refused(error.to_owned())
        }
    }

    fn reason(&self) -> Reason {
        match self {
            Self::Registered | Self::By(_) => Reason::Taken,
            Self::NoKey => Reason::Unsupported,
            Self::Refused(_) | Self::Cannot(_) => Reason::System,
        }
    }

    /// What the page says.
    fn sentence(&self, shortcut: &Shortcut) -> String {
        let name = parts(shortcut).name;
        match self {
            Self::Registered if shortcut.mods.contains(Modifiers::SUPER) => {
                crate::locale::message!("{name} 已被 Windows 或其他程序占用（Windows 自身保留了大部分 Win 组合键）。请换一个组合。", "{name} is in use by Windows or another app. Windows reserves most Win shortcuts. Choose another combination.", "{name} は Windows または他のアプリで使用中です。Win キーを使う組み合わせの多くは Windows が予約しています。別の組み合わせを選んでください。", "{name} 已被 Windows 或其他程式占用（Windows 自身保留了大部分 Win 組合鍵）。請換一個組合。", "{name} 已被 Windows 或其他程式占用（Windows 自身保留了大部分 Win 組合鍵）。請換一個組合。")
            }
            Self::Registered => crate::locale::message!("{name} 已被其他程序注册为全局快捷键。请换一个组合，或先在那个程序中取消它。", "Another app registered {name}. Choose another shortcut or release it in that app first.", "{name} は他のアプリが登録しています。別の組み合わせを選ぶか、そのアプリの登録を解除してください。", "{name} 已被其他程式註冊為全局快捷鍵。請換一個組合，或先在那個程式中取消它。", "{name} 已被其他程式註冊為全局快速鍵。請換一個組合，或先在那個程式中取消它。"),
            Self::NoKey => crate::locale::message!("Windows 不支持用这个键设置全局快捷键（{name}）。请换一个键。", "Windows cannot use {name} as a global shortcut. Choose another key.", "Windows では {name} をグローバルショートカットに登録できません。別のキーを選んでください。", "Windows 不支援用這個鍵設定全局快捷鍵（{name}）。請換一個鍵。", "Windows 不支援用這個鍵設定全局快速鍵（{name}）。請換一個鍵。"),
            Self::Refused(why) => crate::locale::message!("Windows 未能注册 {name}：{why}。", "Windows could not register {name}: {why}.", "Windows に {name} を登録できませんでした：{why}。", "Windows 未能註冊 {name}：{why}。", "Windows 未能註冊 {name}：{why}。"),
            Self::By(by) => crate::locale::message!("{name} 已被 {by} 使用。", "{name} is in use by {by}.", "{name} は {by} が使用しています。", "{name} 已被 {by} 使用。", "{name} 已被 {by} 使用。"),
            Self::Cannot(why) => crate::locale::message!("{name} 不能用作搜索快捷键：{why}。", "Cannot use {name} for search: {why}.", "{name} は検索に使えません：{why}。", "{name} 不能用作搜尋快捷鍵：{why}。", "{name} 不能用作搜尋快速鍵：{why}。"),
        }
    }

    /// What the log says.
    fn log(&self, shortcut: &Shortcut) -> String {
        format!("{} can't be the search shortcut: {self:?}", parts(shortcut).name)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Keys {
    Plugin,
    #[cfg(target_os = "linux")]
    Gnome,
}

impl Keys {
    fn here() -> Self {
        #[cfg(target_os = "linux")]
        if crate::gnome_keys::available() {
            return Self::Gnome;
        }
        Self::Plugin
    }

    fn take(self, app: &AppHandle, shortcut: Shortcut) -> Result<(), Taken> {
        match self {
            Self::Plugin => app
                .global_shortcut()
                .register(shortcut)
                .map_err(|e| Taken::from_plugin(&e.to_string())),
            #[cfg(target_os = "linux")]
            Self::Gnome => {
                use crate::gnome_keys::Refusal;
                let accelerator = gnome_accelerator(&shortcut)
                    .ok_or_else(|| Taken::Cannot("GNOME has no name for that key".into()))?;
                crate::gnome_keys::take(&accelerator, &search_command()).map_err(|refusal| match refusal {
                    Refusal::TakenBy(by) => Taken::By(by),
                    Refusal::Failed(why) => {
                        eprintln!("SeekGrain: GNOME's settings couldn't be changed: {why}");
                        Taken::Cannot("GNOME's settings couldn't be changed".into())
                    }
                })
            }
        }
    }

    /// GNOME takes Alt+Space, the default search key, for its window menu before the recorder sees it.
    fn free_default(self) {
        #[cfg(target_os = "linux")]
        if self == Self::Gnome {
            crate::gnome_keys::free_alt_space();
        }
    }

    fn release(self, app: &AppHandle, shortcut: Shortcut) {
        match self {
            Self::Plugin => {
                let _ = app.global_shortcut().unregister(shortcut);
            }
            #[cfg(target_os = "linux")]
            Self::Gnome => {
                let _ = shortcut;
                crate::gnome_keys::release();
            }
        }
    }
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn gnome_accelerator(shortcut: &Shortcut) -> Option<String> {
    let mut written: String = modifiers_named(shortcut, ["<Control>", "<Alt>", "<Shift>", "<Super>"]).collect();
    written.push_str(&keysym(shortcut.key)?);
    Some(written)
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn keysym(code: Code) -> Option<String> {
    let text = code.to_string();
    if let Some(letter) = text.strip_prefix("Key") {
        return Some(letter.to_ascii_lowercase());
    }
    if let Some(digit) = text.strip_prefix("Digit") {
        return Some(digit.to_owned());
    }
    if text.starts_with('F') && text[1..].parse::<u8>().is_ok() {
        return Some(text);
    }
    Some(
        match code {
            Code::Space => "space",
            Code::Enter => "Return",
            Code::Tab => "Tab",
            Code::Slash => "slash",
            Code::Period => "period",
            Code::Comma => "comma",
            Code::Minus => "minus",
            Code::Equal => "equal",
            Code::Semicolon => "semicolon",
            Code::Quote => "apostrophe",
            Code::Backquote => "grave",
            Code::Backslash => "backslash",
            Code::BracketLeft => "bracketleft",
            Code::BracketRight => "bracketright",
            Code::ArrowUp => "Up",
            Code::ArrowDown => "Down",
            Code::ArrowLeft => "Left",
            Code::ArrowRight => "Right",
            Code::Home => "Home",
            Code::End => "End",
            Code::PageUp => "Page_Up",
            Code::PageDown => "Page_Down",
            Code::Insert => "Insert",
            Code::Delete => "Delete",
            _ => return None,
        }
        .to_owned(),
    )
}

pub fn parse(text: &str) -> Result<Shortcut, Error> {
    let shortcut = Shortcut::from_str(text).map_err(|_| {
        Error::invalid(Reason::Unsupported, crate::locale::text("这个键不能用于快捷键。请换一个字母、数字、功能键或方向键。", "Choose a letter, number, function key or arrow key instead.", "英字、数字、ファンクションキー、または矢印キーを選んでください。", "這個鍵不能用於快捷鍵。請換一個字母、數字、功能鍵或方向鍵。", "這個鍵不能用於快速鍵。請換一個字母、數字、功能鍵或方向鍵。").into())
    })?;
    validate(&shortcut)?;
    Ok(shortcut)
}

pub fn canonical(shortcut: &Shortcut) -> String {
    shortcut.into_string()
}

fn validate(shortcut: &Shortcut) -> Result<(), Error> {
    let name = parts(shortcut).name;
    let mods = shortcut.mods & (Modifiers::CONTROL | Modifiers::ALT | Modifiers::SHIFT | Modifiers::SUPER);
    if !registrable(shortcut.key) {
        return Err(Error::invalid(
            Reason::Unsupported,
            crate::locale::message!("Windows 不支持用 {} 设置全局快捷键。请换一个字母、数字、功能键或方向键。", "Windows cannot register {}. Choose a letter, number, function key or arrow key.", "Windows に {} を登録できません。英字、数字、ファンクションキー、または矢印キーを選んでください。", "Windows 不支援用 {} 設定全局快捷鍵。請換一個字母、數字、功能鍵或方向鍵。", "Windows 不支援用 {} 設定全局快速鍵。請換一個字母、數字、功能鍵或方向鍵。", key_name(shortcut.key)),
        ));
    }
    if !mods.intersects(Modifiers::CONTROL | Modifiers::ALT | Modifiers::SUPER) {
        let key = if mods.contains(Modifiers::SHIFT) { name.clone() } else { key_name(shortcut.key) };
        return Err(Error::invalid(
            Reason::NeedsModifier,
            crate::locale::message!("{key} 需要与 Ctrl、Alt 或 Win 一起按下，否则在任何地方输入它都会打开搜索。", "Combine {key} with Ctrl, Alt or Win so typing it elsewhere does not open search.", "他のアプリで入力したときに検索が開かないよう、{key} を Ctrl、Alt、Win のいずれかと組み合わせてください。", "{key} 需要與 Ctrl、Alt 或 Win 一起按下，否則在任何地方輸入它都會開啟搜尋。", "{key} 需要與 Ctrl、Alt 或 Win 一起按下，否則在任何地方輸入它都會開啟搜尋。"),
        ));
    }
    let command = if cfg!(target_os = "macos") { Modifiers::SUPER } else { Modifiers::CONTROL };
    let reserved = |what: &str| {
        Err(Error::invalid(
            Reason::Reserved,
            crate::locale::message!("{name} 是{what}，设为全局快捷键会让它在其他程序中失效。请换一个组合，例如 Ctrl+Alt+{}。", "{name} is used for {what}. A global shortcut would block it in other apps. Try Ctrl+Alt+{} instead.", "{name} は「{what}」に使われています。登録すると他のアプリで使えなくなります。Ctrl+Alt+{} などを選んでください。", "{name} 是{what}，設為全局快捷鍵會讓它在其他程式中失效。請換一個組合，例如 Ctrl+Alt+{}。", "{name} 是{what}，設為全局快速鍵會讓它在其他程式中失效。請換一個組合，例如 Ctrl+Alt+{}。", key_name(shortcut.key)),
        ))
    };
    if cfg!(target_os = "macos") {
        if mods == Modifiers::SUPER && shortcut.key == Code::Space {
            return reserved(crate::locale::text("聚焦搜索的快捷键", "focusing search", "検索へのフォーカス", "聚焦搜尋的快捷鍵", "聚焦搜尋的快速鍵"));
        }
        if mods == Modifiers::SUPER && shortcut.key == Code::Tab {
            return reserved(crate::locale::text("切换应用的快捷键", "switching apps", "アプリの切り替え", "切換應用的快捷鍵", "切換應用的快速鍵"));
        }
        if mods == Modifiers::SUPER && matches!(shortcut.key, Code::KeyQ | Code::KeyW | Code::KeyH) {
            return reserved(crate::locale::text("退出、关闭或隐藏应用的快捷键", "quitting, closing or hiding apps", "アプリの終了・クローズ・非表示", "結束、關閉或隱藏應用的快捷鍵", "結束、關閉或隱藏應用的快速鍵"));
        }
    } else {
        if mods == Modifiers::ALT && shortcut.key == Code::F4 {
            return reserved(crate::locale::text("关闭窗口的快捷键", "closing windows", "ウィンドウを閉じる操作", "關閉視窗的快捷鍵", "關閉視窗的快速鍵"));
        }
        if mods == Modifiers::ALT && matches!(shortcut.key, Code::Tab | Code::Escape) {
            return reserved(crate::locale::text("切换窗口的快捷键", "switching windows", "ウィンドウの切り替え", "切換視窗的快捷鍵", "切換視窗的快速鍵"));
        }
        if mods == Modifiers::CONTROL.union(Modifiers::ALT) && shortcut.key == Code::Delete {
            return reserved(crate::locale::text("Windows 的安全选项", "Windows security options", "Windows セキュリティ", "Windows 的安全選項", "Windows 的安全選項"));
        }
        if mods == Modifiers::CONTROL.union(Modifiers::SHIFT) && shortcut.key == Code::Escape {
            return reserved(crate::locale::text("任务管理器的快捷键", "opening Task Manager", "タスク マネージャー", "工作管理員的快捷鍵", "工作管理員的快速鍵"));
        }
        if mods == Modifiers::CONTROL && shortcut.key == Code::Escape {
            return reserved(crate::locale::text("“开始”菜单的快捷键", "opening the Start menu", "スタートメニュー", "「開始」功能表的快捷鍵", "「開始」功能表的快速鍵"));
        }
    }
    if mods == command {
        let what = match shortcut.key {
            Code::KeyC => Some(crate::locale::text("所有程序通用的“复制”", "Copy", "コピー", "所有程式通用的「複製」", "所有程式通用的「複製」")),
            Code::KeyV => Some(crate::locale::text("所有程序通用的“粘贴”", "Paste", "貼り付け", "所有程式通用的「貼上」", "所有程式通用的「貼上」")),
            Code::KeyX => Some(crate::locale::text("所有程序通用的“剪切”", "Cut", "切り取り", "所有程式通用的「剪切」", "所有程式通用的「剪切」")),
            Code::KeyZ => Some(crate::locale::text("所有程序通用的“撤销”", "Undo", "元に戻す", "所有程式通用的「復原」", "所有程式通用的「復原」")),
            Code::KeyY => Some(crate::locale::text("所有程序通用的“重做”", "Redo", "やり直す", "所有程式通用的「重做」", "所有程式通用的「重做」")),
            Code::KeyA => Some(crate::locale::text("所有程序通用的“全选”", "Select All", "すべて選択", "所有程式通用的「全選」", "所有程式通用的「全選」")),
            _ => None,
        };
        if let Some(what) = what {
            return reserved(what);
        }
    }
    Ok(())
}

fn registrable(code: Code) -> bool {
    let text = code.to_string();
    let named = text.strip_prefix("Key").is_some_and(|rest| rest.len() == 1)
        || text.strip_prefix("Digit").is_some_and(|rest| rest.len() == 1)
        || text.strip_prefix("Numpad").is_some()
        || (text.starts_with('F') && text[1..].parse::<u8>().is_ok_and(|n| (1..=24).contains(&n)));
    named
        || matches!(
            code,
            Code::Equal
                | Code::Comma
                | Code::Minus
                | Code::Period
                | Code::Semicolon
                | Code::Slash
                | Code::Backquote
                | Code::BracketLeft
                | Code::Backslash
                | Code::BracketRight
                | Code::Quote
                | Code::Backspace
                | Code::Tab
                | Code::Space
                | Code::Enter
                | Code::CapsLock
                | Code::Escape
                | Code::PageUp
                | Code::PageDown
                | Code::End
                | Code::Home
                | Code::ArrowLeft
                | Code::ArrowUp
                | Code::ArrowRight
                | Code::ArrowDown
                | Code::PrintScreen
                | Code::Insert
                | Code::Delete
                | Code::NumLock
                | Code::ScrollLock
                | Code::Pause
        )
}

pub fn caution(shortcut: &Shortcut) -> Option<String> {
    if !cfg!(windows) {
        return None;
    }
    let name = parts(shortcut).name;
    let mods = shortcut.mods & (Modifiers::CONTROL | Modifiers::ALT | Modifiers::SHIFT | Modifiers::SUPER);
    let known = |code: Code| -> Option<&'static str> {
        Some(match code {
            Code::KeyQ => crate::locale::text("退出程序", "Quit", "終了", "結束程式", "結束程式"),
            Code::KeyW => crate::locale::text("关闭标签页", "Close tab", "タブを閉じる", "關閉標簽頁", "關閉標簽頁"),
            Code::KeyF => crate::locale::text("查找", "Find", "検索", "查找", "尋找"),
            Code::KeyS => crate::locale::text("保存", "Save", "保存", "儲存", "儲存"),
            Code::KeyP => crate::locale::text("打印", "Print", "印刷", "列印", "列印"),
            Code::KeyN => crate::locale::text("新建", "New", "新規", "新建", "新建"),
            Code::KeyT => crate::locale::text("新建标签页", "New tab", "新しいタブ", "新建標簽頁", "新建標簽頁"),
            Code::KeyO => crate::locale::text("打开", "Open", "開く", "開啟", "開啟"),
            Code::KeyR => crate::locale::text("刷新", "Refresh", "更新", "重新整理", "重新整理"),
            Code::KeyH => crate::locale::text("替换", "Replace", "置換", "替換", "替換"),
            Code::KeyB => crate::locale::text("加粗", "Bold", "太字", "粗體", "粗體"),
            Code::KeyI => crate::locale::text("斜体", "Italic", "斜体", "斜體", "斜體"),
            Code::KeyU => crate::locale::text("下划线", "Underline", "下線", "下劃線", "下劃線"),
            Code::KeyK => crate::locale::text("插入链接", "Insert link", "リンクを挿入", "插入連結", "插入連結"),
            Code::KeyL => crate::locale::text("定位地址栏", "Focus address bar", "アドレスバーに移動", "定位地址欄", "定位地址欄"),
            Code::KeyE => crate::locale::text("搜索", "Search", "検索", "搜尋", "搜尋"),
            Code::KeyD => crate::locale::text("收藏", "Bookmark", "ブックマーク", "收藏", "收藏"),
            Code::KeyG => crate::locale::text("查找下一个", "Find next", "次を検索", "查找下一個", "尋找下一個"),
            Code::KeyJ => crate::locale::text("下载列表", "Downloads", "ダウンロード一覧", "下載列表", "下載清單"),
            Code::Space => crate::locale::text("切换输入法", "Switch input method", "入力方式の切り替え", "切換輸入法", "切換輸入法"),
            _ => return None,
        })
    };
    let common = if mods == Modifiers::CONTROL {
        Some(known(shortcut.key).map_or(crate::locale::text("其他程序常用的组合", "a common app shortcut", "他のアプリでよく使われるショートカット", "其他程式常用的組合", "其他程式常用的組合").to_owned(), |what| format!("许多程序中的“{what}”")))
    } else if mods == Modifiers::CONTROL.union(Modifiers::SHIFT) {
        Some(crate::locale::text("一些程序（如浏览器、编辑器）中的快捷键", "a shortcut in browsers, editors and other apps", "ブラウザーやエディターなどのショートカット", "一些程式（如瀏覽器、編輯器）中的快捷鍵", "一些程式（如瀏覽器、編輯器）中的快速鍵").to_owned())
    } else if mods == Modifiers::ALT && shortcut.key == Code::Space {
        Some(crate::locale::text("Windows 的窗口菜单", "the Windows window menu", "ウィンドウメニューのショートカット", "Windows 的視窗功能表", "Windows 的視窗功能表").to_owned())
    } else if mods == Modifiers::ALT {
        Some(crate::locale::text("程序菜单的访问键", "a menu access key", "メニューのアクセスキー", "程式功能表的存取鍵", "程式功能表的存取鍵").to_owned())
    } else if mods == Modifiers::SHIFT.union(Modifiers::ALT) {
        Some(crate::locale::text("切换输入语言的组合", "an input language shortcut", "入力言語を切り替えるショートカット", "切換輸入語言的組合", "切換輸入語言的組合").to_owned()).filter(|_| matches!(shortcut.key, Code::Digit0 | Code::Backquote))
    } else {
        None
    };
    common.map(|what| {
        crate::locale::message!("{name} 是{what}，设为搜索快捷键后，其他程序将收不到它。如有影响，可改用 Ctrl+Alt 或 Win 加其他键的组合。", "{name} is {what}. Using it for search prevents other apps from receiving it. If needed, use Ctrl+Alt or Win with a different key.", "{name} は{what}です。検索に割り当てると他のアプリで使えなくなります。必要に応じて Ctrl+Alt または Win と別のキーを組み合わせてください。", "{name} 是{what}，設為搜尋快捷鍵後，其他程式將收不到它。如有影響，可改用 Ctrl+Alt 或 Win 加其他鍵的組合。", "{name} 是{what}，設為搜尋快速鍵後，其他程式將收不到它。如有影響，可改用 Ctrl+Alt 或 Win 加其他鍵的組合。")
    })
}

const SUPER_WORD: &str = if cfg!(target_os = "macos") {
    "Cmd"
} else if cfg!(windows) {
    "Win"
} else {
    "Super"
};

pub fn parts(shortcut: &Shortcut) -> Parts {
    let mac = cfg!(target_os = "macos");
    let mut keys = Vec::new();
    let mut name = Vec::new();
    for (modifier, symbol, word) in [
        (Modifiers::CONTROL, "⌃", "Ctrl"),
        (Modifiers::ALT, "⌥", if mac { "Option" } else { "Alt" }),
        (Modifiers::SHIFT, "⇧", "Shift"),
        (Modifiers::SUPER, "⌘", SUPER_WORD),
    ] {
        if shortcut.mods.contains(modifier) {
            keys.push(if mac { symbol } else { word }.to_owned());
            name.push(word.to_owned());
        }
    }
    let key = key_name(shortcut.key);
    keys.push(key.clone());
    name.push(key);
    Parts {
        keys,
        name: name.join("+"),
    }
}

fn key_name(code: Code) -> String {
    let named = match code {
        Code::ArrowUp => "↑",
        Code::ArrowDown => "↓",
        Code::ArrowLeft => "←",
        Code::ArrowRight => "→",
        Code::PageUp => "PgUp",
        Code::PageDown => "PgDn",
        Code::Backquote => "`",
        Code::Minus => "-",
        Code::Equal => "=",
        Code::BracketLeft => "[",
        Code::BracketRight => "]",
        Code::Backslash => "\\",
        Code::Semicolon => ";",
        Code::Quote => "'",
        Code::Comma => ",",
        Code::Period => ".",
        Code::Slash => "/",
        _ => "",
    };
    if !named.is_empty() {
        return named.to_owned();
    }
    let text = code.to_string();
    text.strip_prefix("Key")
        .or_else(|| text.strip_prefix("Digit"))
        .unwrap_or(&text)
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shortcut(text: &str) -> Shortcut {
        text.parse().unwrap()
    }

    #[test]
    fn rejects_key_without_modifier() {
        for text in ["KeyK", "shift+KeyK", "Space", "shift+Digit1"] {
            let Err(error) = parse(text) else { panic!("{text} was taken") };
            assert_eq!((error.kind, error.reason), ("invalid", Reason::NeedsModifier), "{text}");
            assert!(error.message.contains("Ctrl、Alt 或 Win"), "{}", error.message);
        }
    }

    #[cfg(windows)]
    #[test]
    fn each_refusal_says_why() {
        let reason = |text: &str| parse(text).err().map(|e| (e.reason, e.message));
        let (why, message) = reason("control+KeyZ").expect("Ctrl+Z refused");
        assert_eq!(why, Reason::Reserved);
        assert!(message.contains("撤销") && message.contains("Ctrl+Alt+Z"), "{message}");
        for text in ["control+KeyC", "control+KeyV", "control+KeyX", "control+KeyA", "control+KeyY", "alt+F4", "control+alt+Delete", "control+shift+Escape"] {
            assert_eq!(reason(text).map(|r| r.0), Some(Reason::Reserved), "{text}");
        }
        assert_eq!(reason("control+IntlBackslash").map(|r| r.0), Some(Reason::Unsupported));
        for text in ["control+KeyQ", "control+alt+KeyZ", "control+shift+KeyZ", "super+alt+KeyK", "control+alt+Space", "alt+Space", "control+F12", "control+Numpad5"] {
            assert!(parse(text).is_ok(), "{text}");
        }
        assert!(caution(&shortcut("control+KeyQ")).is_some_and(|c| c.contains("退出程序")));
        assert!(caution(&shortcut("alt+Space")).is_some());
        assert!(caution(&shortcut("control+alt+KeyK")).is_none());
        assert_eq!(
            caution(&shortcut("control+shift+Space")).as_deref(),
            Some("Ctrl+Shift+Space 是一些程序（如浏览器、编辑器）中的快捷键，设为搜索快捷键后，其他程序将收不到它。如有影响，可改用 Ctrl+Alt 或 Win 加其他键的组合。")
        );
        assert!(caution(&shortcut("super+alt+KeyK")).is_none());
    }

    #[test]
    fn windows_answers_are_told_apart() {
        assert_eq!(Taken::from_plugin("HotKey already registered: HotKey { mods: CONTROL, key: KeyQ, id: 1 }"), Taken::Registered);
        assert_eq!(Taken::from_plugin("Unable to register hotkey: Unknown VKCode for Lang1"), Taken::NoKey);
        let other = Taken::from_plugin("Access is denied. (os error 5)");
        assert_eq!(other.reason(), Reason::System);
        assert!(other.sentence(&shortcut("control+alt+KeyK")).contains("os error 5"));
        assert!(Taken::Registered.sentence(&shortcut("super+KeyS")).contains("Windows 自身保留"));
    }

    /// Windows as the tests see it: what is held by SeekGrain, what other programs hold, and every call in order.
    #[derive(Default)]
    struct System {
        ours: std::cell::RefCell<Vec<Shortcut>>,
        others: Vec<Shortcut>,
        calls: std::cell::RefCell<Vec<String>>,
    }

    impl System {
        fn holding(ours: &[&str], others: &[&str]) -> Self {
            Self {
                ours: std::cell::RefCell::new(ours.iter().map(|t| shortcut(t)).collect()),
                others: others.iter().map(|t| shortcut(t)).collect(),
                calls: Default::default(),
            }
        }

        fn ours(&self) -> Vec<String> {
            self.ours.borrow().iter().map(|s| parts(s).name).collect()
        }

        fn calls(&self) -> Vec<String> {
            self.calls.borrow().clone()
        }
    }

    impl Register for System {
        fn take(&self, shortcut: Shortcut) -> Result<(), Taken> {
            self.calls.borrow_mut().push(format!("take {}", parts(&shortcut).name));
            // RegisterHotKey refuses a combination any thread holds, SeekGrain's own included.
            if self.others.contains(&shortcut) || self.ours.borrow().contains(&shortcut) {
                return Err(Taken::Registered);
            }
            self.ours.borrow_mut().push(shortcut);
            Ok(())
        }

        fn release(&self, shortcut: Shortcut) {
            self.calls.borrow_mut().push(format!("release {}", parts(&shortcut).name));
            self.ours.borrow_mut().retain(|held| *held != shortcut);
        }
    }

    fn inner_with(active: Option<&str>) -> Inner {
        Inner::new(active.map(shortcut), ChosenIn::Mesa, Keys::Plugin)
    }

    #[test]
    fn a_refused_change_never_lets_go_of_the_shortcut_in_use() {
        let system = System::holding(&["control+alt+KeyK"], &["control+alt+KeyJ"]);
        let mut inner = inner_with(Some("control+alt+KeyK"));
        let mut saved = false;
        let error = inner.switch(&system, shortcut("control+alt+KeyJ"), || { saved = true; Ok(()) }).unwrap_err();
        assert_eq!((error.kind, error.reason), ("failed", Reason::Taken));
        assert!(error.message.contains("Ctrl+Alt+J 已被其他程序注册") && error.message.ends_with("搜索快捷键仍是 Ctrl+Alt+K。"), "{}", error.message);
        assert!(!saved, "nothing is saved when Windows refuses");
        assert_eq!(system.calls(), ["take Ctrl+Alt+J"], "Ctrl+Alt+K is never released");
        assert_eq!(system.ours(), ["Ctrl+Alt+K"]);
        assert_eq!(inner.active, Some(shortcut("control+alt+KeyK")));
        assert_eq!(inner.missed, None);
    }

    #[test]
    fn a_change_takes_the_new_one_first_and_lets_go_of_the_old_one_once_saved() {
        let system = System::holding(&["control+alt+KeyK"], &[]);
        let mut inner = inner_with(Some("control+alt+KeyK"));
        let changed = inner.switch(&system, shortcut("control+alt+KeyM"), || {
            system.calls.borrow_mut().push("save".into());
            Ok(())
        });
        assert_eq!(changed, Ok(true));
        assert_eq!(system.calls(), ["take Ctrl+Alt+M", "save", "release Ctrl+Alt+K"]);
        assert_eq!(system.ours(), ["Ctrl+Alt+M"]);
        assert_eq!(inner.active, Some(shortcut("control+alt+KeyM")));
    }

    #[test]
    fn a_change_that_cannot_be_saved_keeps_the_shortcut_in_use() {
        let system = System::holding(&["control+alt+KeyK"], &[]);
        let mut inner = inner_with(Some("control+alt+KeyK"));
        let error = inner.switch(&system, shortcut("control+alt+KeyN"), || Err("拒绝访问。".into())).unwrap_err();
        assert_eq!(error.reason, Reason::Save);
        assert_eq!(error.message, "无法保存设置，搜索快捷键仍是 Ctrl+Alt+K。原因：拒绝访问。");
        assert_eq!(system.calls(), ["take Ctrl+Alt+N", "release Ctrl+Alt+N"], "only the new one is let go");
        assert_eq!(system.ours(), ["Ctrl+Alt+K"]);
        assert_eq!(inner.active, Some(shortcut("control+alt+KeyK")));
    }

    /// While recording, a press of the shortcut in use comes from Windows, not the page (`pressed`); choosing it
    /// again registers nothing (RegisterHotKey would refuse SeekGrain's own combination).
    #[test]
    fn choosing_the_shortcut_in_use_again_registers_nothing() {
        let system = System::holding(&["control+alt+KeyK"], &[]);
        let mut inner = inner_with(Some("control+alt+KeyK"));
        assert_eq!(inner.switch(&system, shortcut("control+alt+KeyK"), || Ok(())), Ok(false));
        assert!(system.calls().is_empty());
        assert_eq!(system.ours(), ["Ctrl+Alt+K"]);
    }

    #[test]
    fn a_working_shortcut_clears_what_the_start_missed() {
        let system = System::holding(&[], &["control+shift+Space"]);
        let mut inner = inner_with(None);
        inner.missed = Some(shortcut("control+shift+Space"));
        inner.missed_why = Some(Taken::Registered);
        // A refused attempt leaves the start's notice as it was: there is still no shortcut.
        let system_j = System::holding(&[], &["control+shift+Space", "control+alt+KeyJ"]);
        let error = inner.switch(&system_j, shortcut("control+alt+KeyJ"), || Ok(())).unwrap_err();
        assert!(error.message.ends_with("目前没有可用的搜索快捷键。"), "{}", error.message);
        assert!(inner.missed.is_some() && inner.active.is_none());
        // A working one clears it.
        assert_eq!(inner.switch(&system, shortcut("control+alt+KeyK"), || Ok(())), Ok(true));
        assert_eq!(system.calls(), ["take Ctrl+Alt+K"]);
        assert_eq!((inner.active, inner.missed, inner.missed_why), (Some(shortcut("control+alt+KeyK")), None, None));
    }

    #[test]
    fn a_desktop_that_keeps_one_binding_is_given_the_old_one_back() {
        struct OneBinding(System);
        impl Register for OneBinding {
            fn take(&self, shortcut: Shortcut) -> Result<(), Taken> {
                self.0.calls.borrow_mut().push(format!("take {}", parts(&shortcut).name));
                *self.0.ours.borrow_mut() = vec![shortcut];
                Ok(())
            }
            fn release(&self, shortcut: Shortcut) {
                self.0.release(shortcut);
            }
            fn replaces(&self) -> bool {
                true
            }
        }
        let system = OneBinding(System::holding(&["control+alt+KeyK"], &[]));
        let mut inner = inner_with(Some("control+alt+KeyK"));
        assert!(inner.switch(&system, shortcut("control+alt+KeyN"), || Err("full".into())).is_err());
        assert_eq!(system.0.calls(), ["take Ctrl+Alt+N", "take Ctrl+Alt+K"]);
        assert_eq!(inner.switch(&system, shortcut("control+alt+KeyM"), || Ok(())), Ok(true));
        assert_eq!(system.0.ours(), ["Ctrl+Alt+M"], "the replaced binding is not released afterwards");
    }

    #[cfg(windows)]
    #[test]
    fn the_default_is_digups_ctrl_shift_space() {
        let default = default_shortcut();
        assert_eq!(parts(&default).name, "Ctrl+Shift+Space");
        assert!(validate(&default).is_ok());
        let pressed = Pressed::of(&default);
        assert_eq!((pressed.code.as_str(), pressed.ctrl, pressed.shift, pressed.alt, pressed.meta), ("Space", true, true, false, false));
        assert_eq!(parse(&pressed.shortcut).unwrap(), default);
    }

    #[test]
    fn key_round_trips() {
        for text in [
            "alt+Space",
            "control+alt+Space",
            "shift+control+KeyK",
            "super+alt+ArrowUp",
            "control+F12",
            "alt+Digit7",
        ] {
            let shortcut = shortcut(text);
            assert_eq!(parse(&canonical(&shortcut)).unwrap(), shortcut, "{text}");
        }
        assert_eq!(
            canonical(&shortcut("Ctrl+Alt+KeyK")),
            canonical(&shortcut("alt+control+KeyK"))
        );
    }
}
