//! Runs before readers, single-instance forwarding, WebView creation and index access.
use crate::{
    locale::{self, Language},
    reader, settings, startup,
};
use sha2::{Digest, Sha256};
use std::{path::Path, sync::OnceLock};
use windows::{
    Win32::{
        Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HINSTANCE, HWND, LPARAM, WPARAM},
        System::{LibraryLoader::GetModuleHandleW, Threading::CreateMutexW},
        UI::WindowsAndMessaging::*,
    },
    core::{HSTRING, PCWSTR},
};
use winreg::{RegKey, enums::HKEY_CURRENT_USER};

const INSTALLED: &str = r"Software\seekgrain\SeekGrain";
const PORTABLE: &str = r"Software\seekgrain\PortableTerms";
const LANGUAGES: [(Language, &str); 5] = [
    (Language::Chinese, "简体中文"),
    (Language::HongKong, "繁體中文（港澳地區）"),
    (Language::Taiwan, "繁體中文（台灣地區）"),
    (Language::English, "English"),
    (Language::Japanese, "日本語"),
];

fn body() -> &'static str {
    static BODY: OnceLock<String> = OnceLock::new();
    BODY.get_or_init(|| {
        [
            include_str!("../../notices/END-USER.txt"),
            include_str!("../../../LICENSE"),
            include_str!("../../notices/bundled/microsoft-vc14-2026-runtime.txt"),
        ]
        .map(|s| s.replace("\r\n", "\n").trim_end().to_owned())
        .join("\n\n")
            + "\n"
    })
}

fn receipt(data: &Path) -> (&'static str, String) {
    if !startup::is_portable() {
        return (INSTALLED, "AcceptedTerms".into());
    }
    let folder = data.parent().unwrap_or(data);
    let name = crate::portable_startup::identity(folder)
        .unwrap_or_else(|_| format!("Path-{:x}", Sha256::digest(folder.as_os_str().as_encoded_bytes())));
    (PORTABLE, name)
}

