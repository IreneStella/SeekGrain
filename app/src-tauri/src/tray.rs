
use tauri::{AppHandle, Manager, Wry, menu::MenuItem};

use crate::{progress::Progress, surface::lines};

pub const TRAY_ID: &str = "seekgrain";

pub struct Items {
    pub status: MenuItem<Wry>,
    pub pause: MenuItem<Wry>,
    pub open: MenuItem<Wry>,
    pub quit: MenuItem<Wry>,
}

pub fn refresh_language(app: &AppHandle) {
    use crate::locale::text;
    if let Some(items) = app.try_state::<Items>() {
        let _ = items.open.set_text(text("打开寻微", "Open SeekGrain", "SeekGrain を開く", "開啟尋微", "開啟尋微"));
        let _ = items.quit.set_text(text("退出寻微", "Quit SeekGrain", "SeekGrain を終了", "結束尋微", "結束尋微"));
    }
    if let (Some(item), Some(hotkey)) = (app.try_state::<crate::hotkey::TrayItem>(), app.try_state::<crate::hotkey::Hotkey>()) {
        let _ = item.0.set_text(crate::hotkey::tray_text(hotkey.name().as_deref()));
    }
    for (label, title) in [("main", text("寻微", "SeekGrain", "SeekGrain", "尋微", "尋微")), ("widget", text("寻微搜索", "SeekGrain Search", "SeekGrain 検索", "尋微搜尋", "尋微搜尋"))] {
        if let Some(window) = app.get_webview_window(label) { let _ = window.set_title(title); }
    }
    follow(app, &mut None, app.state::<crate::index::Index>().progress().as_ref());
}

/// What the tray shows now: (the state line, the pause item's words, whether it can be used).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    pub line: String,
    pub pause: &'static str,
    pub can_pause: bool,
}

pub fn shown(progress: Option<&Progress>) -> Shown {
    let Some(progress) = progress else {
        return Shown { line: crate::locale::text("没有在索引", "Not indexing", "インデックス作成なし", "沒有在索引", "沒有在索引").into(), pause: crate::locale::text("暂停索引", "Pause indexing", "インデックス作成を一時停止", "暫停索引", "暫停索引"), can_pause: false };
    };
    let said = lines(progress);
    let figures = match said.fraction {
        Some(fraction) => format!(" · {}%", (fraction * 100.0).floor() as u32),
        None if !said.figures.is_empty() => format!(" · {}", said.figures),
        None => String::new(),
    };
    let line = match &progress.held_until {
        Some(start) if !progress.paused => crate::locale::message!("{}：{}（{start} 开始）", "{}: {} (starts at {start})", "{}：{}（{start} に開始）", "{}：{}（{start} 開始）", "{}：{}（{start} 開始）", said.status, said.title),
        _ => crate::locale::message!("{}：{}{figures}", "{}: {}{figures}", "{}：{}{figures}", "{}：{}{figures}", "{}：{}{figures}", said.status, said.title),
    };
    Shown {
        line,
        pause: if progress.paused { crate::locale::text("继续索引", "Resume indexing", "インデックス作成を再開", "繼續索引", "繼續索引") } else { crate::locale::text("暂停索引", "Pause indexing", "インデックス作成を一時停止", "暫停索引", "暫停索引") },
        can_pause: true,
    }
}

/// Brings the tray up to date (looked at with the progress, every half second; set only when it changed).
pub fn follow(app: &AppHandle, last: &mut Option<Shown>, progress: Option<&Progress>) {
    let now = shown(progress);
    if last.as_ref() == Some(&now) {
        return;
    }
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let tip = if progress.is_some() { crate::locale::message!("寻微 · {}", "SeekGrain · {}", "SeekGrain・{}", "尋微 · {}", "尋微 · {}", now.line) } else { crate::locale::text("寻微", "SeekGrain", "SeekGrain", "尋微", "尋微").to_owned() };
        let _ = tray.set_tooltip(Some(tip));
    }
    if let Some(items) = app.try_state::<Items>() {
        let _ = items.status.set_text(&now.line);
        let _ = items.pause.set_text(now.pause);
        let _ = items.pause.set_enabled(now.can_pause);
    }
    *last = Some(now);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn progress() -> Progress {
        Progress {
            generation: 0,
            name: "照片".into(),
            queued: 0,
            counting: false,
            found: 200,
            done: 50,
            total: 200,
            paused: false,
            updating: false,
            refining: false,
            folders: Vec::new(),
            turbo: false,
            held_until: None,
        }
    }

    // Run alone because the application language is process-wide, as it is in production.
    #[test]
    #[ignore = "run in a dedicated test process to exercise all native UI languages"]
    fn localized_windows_surfaces() {
        use crate::locale::{activate, Language};
        for (lang, idle, pause, resume, open) in [
            (Language::Chinese, "没有在索引", "暂停索引", "继续索引", "打开寻微"),
            (Language::HongKong, "沒有在索引", "暫停索引", "繼續索引", "開啟尋微"),
            (Language::Taiwan, "沒有在索引", "暫停索引", "繼續索引", "開啟尋微"),
            (Language::English, "Not indexing", "Pause indexing", "Resume indexing", "Open SeekGrain"),
            (Language::Japanese, "インデックス作成なし", "インデックス作成を一時停止", "インデックス作成を再開", "SeekGrain を開く"),
        ] {
            activate(lang);
            assert_eq!(shown(None).line, idle);
            assert_eq!(shown(None).pause, pause);
            let held = Progress { paused: true, ..progress() };
            assert_eq!(shown(Some(&held)).pause, resume);
            assert!(shown(Some(&held)).line.contains(&held.name));
            for paused in [true, false] {
                let xml = crate::toast::toast_xml(paused, None);
                let doc = roxmltree::Document::parse(&xml).unwrap();
                let actions: Vec<_> = doc.descendants().filter(|e| e.has_tag_name("action")).collect();
                assert_eq!(actions[1].attribute("content"), Some(open));
                assert_eq!(actions[0].attribute("arguments"), Some(if paused { "resume" } else { "pause" }));
                let search = crate::hotkey::tray_text(Some("Ctrl+Alt+K"));
                assert!(search.contains("Ctrl+Alt+K"));
                println!("{} | {} | {} | {} | {} | {}", lang.tag(), idle, pause, resume, search, xml);
            }
        }
    }

    #[test]
    fn lines_for_each_state() {
        assert_eq!(shown(None), Shown { line: "没有在索引".into(), pause: "暂停索引", can_pause: false });
        let going = shown(Some(&progress()));
        assert_eq!(going.line, "正在索引：照片 · 25%");
        assert_eq!((going.pause, going.can_pause), ("暂停索引", true));
        let paused = shown(Some(&Progress { paused: true, ..progress() }));
        assert_eq!((paused.line.as_str(), paused.pause), ("已暂停：照片 · 25%", "继续索引"));
        let held = shown(Some(&Progress { held_until: Some("01:00".into()), ..progress() }));
        assert_eq!(held.line, "等待索引时段：照片（01:00 开始）");
        assert_eq!((held.pause, held.can_pause), ("暂停索引", true));
        let both = shown(Some(&Progress { paused: true, held_until: Some("01:00".into()), ..progress() }));
        assert_eq!((both.line.as_str(), both.pause), ("已暂停：照片 · 25%", "继续索引"));
    }
}
