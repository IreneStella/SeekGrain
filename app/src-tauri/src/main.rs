#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod browse;
#[cfg(target_os = "macos")]
mod cgimage;
mod charset;
mod clipboard;
mod cloud;
mod clues;
mod code_scope;
mod commands;
mod crawl;
mod document_preview;
mod editor;
mod embed;
mod epub_read;
#[allow(dead_code)]
mod estimate;
mod examples;
mod folder_access;
mod folder_counts;
mod folder_identity;
mod hours;
#[cfg(target_os = "linux")]
mod gnome_keys;
mod highlight;
mod hotkey;
mod index;
mod indexer;
mod instance;
#[cfg(windows)]
mod terms;
mod iwork_read;
mod main_window;
mod matches;
mod media;
mod moments;
mod notices;
mod page_scale;
mod power;
mod preview_queue;
mod access;
mod privacy;
mod progress;
mod reader;
mod reclaim;
mod relevance;
mod rules;
mod settings;
mod locale;
mod shown_folder;
mod shown_listing;
mod sound_words;
mod startup;
#[cfg(windows)]
mod portable_startup;
mod store;
mod surface;
mod survey;
mod system_menu;
mod thumbnail;
#[cfg(windows)]
mod toast;
mod tray;
mod unindexable;
mod update;
mod vectors;
mod watch;
#[cfg(target_os = "linux")]
mod wayland;
mod widget;
mod words;
#[cfg(any(target_os = "linux", test))]
mod xdg;

use seekgrain_ocr as ocr;

use tauri::{
    Manager, WindowEvent,
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};

fn add_tray_icon(app: &tauri::App, search_key: Option<&str>) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "打开寻微", true, None::<&str>)?;
    let search = MenuItem::with_id(app, "search", hotkey::tray_text(search_key), true, None::<&str>)?;
    app.manage(hotkey::TrayItem(search.clone()));
    let quit = MenuItem::with_id(app, "quit", "退出寻微", true, None::<&str>)?;
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    let menu = {
        let status = MenuItem::with_id(app, "status", "没有在索引", false, None::<&str>)?;
        let pause = MenuItem::with_id(app, "pause", "暂停索引", false, None::<&str>)?;
        let line = tauri::menu::PredefinedMenuItem::separator(app)?;
        let menu = Menu::with_items(app, &[&status, &pause, &line, &open, &search, &quit])?;
        app.manage(tray::Items { status, pause, open, quit });
        menu
    };
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    let menu = {
        let status = MenuItem::with_id(app, "status", "Not indexing", false, None::<&str>)?;
        let pause = MenuItem::with_id(app, "pause", "Pause Indexing", false, None::<&str>)?;
        let line = tauri::menu::PredefinedMenuItem::separator(app)?;
        let menu = Menu::with_items(app, &[&status, &pause, &line, &open, &search, &quit])?;
        app.manage(surface::menu_bar::Items { status, pause });
        menu
    };
    let tray = TrayIconBuilder::with_id("seekgrain");
    let mut tray = tray
        .tooltip("寻微")
        .menu(&menu)
        .show_menu_on_left_click(cfg!(target_os = "macos"))
        .on_menu_event(|app, event| match event.id.as_ref() {
            "pause" => {
                let index = app.state::<index::Index>();
                let paused = index.progress().is_some_and(|progress| progress.paused);
                if let Err(e) = index.set_paused(!paused) {
                    eprintln!("SeekGrain: {e}");
                }
            }
            "open" => main_window::show(app),
            "search" => widget::show(app),
            update::MENU_ID => update::open_dialog(app),
            "quit" => {
                app.state::<index::Index>().shut_down();
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if !cfg!(target_os = "macos")
                && let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = event
            {
                let app = tray.app_handle();
                let search = app
                    .try_state::<settings::SettingsStore>()
                    .is_some_and(|settings| settings.get().tray_click == settings::TrayClick::Search);
                if search { widget::show(app) } else { main_window::show(app) }
            }
        });
    #[cfg(target_os = "macos")]
    let template = menu_bar_icon();
    #[cfg(not(target_os = "macos"))]
    let template: Option<tauri::image::Image<'static>> = None;
    if let Some(icon) = template {
        tray = tray.icon(icon).icon_as_template(true);
    } else if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    app.state::<update::Updates>().attach_menu(menu);
    Ok(())
}