struct PromptLock(HANDLE);
impl Drop for PromptLock {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

pub fn before_start() -> bool {
    let Some(data) = startup::data_dir("com.seekgrain.desktop") else {
        return false;
    };
    let (key, name) = receipt(&data);
    let user = RegKey::predef(HKEY_CURRENT_USER);
    let version = format!("{:x}", Sha256::digest(body().as_bytes()));
    let accepted = || {
        user.open_subkey(key)
            .and_then(|k| k.get_value::<String, _>(&name))
            .ok()
            .as_ref()
            == Some(&version)
    };
    if accepted() {
        return true;
    }
    if reader::requested() {
        std::process::exit(77);
    }

    // Only the first unconfirmed launch presents UI. No forwarding target,
    // shortcut or background work is registered during this modal dialog.
    let lock_name = HSTRING::from(format!("Local\\SeekGrain.Terms.{}.{}", name, version));
    let Ok(handle) = (unsafe { CreateMutexW(None, false, &lock_name) }) else {
        return false;
    };
    let already_prompting = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    let _lock = PromptLock(handle);
    if already_prompting {
        return false;
    }
    if accepted() {
        return true;
    }
    locale::activate(settings::language_before_start(&data));
    let module = unsafe { GetModuleHandleW(None) }.expect("current executable module");
    let result = unsafe {
        DialogBoxParamW(
            Some(HINSTANCE(module.0)),
            PCWSTR(201 as *const u16),
            None,
            Some(dialog),
            LPARAM(0),
        )
    };
    if result == -1 {
        crate::tell_and_quit(&windows::core::Error::from_thread().to_string());
    }
    if result != 104 {
        return false;
    }
    if user
        .create_subkey(key)
        .and_then(|(k, _)| k.set_value(&name, &version))
        .is_err()
    {
        crate::tell_and_quit(locale::text(
            "无法保存许可确认。请检查当前用户的写入权限后重试。",
            "Could not save your agreement. Check your user permissions and try again.",
            "同意を保存できません。現在のユーザーの書き込み権限を確認して再試行してください。",
            "無法儲存同意記錄。請檢查目前使用者的寫入權限後重試。",
            "無法儲存同意紀錄。請檢查目前使用者的寫入權限後再試一次。",
        ));
    }
    true
}

fn localized() -> String {
    macro_rules! language {
        ($tag:literal) => {
            [include_str!(concat!("../../notices/localized/", $tag, ".txt")),
             include_str!(concat!("../../notices/localized/vc14-", $tag, ".txt"))]
        };
    }
    let parts = match locale::current() {
        Language::Chinese => language!("zh-CN"),
        Language::HongKong | Language::Taiwan => language!("zh-Hant"),
        Language::Japanese => language!("ja"),
        _ => return body().to_owned(),
    };
    parts.map(|s| s.trim_end().replace("\r\n", "\n")).join("\n\n") + "\n"
}

fn labels(hwnd: HWND, original: bool) -> windows::core::Result<()> {
    let title = locale::text(
        "寻微 · 使用条款",
        "SeekGrain · Terms of use",
        "SeekGrain · 利用条件",
        "尋微 · 使用條款",
        "尋微 · 使用條款",
    );
    let switch = if original {
        locale::text("返回中文全文", "English", "日本語の全文に戻る", "返回中文全文", "返回中文全文")
    } else {
        locale::text("查看正式原文 · English", "English · Original", "英語の原文を表示", "查看正式原文 · English", "檢視正式原文 · English")
    };
    let text = if original { body().to_owned() } else { localized() };
    // Only the unmodified canonical body determines the receipt.
    let intro = locale::text(
        "要点（以下方原文为准）\r\nMicrosoft 运行库单独授权。寻微自有代码可按 MIT 许可使用、修改和分发。\r\n下载模型和访问文件夹需另行确认。",
        "Summary (full terms below)\r\nThe Microsoft runtime has its own license. You may use, modify and share SeekGrain’s own code under MIT. Model downloads and folder access require separate consent.",
        "要点（下記の原文が適用されます）\r\nMicrosoft ランタイムには独自のライセンスが適用されます。SeekGrain 独自のコードは MIT の条件で使用・変更・配布できます。モデルのダウンロードとフォルダーへのアクセスは別途確認します。",
        "要點（以下列原文為準）\r\nMicrosoft 執行階段另有授權。您可按 MIT 授權使用、修改及分發尋微自有程式碼。\r\n下載模型及存取資料夾須另行確認。",
        "要點（以下方原文為準）\r\nMicrosoft 執行階段另有授權。您可依 MIT 授權使用、修改及散布尋微自有程式碼。\r\n下載模型與存取資料夾須另外確認。",
    );
    let yes = locale::text("我同意", "I agree", "同意する", "我同意", "我同意");
    let no = locale::text(
        "不同意并退出",
        "Decline and exit",
        "同意せず終了",
        "不同意並離開",
        "不同意並結束",
    );
    unsafe {
        SetWindowTextW(hwnd, &HSTRING::from(title))?;
        SetDlgItemTextW(hwnd, 103, &HSTRING::from(text.replace('\n', "\r\n")))?;
        SetDlgItemTextW(hwnd, 106, &HSTRING::from(switch))?;
        let _ = ShowWindow(GetDlgItem(Some(hwnd), 106)?, if locale::current() == Language::English { SW_HIDE } else { SW_SHOW });
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, original as isize);
        for (id, s) in [(101, title), (102, intro), (104, yes), (2, no)] {
            SetDlgItemTextW(hwnd, id, &HSTRING::from(s))?;
        }
    }
    Ok(())
}

unsafe extern "system" fn dialog(hwnd: HWND, msg: u32, w: WPARAM, _: LPARAM) -> isize {
    unsafe {
        match msg {
            WM_INITDIALOG => {
                for (index, (lang, label)) in LANGUAGES.iter().enumerate() {
                    let text = HSTRING::from(*label);
                    SendDlgItemMessageW(hwnd, 105, CB_ADDSTRING, WPARAM(0), LPARAM(text.as_ptr() as isize));
                    if *lang == locale::current() {
                        SendDlgItemMessageW(hwnd, 105, CB_SETCURSEL, WPARAM(index), LPARAM(0));
                    }
                }
                if labels(hwnd, false).is_err()
                {
                    let _ = EndDialog(hwnd, 2);
                }
            }
            WM_COMMAND => match w.0 & 0xffff {
                105 if w.0 >> 16 == CBN_SELCHANGE as usize => {
                    let selected = SendDlgItemMessageW(hwnd, 105, CB_GETCURSEL, WPARAM(0), LPARAM(0));
                    if let Some((lang, _)) = LANGUAGES.get(selected.0 as usize) {
                        locale::activate(*lang);
                        if labels(hwnd, false).is_err() {
                            let _ = EndDialog(hwnd, 2);
                        }
                    }
                }
                106 => {
                    if labels(hwnd, GetWindowLongPtrW(hwnd, GWLP_USERDATA) == 0).is_err() {
                        let _ = EndDialog(hwnd, 2);
                    }
                }
                id @ (2 | 104) => {
                    let _ = EndDialog(hwnd, id as isize);
                }
                _ => return 0,
            },
            WM_CLOSE => {
                let _ = EndDialog(hwnd, 2);
            }
            _ => return 0,
        }
    }
    1
}
