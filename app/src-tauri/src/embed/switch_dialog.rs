//! No search windows or worker threads are live during this exclusive startup phase.
use crate::locale::text;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use windows::{
    Win32::{
        Foundation::{HINSTANCE, HWND, LPARAM, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::*,
    },
    core::{HSTRING, PCWSTR},
};
static CANCEL: AtomicBool = AtomicBool::new(false);
static DONE: AtomicBool = AtomicBool::new(false);
static CURRENT: AtomicUsize = AtomicUsize::new(0);
static TOTAL: AtomicUsize = AtomicUsize::new(0);

pub fn failure(why: &str) {
    let intro = text(
        "未完成切换，继续使用原索引。",
        "Switch cancelled or failed. Keeping the original index.",
        "切り替えを中止し、元のインデックスを使用します。",
        "未完成切換，繼續使用原索引。",
        "未完成切換，繼續使用原索引。",
    );
    let hint = if why.contains("disk space") {
        text(
            "请释放磁盘空间。",
            "Free up disk space.",
            "ディスクの空きを増やしてください。",
            "請騰出磁碟空間。",
            "請釋出磁碟空間。",
        )
    } else if why.contains("Index busy") || why.contains("changed") || why.contains("inaccessible") {
        text(
            "请检查目录权限和文件，完成索引后再切换。",
            "Check file access and finish indexing before switching.",
            "ファイルの権限を確認し、索引作成後に再試行してください。",
            "請檢查檔案權限，完成索引後再切換。",
            "請檢查檔案權限，完成索引後再切換。",
        )
    } else if why == "Cancelled" {
        text("已取消。", "Cancelled.", "中止しました。", "已取消。", "已取消。")
    } else {
        text(
            "请重新导入并验证模型。",
            "Import and verify the models again.",
            "モデルを再度取り込んで検証してください。",
            "請重新匯入並驗證模型。",
            "請重新匯入並驗證模型。",
        )
    };
    unsafe {
        let _ = MessageBoxW(
            None,
            &HSTRING::from(format!("{intro}\n{hint}\n\n{why}")),
            &HSTRING::from("SeekGrain"),
            MB_OK | MB_ICONINFORMATION,
        );
    }
}
unsafe extern "system" fn dialog(h: HWND, msg: u32, w: WPARAM, _: LPARAM) -> isize {
    unsafe {
        match msg {
            WM_INITDIALOG => {
                let _ = SetDlgItemTextW(
                    h,
                    201,
                    &HSTRING::from(text(
                        "正在验证模型并重新生成向量，完成前搜索暂停。",
                        "Checking models and rebuilding vectors. Search is paused.",
                        "モデルの検証とベクトルの再作成中です。検索は一時停止中です。",
                        "正在驗證模型並重新產生向量，搜尋暫停。",
                        "正在驗證模型並重新產生向量，搜尋暫停。",
                    )),
                );
                let _ = SetDlgItemTextW(
                    h,
                    2,
                    &HSTRING::from(text("取消", "Cancel", "キャンセル", "取消", "取消")),
                );
                if SetTimer(Some(h), 1, 150, None) == 0 {
                    let _ = EndDialog(h, 2);
                }
            }
            WM_TIMER => {
                if DONE.load(SeqCst) {
                    let _ = EndDialog(h, 1);
                } else if TOTAL.load(SeqCst) > 0 {
                    let _ = SetDlgItemTextW(
                        h,
                        202,
                        &HSTRING::from(format!("{} / {}", CURRENT.load(SeqCst), TOTAL.load(SeqCst))),
                    );
                }
            }
            WM_CLOSE | WM_COMMAND if msg == WM_CLOSE || w.0 & 0xffff == 2 => {
                CANCEL.store(true, SeqCst);
                let _ = SetDlgItemTextW(
                    h,
                    201,
                    &HSTRING::from(text(
                        "正在取消…",
                        "Cancelling…",
                        "中止しています…",
                        "正在取消…",
                        "正在取消…",
                    )),
                );
            }
            _ => return 0,
        }
    }
    1
}
pub fn run(work: impl FnOnce(&(dyn Fn(usize, usize) -> bool + Sync)) -> Result<(), String>) -> Result<(), String> {
    std::thread::scope(|scope| {
        let ui = scope.spawn(|| unsafe {
            let module = GetModuleHandleW(None).expect("application module");
            if DialogBoxParamW(
                Some(HINSTANCE(module.0)),
                PCWSTR(202 as *const u16),
                None,
                Some(dialog),
                LPARAM(0),
            ) != 1
            {
                CANCEL.store(true, SeqCst);
            }
        });
        struct Finish;
        impl Drop for Finish {
            fn drop(&mut self) {
                DONE.store(true, SeqCst)
            }
        }
        let finish = Finish;
        let result = work(&|current, total| {
            TOTAL.store(total, SeqCst);
            CURRENT.store(current, SeqCst);
            !CANCEL.load(SeqCst)
        });
        drop(finish);
        ui.join().map_err(|_| "Switch dialog failed")?;
        result
    })
}