#[cfg(target_os = "macos")]
fn menu_bar_icon() -> Option<tauri::image::Image<'static>> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(
        include_bytes!("../icons/tray-template.png").as_slice(),
    ));
    decoder.set_transformations(png::Transformations::EXPAND);
    let mut reader = decoder.read_info().ok()?;
    let mut pixels = vec![0; reader.output_buffer_size()?];
    let frame = reader.next_frame(&mut pixels).ok()?;
    if frame.color_type != png::ColorType::Rgba || frame.bit_depth != png::BitDepth::Eight {
        return None;
    }
    pixels.truncate(frame.buffer_size());
    Some(tauri::image::Image::new_owned(pixels, frame.width, frame.height))
}

fn main() {
    #[cfg(windows)]
    if !terms::before_start() {
        return;
    }
    if reader::run_if_asked() {
        return;
    }
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    if embed::watchdog::run_if_asked() {
        return;
    }
    let mut context = tauri::generate_context!();
    #[cfg(target_os = "linux")]
    xdg::set_up_gstreamer(&context.config().identifier);
    let data_dir = startup::data_dir(&context.config().identifier);
    if startup::is_portable()
        && let Some(dir) = &data_dir
    {
        context.config_mut().app.app_directories_override =
            Some(tauri::utils::config::AppDirectoriesOverride::Root(dir.clone()));
    }
    let startup_error_dir = data_dir.clone();
    let claim = match data_dir.as_deref() {
        None => Some(instance::Claim::default()),
        Some(dir) => match instance::claim(dir) {
            instance::Launch::First(claim) => Some(claim),
            #[cfg(target_os = "macos")]
            instance::Launch::Later => {
                instance::hand_over(dir, &startup::arguments());
                return;
            }
            #[cfg(not(target_os = "macos"))]
            instance::Launch::Later => None,
        },
    };
    if claim.is_some()
        && let Some(dir) = data_dir.as_deref()
        && let Err(e) = store::check_readable(dir)
    {
        eprintln!("SeekGrain: couldn't open the index in {}: {e}", dir.display());
        locale::activate(settings::language_before_start(dir));
        tell_and_quit(&cannot_open_text(&e, dir));
    }
    main_window::keep_hidden_at_start(startup::starts_without_window());
    let previews = thumbnail::PreviewServer::start();
    if claim.is_some() {
        reader::start();
    }
    // Tauri constructs the configured windows before its setup callback. Finish
    // the exclusive switch first so even an early widget cannot query old state.
    let prepared = if let (Some(lock), Some(dir)) = (&claim, data_dir.as_deref()) {
        let settings = settings::SettingsStore::open(dir);
        locale::activate(settings.get().language);
        if !lock.exclusive() {
            tell_and_quit(&cannot_open_text(&std::io::Error::other("Cannot lock index").into(), dir));
        }
        let executable = std::env::current_exe().ok();
        let resources = executable.as_deref().and_then(std::path::Path::parent);
        let library = embed::profiles::startup(dir, resources, settings.get().device())
            .unwrap_or_else(|error| tell_and_quit(&cannot_open_text(&std::io::Error::other(error).into(), dir)));
        Some((settings, library))
    } else {
        None
    };
    let kept_previews = previews.clone();
    let managed_previews = previews.clone();

    let autostart = tauri_plugin_autostart::Builder::new().args([startup::BACKGROUND_ARG]);
    let autostart = if startup::is_portable() {
        autostart.app_name(startup::PORTABLE_NAME)
    } else {
        autostart
    };
    let builder = tauri::Builder::default();
    #[cfg(not(target_os = "macos"))]
    let builder = builder.plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
        startup::another_launch(app, &args)
    }));
    builder
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    if event.state() == tauri_plugin_global_shortcut::ShortcutState::Pressed {
                        hotkey::pressed(app, Some(shortcut), widget::toggle);
                    }
                })
                .build(),
        )
        .plugin(autostart.build())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .on_window_event(|window, event| match (window.label(), event) {
            (widget::LABEL, WindowEvent::CloseRequested { api, .. }) => {
                api.prevent_close();
                widget::hide(window.app_handle());
            }
            (widget::LABEL, WindowEvent::Focused(false)) => widget::lost_focus(window.app_handle()),
            (widget::LABEL, WindowEvent::Focused(true)) => widget::got_focus(),
            (_, WindowEvent::CloseRequested { api, .. }) => {
                api.prevent_close();
                main_window::closed(window);
            }
            _ => {}
        })
        .setup(move |app| {
            #[cfg(target_os = "macos")]
            startup::stay_out_of_relaunch_at_login();
            #[cfg(target_os = "linux")]
            page_scale::watch();
            main_window::fit_to_page_scale(app);
            let Some(claim) = claim else {
                std::process::exit(0);
            };
            let dir = data_dir.ok_or_else(|| {
                locale::activate(locale::Language::System);
                locale::text("找不到寻微的数据文件夹。", "Data folder unavailable.", "データフォルダーが見つかりません。", "找不到尋微的資料夾。", "找不到尋微的資料夾。")
            })?;
            if update::just_updated(&dir) {
                main_window::keep_hidden_at_start(false);
            }
            let previews_dir = match startup::chosen_data_dir() {
                Some(_) => dir.join("previews"),
                None => app.path().app_cache_dir()?.join("previews"),
            };
            kept_previews.keep_on_disk_in(previews_dir);
            let (settings, library) = prepared.ok_or("Model library unavailable")?;
            let embedder = library.pipeline(&library.active, settings.get().device(), true);
            app.manage(embed::profiles::ManagerState::new(library));
            embedder.warm_up();
            let index = match index::Index::open_held(&dir, embedder, false, settings.get().indexed_before(), settings.get().index_hours) {
                Ok(index) => index,
                Err(e) => {
                    eprintln!("SeekGrain: couldn't open the index in {}: {e}", dir.display());
                    // (What check_readable can't see, e.g. a failed migration.) The windows of the config are
                    // already made: asked to close first; that may only happen once the message is gone.
                    for window in app.webview_windows().values() {
                        let _ = window.destroy();
                    }
                    tell_and_quit(&cannot_open_text(&e, &dir));
                }
            };
            index.set_always_full_speed(settings.get().always_full_speed);
            index.index_breadth_first();
            let access = folder_access::FolderAccess::open(&dir, app.path().home_dir().ok().as_deref());
            access.indexing(index.indexed_roots().iter().map(std::path::PathBuf::as_path));
            app.manage(access);
            index.set_index_hours(settings.get().index_hours);
            index.check_for_changes();
            index.start_watching();
            app.manage(index);
            release_when_idle(app.handle().clone());
            follow_the_clock(app.handle().clone());
            app.manage(media::Playing::default());
            app.manage(shown_folder::ShownFolder::default());
            app.manage(shown_listing::ShownListing::default());
            app.manage(folder_counts::FolderCounts::default());
            surface::start(app.handle().clone(), dir.clone());
            startup::at_start(app.handle(), &settings);
            let search_key = hotkey::Hotkey::new(app.handle(), settings.get().search_hotkey.as_deref());
            app.manage(settings);
            app.manage(update::Updates::open(app.handle(), &dir));
            add_tray_icon(app, search_key.name().as_deref())?;
            app.manage(search_key);
            tray::refresh_language(app.handle());
            if startup::wants_search(&startup::arguments()) {
                widget::show_soon(app.handle());
            }
            main_window::set_up_dock(app);
            main_window::watch_full_screen(app);
            widget::float_over_everything(app.handle());
            system_menu::install(app.handle());
            main_window::show_if_the_page_does_not(app);
            update::start(app.handle());
            app.resources_table().add(claim.ready(app.handle(), &dir));
            Ok(())
        })
        .manage(managed_previews)
        .register_asynchronous_uri_scheme_protocol("thumb", move |ctx, request, responder| {
            previews.handle(ctx.webview_label(), request, responder)
        })
        .register_asynchronous_uri_scheme_protocol("media", |ctx, request, responder| {
            let app = ctx.app_handle().clone();
            std::thread::spawn(move || {
                let response = match app.try_state::<media::Playing>() {
                    Some(playing) => playing.respond(&request),
                    None => tauri::http::Response::builder().status(404).body(Vec::new()).unwrap_or_default(),
                };
                responder.respond(response);
            });
        })
        .on_webview_event(|webview, event| {
            if let tauri::WebviewEvent::DragDrop(tauri::DragDropEvent::Drop { paths, .. }) = event
                && let Some(index) = webview.try_state::<index::Index>()
            {
                index.offer_drop(webview.label(), paths.clone());
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::home_dir,
            commands::list_dir,
            commands::refresh_folder,
            commands::watch_shown_folder,
            commands::show_folder_previews,
            commands::show_preview_window,
            commands::index_view,
            commands::search,
            commands::search_more,
            commands::match_details,
            commands::refine_moment,
            commands::stop_refining,
            commands::paging,
            commands::allow_playing,
            commands::stop_playing,
            commands::accept_drop,
            commands::keep_attachments,
            commands::retry_storage,
            commands::set_indexing_paused,
            commands::set_indexing_turbo,
            commands::get_indexed_types,
            commands::set_indexed_types,
            commands::count_indexed_of_type,
            commands::count_indexed_in,
            commands::folder_file_counts,
            commands::window_buttons_middle,
            commands::add_to_index,
            commands::add_folders,
            commands::exclude_within,
            commands::remove_from_index,
            commands::exclude_from_index,
            commands::stop_excluding,
            commands::count_with_data,
            commands::index_lists,
            commands::stop_indexing,
            commands::open_file,
            commands::copy_files,
            commands::open_project_page,
            commands::notices,
            commands::open_notice_link,
            commands::show_in_folder,
            commands::open_privacy_settings,
            commands::get_settings,
            commands::get_search_hotkey,
            commands::set_search_hotkey,
            commands::begin_hotkey_recording,
            commands::end_hotkey_recording,
            commands::hotkey_keys_released,
            commands::embedding_gpu,
            embed::profiles::model_library,
            embed::profiles::complete_models,
            embed::profiles::import_models,
            embed::profiles::probe_models,
            embed::profiles::apply_models,
            commands::model_status,
            commands::retry_model_setup,
            commands::set_gpu_acceleration,
            commands::open_code,
            commands::code_file,
            commands::also_in,
            commands::code_projects,
            commands::code_peek,
            commands::text_peek,
            commands::pick_query_files,
            commands::set_always_full_speed,
            commands::set_index_hours,
            commands::set_tray_click,
            commands::get_language,
            commands::set_language,
            commands::open_file_at,
            commands::set_start_at_sign_in,
            commands::page_painted,
            commands::reveal_main,
            commands::hide_widget,
            commands::report_page_error,
            commands::set_picking,
            commands::folders_among,
            commands::prepare_example,
            commands::example_progress,
            commands::open_main,
            commands::show_main,
            commands::set_widget_boxes,
            commands::widget_fills_screen,
            commands::update_status,
            commands::check_for_updates,
            commands::install_update,
            commands::set_check_for_updates,
            commands::privacy_status,
            commands::index_failures,
            commands::file_failure,
            embed::profiles::model_transfer,
            embed::profiles::cancel_model_transfer,
            commands::clear_index_data,
        ])
        .build(context)
        .unwrap_or_else(|error| {
            locale::activate(startup_error_dir.as_deref().map(settings::language_before_start).unwrap_or_default());
            tell_and_quit(&locale::message!("寻微无法启动。\n\n原因：{error}", "SeekGrain could not start.\n\nReason: {error}", "SeekGrain を起動できません。\n\n理由：{error}", "尋微無法啟動。\n\n原因：{error}", "尋微無法啟動。\n\n原因：{error}"))
        })
        .run(|app, event| match event {
            #[cfg(target_os = "macos")]
            tauri::RunEvent::Reopen { .. } => main_window::show(app),
            tauri::RunEvent::Exit => {
                if let Some(index) = app.try_state::<index::Index>() {
                    index.shut_down();
                }
            }
            _ => {}
        });
}

