use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_opener::OpenerExt;

use crate::{
    browse::{self, Categories, Category},
    embed::ModelStatus,
    folder_access::{FolderAccess, Pane},
    folder_counts::{self, FolderCounts},
    hotkey::{self, Hotkey},
    index::{Index, IndexStatus, Page, Stats},
    main_window,
    progress::Progress,
    settings::{Settings, SettingsStore},
    shown_folder::{self, ShownFolder},
    shown_listing::{self, ShownListing},
    startup,
    store::{Filter, Hit},
    thumbnail::{FolderPreviews, PreviewServer},
};

#[tauri::command]
pub fn home_dir(app: AppHandle) -> String {
    app.path()
        .home_dir()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default()
}

#[tauri::command]
pub async fn list_dir(path: String, app: AppHandle) -> Result<shown_listing::Said, String> {
    app.state::<FolderAccess>().reading(Path::new(&path));
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<ShownListing>()
            .read(&path, &app.state::<Index>(), &app.state::<FolderAccess>())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn refresh_folder(path: String, generation: u64, app: AppHandle) -> Result<shown_listing::Refreshed, String> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<ShownListing>()
            .refresh(&path, generation, &app.state::<Index>(), &app.state::<FolderAccess>())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn watch_shown_folder(path: Option<String>, app: AppHandle, shown: State<'_, ShownFolder>) -> Result<(), String> {
    shown.set(path.filter(|path| !path.is_empty()).map(PathBuf::from), move |folder| {
        let _ = app.emit_to(
            main_window::LABEL,
            shown_folder::CHANGED_EVENT,
            folder.to_string_lossy(),
        );
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    pub empty: bool,
    pub progress: Option<Progress>,
    pub storage: Option<crate::index::StorageProblem>,
    #[serde(flatten)]
    pub stats: Stats,
}

fn overview(index: &Index) -> Overview {
    let progress = index.progress();
    Overview {
        empty: progress.is_none() && index.is_empty(),
        progress,
        storage: index.storage_problem(),
        stats: index.stats(),
    }
}

#[tauri::command(async)]
pub fn retry_storage(index: State<'_, Index>) -> Result<(), String> {
    index.retry_storage()
}

#[derive(Serialize)]
pub struct IndexView {
    overview: Overview,
    folder: Option<shown_listing::Statuses>,
    lists: Option<ListStates>,
}

#[tauri::command(async)]
pub fn index_view(
    listing: Option<u64>,
    lists: Option<u64>,
    list_states: bool,
    index: State<'_, Index>,
    shown: State<'_, ShownListing>,
) -> IndexView {
    let folder = listing.map(|generation| shown.statuses(generation, &index));
    let lists = lists.map(|version| list_states_of(version, list_states, &index));
    IndexView {
        overview: overview(&index),
        folder,
        lists,
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    pub path: String,
    pub name: String,
    pub folder: String,
    pub category: Category,
    pub modified: i64,
    pub size: u64,
    pub score: f32,
    #[serde(flatten)]
    pub why: crate::store::Why,
    pub copies: Vec<String>,
}

impl From<Hit> for SearchHit {
    fn from(hit: Hit) -> Self {
        Self {
            name: hit
                .path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default(),
            path: hit.path.to_string_lossy().into_owned(),
            folder: hit.folder,
            category: hit.category,
            modified: hit.modified_ms,
            size: hit.size,
            score: hit.score,
            why: hit.why,
            copies: hit
                .copies
                .iter()
                .map(|path| path.to_string_lossy().into_owned())
                .collect(),
        }
    }
}

#[tauri::command(async)]
pub fn refine_moment(
    path: String,
    search: u64,
    window: tauri::WebviewWindow,
    index: State<'_, Index>,
) -> Result<Option<u64>, String> {
    let path = Path::new(&path);
    if !browse::is_listed_file(path) {
        return Err(crate::locale::text("这不是寻微会列出的文件。", "SeekGrain cannot list this file.", "このファイルは表示の対象外です。", "這不是尋微會列出的檔案。", "這不是尋微會列出的檔案。").into());
    }
    index.refine_moment(window.label(), search, path)
}

#[tauri::command]
pub fn stop_refining(path: String, search: u64, window: tauri::WebviewWindow, index: State<'_, Index>) -> Result<(), String> {
    index.stop_refining(window.label(), search, Path::new(&path))
}

#[tauri::command(async)]
pub fn match_details(
    path: String,
    query: String,
    at: Option<u64>,
    window: tauri::WebviewWindow,
    index: State<'_, Index>,
) -> Result<crate::matches::Details, String> {
    let path = Path::new(&path);
    if !browse::is_listed_file(path) {
        return Err(crate::locale::text("这不是寻微会列出的文件。", "SeekGrain cannot list this file.", "このファイルは表示の対象外です。", "這不是尋微會列出的檔案。", "這不是尋微會列出的檔案。").into());
    }
    crate::access::on_behalf(Some(crate::access::Behalf::showing_in(window.label())), || {
        let _pin = shown(path)?;
        index.match_details(path, &query, at)
    })
}

fn shown(path: &Path) -> Result<crate::access::Pin, String> {
    crate::access::admit(path, crate::access::Purpose::Show).map_err(|refused| refused.says().to_owned())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchPage {
    pub id: u64,
    pub hits: Vec<SearchHit>,
    pub more: bool,
    pub close: bool,
    pub weak_from: Option<usize>,
    pub more_close: bool,
}

impl From<Page> for SearchPage {
    fn from(page: Page) -> Self {
        Self {
            id: page.id,
            hits: page.hits.into_iter().map(SearchHit::from).collect(),
            more: page.more,
            close: page.close,
            weak_from: page.weak_from,
            more_close: page.more_close,
        }
    }
}

#[derive(Deserialize)]
pub struct SearchFilter {
    category: Option<Category>,
    from: Option<i64>,
    to: Option<i64>,
    language: Option<String>,
    project: Option<String>,
    tests: Option<bool>,
}

#[tauri::command(async)]
pub fn search(
    query: String,
    filter: SearchFilter,
    files: Option<Vec<String>>,
    window: tauri::WebviewWindow,
    index: State<'_, Index>,
) -> Result<SearchPage, String> {
    let project = match filter.project {
        Some(name) => Some(index.code_project_folder(&name)?.unwrap_or(-1)),
        None => None,
    };
    let language = filter.language.as_deref().and_then(crate::embed::code::language_named);
    let code = crate::store::CodeFilter {
        language,
        project,
        tests: filter.tests.unwrap_or(false),
    };
    let filter = Filter {
        category: filter.category,
        from_ms: filter.from,
        to_ms: filter.to,
        code,
    };
    Ok(index
        .search_for(window.label(), &query, &to_paths(files.unwrap_or_default()), filter)?
        .into())
}

#[tauri::command(async)]
pub fn search_more(id: u64, index: State<'_, Index>) -> Result<SearchPage, String> {
    Ok(index.search_more(id)?.into())
}

#[tauri::command(async)]
pub fn set_indexing_paused(paused: bool, generation: Option<u64>, index: State<'_, Index>) -> Result<(), String> {
    index.pause_current(paused, generation)
}

#[tauri::command]
pub fn set_indexing_turbo(enabled: bool, generation: Option<u64>, index: State<'_, Index>) {
    index.set_turbo(enabled, generation);
}

#[tauri::command(async)]
pub fn add_to_index(
    paths: Vec<String>,
    completing: Option<String>,
    index: State<'_, Index>,
    access: State<'_, FolderAccess>,
) -> Result<(), String> {
    let paths = to_paths(paths);
    access.indexing(paths.iter().map(PathBuf::as_path));
    match completing {
        Some(folder) => index.add_completing(&paths, Path::new(&folder)),
        None => index.add_many(&paths),
    }
}

#[tauri::command(async)]
pub fn add_folders(
    paths: Vec<String>,
    index: State<'_, Index>,
    access: State<'_, FolderAccess>,
) -> Result<crate::index::AddedFolders, String> {
    let paths = to_paths(paths);
    access.indexing(paths.iter().map(PathBuf::as_path));
    index.add_folders(&paths)
}

#[tauri::command(async)]
pub fn exclude_within(
    root: String,
    paths: Vec<String>,
    app: AppHandle,
    index: State<'_, Index>,
    previews: State<'_, PreviewServer>,
) -> Result<Vec<String>, String> {
    let kept = index.exclude_within(Path::new(&root), &to_paths(paths))?;
    let left = previews.forget_all();
    withdraw_playing(&app);
    if !left.is_empty() {
        eprintln!("SeekGrain: {} saved previews couldn't be removed: {}", left.len(), left.join("; "));
    }
    Ok(kept.iter().map(|path| path.display().to_string()).collect())
}

#[tauri::command(async)]
pub fn remove_from_index(
    paths: Vec<String>,
    app: AppHandle,
    index: State<'_, Index>,
    previews: State<'_, PreviewServer>,
) -> Result<(), String> {
    index.remove_many(&to_paths(paths))?;
    // SeekGrain: previews are kept by a hash of path and time, so the removed folder's can't be picked out;
    // drop them all (they are made again when needed).
    let left = previews.forget_all();
    withdraw_playing(&app);
    if !left.is_empty() {
        eprintln!("SeekGrain: {} saved previews couldn't be removed: {}", left.len(), left.join("; "));
        return Err(format!("the folder was removed, but {} saved previews couldn't be deleted", left.len()));
    }
    Ok(())
}

#[tauri::command(async)]
pub fn open_file(path: String, app: AppHandle) -> Result<(), String> {
    let file = Path::new(&path);
    if !file.exists() {
        return Err(crate::locale::text("文件已被移动或删除。", "The file was moved or deleted.", "ファイルが移動または削除されました。", "檔案已被移動或刪除。", "檔案已被移動或刪除。").into());
    }
    if !browse::is_listed_file(file) {
        return Err(crate::locale::text("寻微不会打开这种文件。", "SeekGrain does not open this file type.", "この種類のファイルは開けません。", "尋微不會開啟這種檔案。", "尋微不會開啟這種檔案。").into());
    }
    if browse::category_of(&file.file_name().unwrap_or_default().to_string_lossy()) == Some(browse::Category::Code) {
        if crate::editor::open_at(file, 1)? {
            return Ok(());
        }
        return crate::editor::open_as_text(file);
    }
    let kind = file.extension().map_or_else(
        || crate::locale::text("这种", "this type of", "この種類の", "這種", "這種").to_owned(),
        |extension| format!(".{}", extension.to_string_lossy().to_lowercase()),
    );
    #[cfg(target_os = "macos")]
    if !has_app_for(file) {
        return Err(format!("No app on this Mac opens {kind} files."));
    }
    app.opener().open_path(path.as_str(), None::<&str>).map_err(|e| {
        let why = e.to_string();
        if why.starts_with("Launcher") {
            crate::locale::message!("没有程序打开它：可能没有为 {kind} 文件设置默认打开程序。", "No app opened the file. A default app may not be set for {kind} files.", "ファイルを開けませんでした。{kind} ファイルの既定のアプリが未設定の可能性があります。", "沒有程式開啟它：可能沒有為 {kind} 檔案設定預設開啟程式。", "沒有程式開啟它：可能沒有為 {kind} 檔案設定預設開啟程式。")
        } else {
            why
        }
    })
}

#[tauri::command(async)]
pub fn open_file_at(path: String, at: Option<f64>, app: AppHandle) -> Result<(), String> {
    let file = Path::new(&path);
    if file.exists() && browse::is_listed_file(file) && let Some(at) = at {
        let kind = browse::category_of(&file.file_name().unwrap_or_default().to_string_lossy());
        let (page, seconds) = match kind {
            Some(browse::Category::Document) if at >= 1.0 => (Some(at as u32), None),
            Some(browse::Category::Video | browse::Category::Audio) => (None, Some(at)),
            _ => (None, None),
        };
        if (page.is_some() || seconds.is_some()) && crate::moments::open_at(file, page, seconds) {
            return Ok(());
        }
    }
    open_file(path, app)
}

#[tauri::command(async)]
pub fn code_peek(path: String, line: Option<u64>) -> Result<Vec<Vec<crate::highlight::Part>>, String> {
    let file = Path::new(&path);
    if !browse::is_listed_file(file) {
        return Err(crate::locale::text("这不是寻微会列出的文件。", "SeekGrain cannot list this file.", "このファイルは表示の対象外です。", "這不是尋微會列出的檔案。", "這不是尋微會列出的檔案。").into());
    }
    let _pin = shown(file)?;
    crate::highlight::peek(file, line)
}

#[tauri::command(async)]
pub fn text_peek(path: String) -> Result<Vec<String>, String> {
    const PLAIN: &[&str] = &["txt", "md", "markdown", "log", "csv", "tsv", "ini", "cfg", "conf"];
    const MOST_LINES: usize = 14;
    const MOST_CHARS: usize = 900;
    let file = Path::new(&path);
    let plain = file
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| PLAIN.iter().any(|plain| extension.eq_ignore_ascii_case(plain)));
    if !plain || !browse::is_listed_file(file) {
        return Err("not a plain text file".into());
    }
    let mut first = String::new();
    crate::reader::previews().passages(file, &mut |_, passage| {
        first = passage.chars().take(MOST_CHARS).collect();
        false
    })?;
    Ok(first
        .lines()
        .map(str::trim_end)
        .filter(|line| !line.trim().is_empty())
        .take(MOST_LINES)
        .map(str::to_owned)
        .collect())
}

#[tauri::command(async)]
pub fn code_projects(index: State<'_, Index>) -> Result<Vec<String>, String> {
    Ok(index.code_projects()?.into_iter().map(|(name, _)| name).collect())
}

#[tauri::command(async)]
pub fn also_in(path: String, line: u64, index: State<'_, Index>) -> Result<Vec<crate::index::AlsoIn>, String> {
    if !browse::is_listed_file(Path::new(&path)) {
        return Err(crate::locale::text("这不是寻微会列出的文件。", "SeekGrain cannot list this file.", "このファイルは表示の対象外です。", "這不是尋微會列出的檔案。", "這不是尋微會列出的檔案。").into());
    }
    index.also_in(Path::new(&path), line)
}

#[tauri::command(async)]
pub fn code_file(path: String, query: String) -> Result<crate::highlight::CodeFile, String> {
    let file = Path::new(&path);
    if !browse::is_listed_file(file) {
        return Err(crate::locale::text("这不是寻微会列出的文件。", "SeekGrain cannot list this file.", "このファイルは表示の対象外です。", "這不是尋微會列出的檔案。", "這不是尋微會列出的檔案。").into());
    }
    let _pin = shown(file)?;
    crate::highlight::code_file(file, &query)
}

#[tauri::command(async)]
pub fn open_code(path: String, line: u32, app: AppHandle) -> Result<(), String> {
    if !browse::is_listed_file(Path::new(&path)) {
        return Err(crate::locale::text("寻微不会打开这种文件。", "SeekGrain does not open this file type.", "この種類のファイルは開けません。", "尋微不會開啟這種檔案。", "尋微不會開啟這種檔案。").into());
    }
    let _ = app;
    if crate::editor::open_at(Path::new(&path), line.max(1))? {
        return Ok(());
    }
    crate::editor::open_as_text(Path::new(&path))
}

#[cfg(target_os = "macos")]
fn has_app_for(path: &Path) -> bool {
    let url = objc2_foundation::NSURL::fileURLWithPath(&objc2_foundation::NSString::from_str(&path.to_string_lossy()));
    objc2_app_kit::NSWorkspace::sharedWorkspace()
        .URLForApplicationToOpenURL(&url)
        .is_some()
}

#[tauri::command(async)]
pub fn paging(path: String) -> Option<crate::document_preview::Paging> {
    if !browse::is_listed_file(Path::new(&path)) {
        return None;
    }
    crate::reader::previews().paging(&path)
}

#[tauri::command]
pub fn allow_playing(path: String, window: tauri::WebviewWindow, playing: State<'_, crate::media::Playing>) -> Result<String, String> {
    let file = Path::new(&path);
    let category = browse::category_of(&file.file_name().unwrap_or_default().to_string_lossy());
    if !browse::is_listed_file(file) || !matches!(category, Some(Category::Video | Category::Audio)) {
        return Err(crate::locale::text("这不是寻微可以播放的音频或视频。", "This audio or video file cannot be played in SeekGrain.", "この音声または動画は SeekGrain で再生できません。", "這不是尋微可以播放的音訊或影片。", "這不是尋微可以播放的音訊或影片。").into());
    }
    playing.allow(window.label(), file)
}

#[tauri::command]
pub fn stop_playing(ticket: String, playing: State<'_, crate::media::Playing>) {
    playing.stop(&ticket);
}

/// Stop playback of every file the gate no longer admits (after a folder was removed or excluded, or the
/// index data cleared). Each read checks again anyway (`media.rs`).
pub fn withdraw_playing(app: &AppHandle) {
    use tauri::Emitter;
    if let Some(playing) = app.try_state::<crate::media::Playing>() {
        for (owner, token) in playing.withdraw() {
            let _ = app.emit_to(owner.as_str(), crate::media::WITHDRAWN, token);
        }
    }
}

#[derive(Deserialize)]
pub struct PickFilter {
    name: String,
    extensions: Vec<String>,
}

#[tauri::command(async)]
pub fn pick_query_files(
    filters: Vec<PickFilter>,
    window: tauri::WebviewWindow,
    index: State<'_, Index>,
) -> Result<Vec<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let mut dialog = window.dialog().file().set_title(crate::locale::text("选择作为样例的文件", "Choose example files", "検索に使うサンプルファイルを選択", "選擇作為樣例的檔案", "選擇作為樣例的檔案")).set_parent(&window);
    for filter in &filters {
        let extensions: Vec<&str> = filter.extensions.iter().map(String::as_str).collect();
        dialog = dialog.add_filter(&filter.name, &extensions);
    }
    let picked = dialog.blocking_pick_files().unwrap_or_default();
    Ok(picked
        .into_iter()
        .filter_map(|file| file.into_path().ok())
        .filter(|path| index.grant_attachment_for(window.label(), path))
        .map(|path| path.to_string_lossy().into_owned())
        .collect())
}

#[tauri::command]
pub fn accept_drop(paths: Vec<String>, window: tauri::WebviewWindow, index: State<'_, Index>) -> Vec<String> {
    index
        .accept_drop(window.label(), &to_paths(paths))
        .into_iter()
        .map(|path| path.to_string_lossy().into_owned())
        .collect()
}

#[tauri::command]
pub fn keep_attachments(paths: Vec<String>, window: tauri::WebviewWindow, app: AppHandle, index: State<'_, Index>) {
    index.keep_attachments(window.label(), &to_paths(paths));
    withdraw_playing(&app);
}

#[tauri::command(async)]
pub fn copy_files(paths: Vec<String>, window: tauri::WebviewWindow) -> Result<(), String> {
    let files: Vec<PathBuf> = to_paths(paths)
        .into_iter()
        .filter(|path| browse::is_listed_file(path))
        .collect();
    if files.is_empty() {
        return Err(crate::locale::text("这些文件已被移动或删除。", "These files were moved or deleted.", "ファイルが移動または削除されました。", "這些檔案已被移動或刪除。", "這些檔案已被移動或刪除。").into());
    }
    #[cfg(windows)]
    {
        let owner = window.hwnd().map_err(|e| e.to_string())?;
        crate::clipboard::copy_files(owner, &files)
    }
    #[cfg(target_os = "macos")]
    {
        let _ = window;
        crate::clipboard::copy_files(&files)
    }
    #[cfg(target_os = "linux")]
    {
        crate::clipboard::copy_files(&window, &files)
    }
    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    {
        let _ = window;
        Err("Copying files isn't supported on this platform yet.".into())
    }
}

const PROJECT_URL: &str = "https://github.com/biantsh/mesa";

#[tauri::command(async)]
pub fn open_project_page(app: AppHandle) -> Result<(), String> {
    app.opener()
        .open_url(PROJECT_URL, None::<&str>)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn notices() -> tauri::ipc::Response {
    tauri::ipc::Response::new(crate::notices::NOTICES.to_owned())
}

#[tauri::command(async)]
pub fn open_notice_link(url: String, app: AppHandle) -> Result<(), String> {
    if !crate::notices::links_to(&url) {
        return Err(format!("{url} isn't a link of the licenses"));
    }
    app.opener().open_url(url, None::<&str>).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn open_privacy_settings(pane: Pane, app: AppHandle) -> Result<(), String> {
    app.opener()
        .open_url(pane.settings_url(), None::<&str>)
        .map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn show_in_folder(path: String, app: AppHandle) -> Result<(), String> {
    if !Path::new(&path).exists() {
        return Err(crate::locale::text("文件已被移动或删除。", "The file was moved or deleted.", "ファイルが移動または削除されました。", "檔案已被移動或刪除。", "檔案已被移動或刪除。").into());
    }
    app.opener().reveal_item_in_dir(path).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn exclude_from_index(
    paths: Vec<String>,
    app: AppHandle,
    index: State<'_, Index>,
    previews: State<'_, PreviewServer>,
) -> Result<(), String> {
    index.exclude_many(&to_paths(paths))?;
    let left = previews.forget_all();
    withdraw_playing(&app);
    if !left.is_empty() {
        eprintln!("SeekGrain: {} saved previews couldn't be removed: {}", left.len(), left.join("; "));
        return Err(format!("it was excluded, but {} saved previews couldn't be deleted", left.len()));
    }
    Ok(())
}

#[tauri::command(async)]
pub fn stop_excluding(paths: Vec<String>, index: State<'_, Index>) -> Result<(), String> {
    index.stop_excluding_many(&to_paths(paths))
}

#[tauri::command(async)]
pub fn count_with_data(paths: Vec<String>, index: State<'_, Index>) -> usize {
    index.count_with_data(&to_paths(paths))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Listed {
    #[serde(flatten)]
    pub entry: browse::Entry,
    pub missing: bool,
    pub slot: usize,
}

async fn listed(items: Vec<PathBuf>, index: &Index) -> Result<Vec<Listed>, String> {
    let described = tauri::async_runtime::spawn_blocking(move || {
        let mut described: Vec<Listed> = browse::map_in_parallel(&items, |slot, path| {
            let (entry, missing) = browse::describe(path);
            Listed { entry, missing, slot }
        });
        described.sort_by_cached_key(|item| (browse::listing_order(&item.entry), item.entry.path.clone()));
        described
    })
    .await
    .map_err(|e| e.to_string())?;
    let asked: Vec<(&Path, Option<bool>)> = described
        .iter()
        .map(|item| (Path::new(&item.entry.path), Some(item.entry.kind == browse::Kind::File)))
        .collect();
    let states = index.states_of(&asked);
    Ok(described
        .into_iter()
        .zip(states)
        .map(|(mut item, state)| {
            item.entry.index = state.status;
            item.entry.queued = state.queued;
            item.entry.excluded_here = state.excluded_here;
            item.entry.removable = state.removable;
            item
        })
        .collect())
}

#[derive(Serialize)]
pub struct Lists {
    version: u64,
    indexed: ListedColumns,
    excluded: ListedColumns,
}

#[derive(Serialize)]
pub struct ListedColumns {
    #[serde(flatten)]
    entries: shown_listing::Columns,
    missing: String,
    slots: Vec<usize>,
}

impl ListedColumns {
    fn of(items: &[Listed]) -> Self {
        Self {
            entries: shown_listing::columns_of(&items.iter().map(|item| &item.entry).collect::<Vec<_>>()),
            missing: items.iter().map(|item| if item.missing { '1' } else { '0' }).collect(),
            slots: items.iter().map(|item| item.slot).collect(),
        }
    }
}

#[tauri::command]
pub async fn index_lists(index: State<'_, Index>) -> Result<Lists, String> {
    let version = index.lists_version();
    let indexed = listed(index.indexed_roots_of_now().to_vec(), &index).await?;
    let excluded = listed(index.excluded_paths(), &index).await?;
    Ok(Lists {
        version,
        indexed: ListedColumns::of(&indexed),
        excluded: ListedColumns::of(&excluded),
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListStates {
    version: u64,
    stale: bool,
    states: Option<Vec<(IndexStatus, bool, bool)>>,
}

fn list_states_of(version: u64, states: bool, index: &Index) -> ListStates {
    let now = index.lists_version();
    let stale = now != version;
    let read = (!stale && states).then(|| {
        index
            .indexed_states()
            .into_iter()
            .map(|s| (s.status, s.queued, s.removable))
            .collect()
    });
    let stale = stale || index.lists_version() != now;
    ListStates {
        version: now,
        stale,
        states: read.filter(|_| !stale),
    }
}

#[tauri::command(async)]
pub fn stop_indexing(index: State<'_, Index>) -> Result<(), String> {
    index.stop_indexing()
}

fn to_paths(paths: Vec<String>) -> Vec<PathBuf> {
    paths.into_iter().map(PathBuf::from).collect()
}


/// SeekGrain: what the app does about privacy, for the settings' "Privacy and data" section.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PrivacyStatus {
    data_dir: String,
    reader_indexing: Option<Result<String, String>>,
    reader_previews: Option<Result<String, String>>,
    model_download_approved: bool,
    updates: bool,
    model_sources: Vec<String>,
    model_loaded: bool,
    ocr_loaded: bool,
    release_after_minutes: u64,
}

#[tauri::command(async)]
pub fn privacy_status(app: AppHandle, settings: State<'_, SettingsStore>, index: State<'_, Index>) -> PrivacyStatus {
    let (model_loaded, ocr_loaded) = index.resources();
    PrivacyStatus {
        model_loaded,
        ocr_loaded,
        release_after_minutes: crate::IDLE_RELEASE.as_secs() / 60,
        data_dir: data_dir(&app).map(|dir| dir.display().to_string()).unwrap_or_default(),
        reader_indexing: crate::reader::indexing().lock_down_state(),
        reader_previews: crate::reader::previews().lock_down_state(),
        model_download_approved: settings.get().model_download_approved,
        updates: crate::update::available(),
        model_sources: vec![
            crate::embed::model::PACKED_SOURCE.to_owned(),
            crate::embed::model::OCR_PACKED_SOURCE.to_owned(),
            crate::embed::model::SOURCE.to_owned(),
        ],
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Failed {
    path: String,
    reason: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Failures {
    files: Vec<Failed>,
    count: u64,
}

/// SeekGrain: files that couldn't be read or embedded, with why (the first `most`, and how many in all).
#[tauri::command(async)]
pub fn index_failures(index: State<'_, Index>, most: Option<usize>) -> Result<Failures, String> {
    let (files, count) = index.failures(most.unwrap_or(200).min(2000))?;
    Ok(Failures {
        files: files
            .into_iter()
            .map(|(path, reason)| Failed {
                path: path.display().to_string(),
                reason,
            })
            .collect(),
        count,
    })
}

/// SeekGrain: why this one file couldn't be read or embedded, if it couldn't.
#[tauri::command(async)]
pub fn file_failure(index: State<'_, Index>, path: String) -> Option<String> {
    index.failure(Path::new(&path))
}

fn data_dir(app: &AppHandle) -> Option<PathBuf> {
    startup::data_dir(&app.config().identifier)
}

/// What "Clear all index data" removed and what it couldn't.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Cleared {
    left: Vec<String>,
}

/// SeekGrain: remove everything the app derived from files: the index (files, passages, OCR text, words,
/// names, vectors), previews in memory and on disk, and logs. Settings and exclusions stay; the models stay
/// (they hold nothing of the user's). The user's own files are never touched.
#[tauri::command(async)]
pub fn clear_index_data(app: AppHandle, index: State<'_, Index>, previews: State<'_, PreviewServer>) -> Result<Cleared, String> {
    index.clear_all_data()?;
    let mut left = previews.forget_all();
    withdraw_playing(&app);
    if let Some(dir) = data_dir(&app) {
        for folder in ["estimate", "previews"] {
            let path = dir.join(folder);
            if path.exists()
                && let Err(e) = std::fs::remove_dir_all(&path)
            {
                left.push(format!("{}: {e}", path.display()));
            }
        }
        // Logs can name files. The model server's log is open while it runs: empty what can't be removed.
        for entry in std::fs::read_dir(dir.join("logs")).into_iter().flatten().flatten() {
            let path = entry.path();
            if std::fs::remove_file(&path).is_err() && std::fs::write(&path, b"").is_err() {
                left.push(path.display().to_string());
            }
        }
    }
    if let Ok(cache) = app.path().app_cache_dir() {
        let previews = cache.join("previews");
        if previews.exists()
            && let Err(e) = std::fs::remove_dir_all(&previews)
        {
            left.push(format!("{}: {e}", previews.display()));
        }
    }
    Ok(Cleared { left })
}

#[tauri::command(async)]
pub fn get_settings(app: AppHandle, settings: State<'_, SettingsStore>) -> Settings {
    startup::current(&app, &settings)
}

#[tauri::command]
pub fn get_indexed_types(index: State<'_, Index>) -> Vec<Category> {
    index.indexed_types().to_vec()
}

#[tauri::command(async)]
pub fn set_indexed_types(types: Vec<Category>, index: State<'_, Index>) -> Result<Vec<Category>, String> {
    let chosen = Categories::of(&types);
    let before = index.indexed_types();
    if chosen == before {
        return Ok(chosen.to_vec());
    }
    let empty = index.is_empty();
    index.set_indexed_types(chosen)?;
    if !empty && !before.includes(chosen) {
        index.check_for_added_types();
    }
    Ok(chosen.to_vec())
}

#[tauri::command(async)]
pub fn count_indexed_of_type(kind: Category, index: State<'_, Index>) -> Result<u64, String> {
    index.count_of_type(kind)
}

#[derive(Serialize)]
pub struct FolderFiles {
    total: u64,
    counts: Vec<u64>,
}

#[tauri::command(async)]
pub fn folder_file_counts(
    folder: String,
    paths: Vec<String>,
    index: State<'_, Index>,
    access: State<'_, FolderAccess>,
    counter: State<'_, FolderCounts>,
) -> Option<FolderFiles> {
    let folder = PathBuf::from(folder);
    // SeekGrain: counting crawls everything below the folder. Never do that for a whole drive or the whole
    // user folder just because it is on screen; counts there would mean walking the entire disk.
    let home = dirs::home_dir();
    if folder.parent().is_none() || home.as_deref() == Some(folder.as_path()) {
        return None;
    }
    let by_folder = counter.by_folder(&folder, &access.folders())?;
    let types = index.indexed_types();
    let all_excluded = index.is_excluded(&folder);
    let counts: Vec<u64> = paths
        .iter()
        .map(|path| {
            let path = Path::new(path);
            let whole = all_excluded || index.is_excluded(path);
            folder_counts::files_under(&by_folder, path, types, |dir| !whole && index.is_excluded(dir))
        })
        .collect();
    let loose = match by_folder.binary_search_by(|(dir, _)| dir.as_path().cmp(&folder)) {
        Ok(at) => folder_counts::files_in(&by_folder[at].1, types),
        Err(_) => 0,
    };
    Some(FolderFiles {
        total: loose + counts.iter().sum::<u64>(),
        counts,
    })
}

#[tauri::command(async)]
pub fn window_buttons_middle(window: tauri::WebviewWindow) -> Option<f64> {
    main_window::buttons_middle(&window)
}

#[tauri::command(async)]
pub fn count_indexed_in(path: String, index: State<'_, Index>) -> Result<u64, String> {
    index.count_indexed_in(Path::new(&path))
}

#[tauri::command]
pub fn model_status(index: State<'_, Index>) -> ModelStatus {
    index.model_status()
}

#[tauri::command]
pub fn retry_model_setup(index: State<'_, Index>) {
    index.retry_model_setup();
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EmbeddingGpu {
    name: String,
    shared: bool,
    check: Option<String>,
}

#[tauri::command(async)]
pub fn embedding_gpu(index: State<'_, Index>) -> Option<EmbeddingGpu> {
    let check = index.gpu_check();
    if let Some(name) = index.gpu() {
        return Some(EmbeddingGpu { name, shared: false, check });
    }
    index.shared_gpu().map(|name| EmbeddingGpu { name, shared: true, check })
}

#[tauri::command(async)]
pub fn set_gpu_acceleration(
    enabled: bool,
    settings: State<'_, SettingsStore>,
    index: State<'_, Index>,
) -> Result<(), String> {
    apply_setting(
        &settings,
        |s| s.gpu_acceleration = enabled,
        |s| index.set_device(s.device()),
    )
}

#[tauri::command]
pub fn set_always_full_speed(
    enabled: bool,
    settings: State<'_, SettingsStore>,
    index: State<'_, Index>,
) -> Result<(), String> {
    settings
        .update(|s| s.always_full_speed = enabled)
        .map_err(|e| crate::locale::message!("无法保存设置。{e}", "Could not save settings. {e}", "設定を保存できませんでした。{e}", "無法儲存設定。{e}", "無法儲存設定。{e}"))?;
    index.set_always_full_speed(enabled);
    Ok(())
}

#[tauri::command(async)]
pub fn set_index_hours(
    hours: Option<crate::hours::Hours>,
    settings: State<'_, SettingsStore>,
    index: State<'_, Index>,
) -> Result<Option<crate::hours::Hours>, String> {
    let hours = hours.map(|hours| crate::hours::Hours::checked(hours.start, hours.end)).transpose()?;
    settings
        .update(|s| s.index_hours = hours)
        .map_err(|e| crate::locale::message!("无法保存设置。{e}", "Could not save settings. {e}", "設定を保存できませんでした。{e}", "無法儲存設定。{e}", "無法儲存設定。{e}"))?;
    index.set_index_hours(hours);
    Ok(hours)
}

#[tauri::command]
pub fn get_language(app: AppHandle) -> (crate::locale::Language, &'static str) {
    // Configured WebViews can request their language before setup has registered settings.
    // Use the same read-only settings reader as startup errors until the live store is ready.
    let preference = app.try_state::<SettingsStore>().map(|settings| settings.get().language)
        .unwrap_or_else(|| crate::startup::data_dir(&app.config().identifier)
            .as_deref().map(crate::settings::language_before_start).unwrap_or_default());
    (preference, preference.tag())
}

#[tauri::command]
pub fn set_language(app: AppHandle, settings: State<'_, SettingsStore>, language: crate::locale::Language) -> Result<(), String> {
    use tauri::Emitter;
    settings.update(|s| s.language = language).map_err(|e| crate::locale::message!(
        "无法保存语言设置。{e}", "Could not save the language preference. {e}", "言語設定を保存できませんでした。{e}", "無法儲存語言設定。{e}", "無法儲存語言設定。{e}"
    ))?;
    crate::locale::activate(language);
    crate::tray::refresh_language(&app);
    app.emit("language-changed", (language, language.tag())).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn set_tray_click(click: crate::settings::TrayClick, settings: State<'_, SettingsStore>) -> Result<(), String> {
    settings.update(|s| s.tray_click = click).map(|_| ()).map_err(|e| crate::locale::message!("无法保存设置。{e}", "Could not save settings. {e}", "設定を保存できませんでした。{e}", "無法儲存設定。{e}", "無法儲存設定。{e}"))
}

#[tauri::command(async)]
pub fn set_start_at_sign_in(enabled: bool, app: AppHandle, settings: State<'_, SettingsStore>) -> Result<(), String> {
    startup::set(&app, &settings, enabled)
}

#[tauri::command]
pub fn update_status(updates: State<'_, crate::update::Updates>) -> crate::update::Status {
    updates.status()
}

#[tauri::command]
pub fn check_for_updates(app: AppHandle) {
    crate::update::check_soon(&app);
}

#[tauri::command]
pub async fn install_update(app: AppHandle) -> Result<(), String> {
    crate::update::install(&app).await
}

#[tauri::command]
pub fn set_check_for_updates(enabled: bool, settings: State<'_, SettingsStore>) -> Result<(), String> {
    settings
        .update(|s| s.check_for_updates = enabled)
        .map(|_| ())
        .map_err(|e| crate::locale::message!("无法保存设置。{e}", "Could not save settings. {e}", "設定を保存できませんでした。{e}", "無法儲存設定。{e}", "無法儲存設定。{e}"))
}

fn apply_setting(
    settings: &SettingsStore,
    change: impl Fn(&mut Settings),
    apply: impl Fn(Settings) -> Result<(), String>,
) -> Result<(), String> {
    let before = settings.get();
    let mut after = before.clone();
    change(&mut after);
    apply(after)?;
    if let Err(e) = settings.update(change) {
        let _ = apply(before);
        return Err(crate::locale::message!("无法保存设置。{e}", "Could not save settings. {e}", "設定を保存できませんでした。{e}", "無法儲存設定。{e}", "無法儲存設定。{e}"));
    }
    Ok(())
}

#[tauri::command]
pub fn get_search_hotkey(hotkey: State<'_, Hotkey>) -> hotkey::Status {
    hotkey.status()
}

#[tauri::command(async)]
pub fn set_search_hotkey(
    app: AppHandle,
    shortcut: Option<String>,
    settings: State<'_, SettingsStore>,
    hotkey: State<'_, Hotkey>,
) -> Result<hotkey::Status, hotkey::Error> {
    hotkey.change(&app, shortcut.as_deref(), |chosen| {
        settings.update(|s| s.search_hotkey = chosen).map(drop).map_err(|e| e.to_string())
    })?;
    Ok(hotkey.status())
}

#[tauri::command(async)]
pub fn begin_hotkey_recording(app: AppHandle, hotkey: State<'_, Hotkey>) {
    hotkey.pause(&app);
}

#[tauri::command(async)]
pub fn end_hotkey_recording(app: AppHandle, hotkey: State<'_, Hotkey>) {
    hotkey.resume(&app);
}

#[tauri::command]
pub fn hotkey_keys_released(hotkey: State<'_, Hotkey>) {
    hotkey.settle();
}

#[tauri::command]
pub fn page_painted(window: tauri::WebviewWindow, background: Option<[u8; 3]>) {
    if window.label() == "main" {
        if let Some([r, g, b]) = background {
            let _ = window.set_background_color(Some(tauri::window::Color(r, g, b, 255)));
        }
        crate::main_window::show_at_start(&window);
    }
}

#[tauri::command]
pub fn reveal_main(app: AppHandle) {
    crate::main_window::reveal(&app);
}

#[tauri::command]
pub fn report_page_error(window: tauri::WebviewWindow, message: String) {
    eprintln!("SeekGrain: the page of the {} window failed: {message}", window.label());
}

#[tauri::command]
pub fn hide_widget(app: AppHandle) {
    crate::widget::hide(&app);
}

#[tauri::command(async)]
pub fn prepare_example(path: String, window: tauri::WebviewWindow, index: State<'_, Index>) -> Result<(), String> {
    if let Some(why) = crate::privacy::sensitive_reason(Path::new(&path)) {
        return Err(crate::locale::message!("寻微不读取这个文件：{why}。", "SeekGrain will not read this file: {why}.", "このファイルは読み取りません：{why}。", "尋微不讀取這個檔案：{why}。", "尋微不讀取這個檔案：{why}。"));
    }
    index.prepare_example(window.label(), Path::new(&path))
}

#[tauri::command]
pub fn example_progress(paths: Vec<String>, index: State<'_, Index>) -> Vec<Option<crate::examples::Progress>> {
    index.example_progress(&paths.into_iter().map(PathBuf::from).collect::<Vec<_>>())
}

#[tauri::command]
pub fn folders_among(paths: Vec<String>) -> Vec<bool> {
    paths.iter().map(|path| Path::new(path).is_dir()).collect()
}

#[tauri::command]
pub fn set_picking(app: AppHandle, window: tauri::WebviewWindow, picking: bool) {
    if window.label() == crate::widget::LABEL {
        crate::widget::set_picking(&app, picking);
    }
}

#[tauri::command]
pub fn open_main(app: AppHandle, screen: String) {
    crate::widget::hide(&app);
    crate::main_window::open_from_widget(&app, screen);
}

#[tauri::command]
pub fn set_widget_boxes(window: tauri::WebviewWindow, boxes: Vec<[f64; 4]>) {
    if window.label() == crate::widget::LABEL {
        crate::widget::set_visible_boxes(&window, boxes);
    }
}

#[tauri::command]
pub fn widget_fills_screen() -> bool {
    crate::widget::fills_screen()
}

#[tauri::command]
pub fn show_main(app: AppHandle) {
    crate::main_window::page_is_ready(&app);
}

#[tauri::command(async)]
pub fn show_folder_previews(
    generation: u64,
    folder: Option<FolderPreviews>,
    previews: State<'_, PreviewServer>,
    shown: State<'_, ShownListing>,
) {
    let folder = folder.and_then(
        |FolderPreviews {
             shape,
             order,
             width,
             height,
         }| Some((shown.previews(shape, order.as_deref())?, width, height)),
    );
    previews.show_folder(generation, folder);
}

#[tauri::command(async)]
pub fn show_preview_window(generation: u64, start: usize, end: usize, warm: bool, previews: State<'_, PreviewServer>) {
    previews.show_window(generation, start, end, warm);
}