fn cannot_open_text(error: &store::Error, dir: &std::path::Path) -> String {
    match error.newer_version() {
        Some(_) => locale::message!(
            "这份索引由更新版本的寻微创建，当前版本无法读取。

为保护索引数据，寻微没有修改或降级它。请改用创建它的寻微版本（或更新的版本）打开。

数据文件夹：{}",
            "A newer version of SeekGrain created this index. Its data is intact. Open it with that version or a newer one.\n\nData folder: {}",
            "この索引は新しいバージョンで作成されています。データは保持されています。作成時と同じか、それより新しいバージョンで開いてください。\n\nデータフォルダー：{}", "這份索引由更新版本的尋微建立，當前版本無法讀取。

為保護索引資料，尋微沒有修改或降級它。請改用建立它的尋微版本（或更新的版本）開啟。

資料夾：{}", "這份索引由更新版本的尋微建立，當前版本無法讀取。

為保護索引資料，尋微沒有修改或降級它。請改用建立它的尋微版本（或更新的版本）開啟。

資料夾：{}",
            dir.display()
        ),
        None => locale::message!(
            "寻微无法打开索引，因此没有启动。

原因：{error}

数据文件夹：{}
寻微没有删除或修改其中的文件。",
            "SeekGrain could not open the index.\n\nReason: {error}\n\nData folder: {}\nYour files have been kept intact.",
            "索引を開けないため、SeekGrain を起動できません。\n\n理由：{error}\n\nデータフォルダー：{}\nファイルは変更されていません。", "尋微無法開啟索引，因此沒有啟動。

原因：{error}

資料夾：{}
尋微沒有刪除或修改其中的檔案。", "尋微無法開啟索引，因此沒有啟動。

原因：{error}

資料夾：{}
尋微沒有刪除或修改其中的檔案。",
            dir.display()
        ),
    }
}

fn tell_and_quit(text: &str) -> ! {
    #[cfg(windows)]
    {
        use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MB_SETFOREGROUND, MessageBoxExW};
        let text = windows::core::HSTRING::from(text);
        let caption = windows::core::HSTRING::from(locale::text("寻微", "SeekGrain", "SeekGrain", "尋微", "尋微"));
        // SAFETY: both strings live through the call; no owner window.
        let lang_id = match locale::current() {
            locale::Language::Chinese => 0x0804,
            locale::Language::HongKong => 0x0c04,
            locale::Language::Taiwan => 0x0404,
            // The only button is OK in both Japanese and English. Asking for Japanese
            // resources on a host without that pack may return a Chinese button instead.
            _ => 0x0409,
        };
        unsafe { MessageBoxExW(None, &text, &caption, MB_OK | MB_ICONERROR | MB_SETFOREGROUND, lang_id) };
    }
    #[cfg(not(windows))]
    eprintln!("{text}");
    std::process::exit(2);
}

pub(crate) const IDLE_RELEASE: std::time::Duration = std::time::Duration::from_secs(10 * 60);
const IDLE_CHECK: std::time::Duration = std::time::Duration::from_secs(30);

fn follow_the_clock(app: tauri::AppHandle) {
    let started = std::thread::Builder::new().name("seekgrain-index-hours".into()).spawn(move || {
        loop {
            std::thread::sleep(std::time::Duration::from_secs(30));
            app.state::<index::Index>().follow_the_clock(hours::now());
        }
    });
    if let Err(e) = started {
        eprintln!("SeekGrain: couldn't start following the index hours: {e}");
    }
}

fn release_when_idle(app: tauri::AppHandle) {
    let started = std::thread::Builder::new().name("seekgrain-idle-release".into()).spawn(move || {
        loop {
            std::thread::sleep(IDLE_CHECK);
            app.state::<index::Index>().check_storage();
            if app.state::<index::Index>().let_lapsed_attachments_go(std::time::Instant::now()) {
                commands::withdraw_playing(&app);
            }
            let (model, ocr) = app.state::<index::Index>().release_if_idle(IDLE_RELEASE);
            if model || ocr {
                eprintln!(
                    "SeekGrain: unused for {} minutes, so released{}{}",
                    IDLE_RELEASE.as_secs() / 60,
                    if model { " the embedding model" } else { "" },
                    if ocr { " the OCR engine" } else { "" }
                );
            }
        }
    });
    if let Err(e) = started {
        eprintln!("SeekGrain: couldn't start releasing unused models: {e}");
    }
}
