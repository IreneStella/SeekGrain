//! SeekGrain: what the indexer must never read, checked before any file content is opened.
//!
//! Two rules live here:
//!
//! 1. **Sensitive files and folders** (`sensitive_reason`). Keys, certificates, password vaults and
//!    credential files are never read, wherever they are. The name and extension lists are ported from
//!    DigUp `Sources/DigUpKit/Rules.swift::isSecret` (ARahim3/DigUp @ 0bb6487, MIT, (c) 2026 Abdur Rahim)
//!    and its Rust port DigUp-RS `crates/core/src/rules.rs::is_secret` (Ocean572/DigUp-RS @ 0929fad, MIT),
//!    including DigUp-RS's fix for its issue #8: the rule applies to every kind of file (a
//!    `credentials.docx` is a document too), not only to code. SeekGrain adds Windows credential stores,
//!    more vault formats, a few Chinese names, and whole folders such as `.ssh` and `.gnupg`.
//! 2. **Staying inside the chosen folders** (`leaves_the_root`). A symbolic link, a directory junction
//!    or any other name-surrogate reparse point below an indexed folder can point anywhere on the disk,
//!    so nothing is read through one. The folder the user chose may itself be a junction: choosing it
//!    is the user's decision, so only what lies *below* it is checked.
//!
//! These are name and path rules. They are no substitute for the user's own exclusions, and they are
//! not a content scanner: a password typed into an ordinary `notes.txt` is not detected.

use std::path::{Component, Path};

/// Extensions of key, certificate and vault files (DigUp's list, then SeekGrain's additions).
const SECRET_EXTENSIONS: &[&str] = &[
    // DigUp / DigUp-RS
    "pem", "key", "p12", "pfx", "keystore", "jks", "ppk", "kdbx", "gpg", "asc", "crt", "cer", "der", "p8",
    "mobileprovision",
    // SeekGrain: more vaults and key containers
    "kdb", "psafe3", "keychain", "keychain-db", "agilekeychain", "opvault", "1pif", "pgp", "sig", "p7b", "p7c",
    "spc", "pvk", "snk", "ovpn", "rdp", "pgpass", "tfstate",
];

/// Name prefixes (lower case). DigUp's list first.
const SECRET_PREFIXES: &[&str] = &[
    // DigUp / DigUp-RS
    "id_rsa", "id_dsa", "id_ecdsa", "id_ed25519", ".env", "secret", "credential", ".netrc", ".npmrc", ".pypirc",
    "htpasswd", ".htpasswd",
    // SeekGrain
    "_netrc", ".git-credentials", ".pgpass", "password", "passwd", "known_hosts", "authorized_keys", "wallet.dat",
    "密码本", "密码表", "密码清单", "密码备份", "口令", "私钥",
];

/// Whole stems (the name without its extension, lower case) that name a credential file. Kept apart from
/// the prefixes so that 密码学导论.pdf (a cryptography book) is not taken for 密码.txt.
const SECRET_STEMS: &[&str] = &["密码", "密钥", "凭据", "凭证", "账号密码", "帐号密码"];

/// Folders whose whole content is credentials or keys. Matched on any path component, ignoring case.
const SECRET_FOLDERS: &[&str] = &[
    ".ssh", ".gnupg", ".aws", ".azure", ".kube", ".docker", ".password-store", ".vault-token",
    ".terraform.d",
];

/// Windows folders that hold credentials or protected keys, matched as a sequence of components.
const SECRET_FOLDER_PATHS: &[&[&str]] = &[
    &["microsoft", "credentials"],
    &["microsoft", "protect"],
    &["microsoft", "crypto"],
    &["microsoft", "systemcertificates"],
    &["microsoft", "vault"],
];

/// Why `path` must not be read, or `None`. Only the names in the path are looked at; nothing is opened.
pub fn sensitive_reason(path: &Path) -> Option<&'static str> {
    let names: Vec<String> = path
        .components()
        .filter_map(|part| match part {
            Component::Normal(name) => Some(name.to_string_lossy().to_lowercase()),
            _ => None,
        })
        .collect();
    let (last, folders) = names.split_last()?;
    if folders.iter().any(|folder| is_secret_folder(folder)) || is_secret_folder(last) {
        return Some(crate::locale::text("在凭据或密钥文件夹中", "inside a credential or key folder", "認証情報または鍵のフォルダー内にあります", "在認證資料或金鑰資料夾中", "在認證資料或金鑰資料夾中"));
    }
    if SECRET_FOLDER_PATHS
        .iter()
        .any(|sequence| names.windows(sequence.len()).any(|window| window.iter().zip(*sequence).all(|(a, b)| a == b)))
    {
        return Some(crate::locale::text("在系统凭据文件夹中", "inside a system credential folder", "システム認証情報のフォルダー内にあります", "在系統認證資料夾中", "在系統認證資料夾中"));
    }
    is_secret_name(last).then_some(crate::locale::text("疑似密钥、证书、密码库或凭据文件", "possible key, certificate, password database or credential file", "鍵、証明書、パスワードデータベース、または認証情報の可能性があります", "疑似金鑰、憑證、密碼庫或認證資料檔案", "疑似金鑰、憑證、密碼庫或認證資料檔案"))
}

pub fn is_sensitive(path: &Path) -> bool {
    sensitive_reason(path).is_some()
}

fn is_secret_folder(lower: &str) -> bool {
    SECRET_FOLDERS.contains(&lower)
}

/// DigUp's `isSecret`, on a lower-cased file name.
fn is_secret_name(lower: &str) -> bool {
    if let Some((_, extension)) = lower.rsplit_once('.')
        && !extension.is_empty()
        && SECRET_EXTENSIONS.contains(&extension)
    {
        return true;
    }
    let stem = lower.rsplit_once('.').map_or(lower, |(stem, _)| stem);
    SECRET_PREFIXES.iter().any(|prefix| lower.starts_with(prefix)) || SECRET_STEMS.contains(&stem)
}

/// Whether reading `path` would pass through a symbolic link, a junction or another name-surrogate
/// reparse point below `root` (which must contain `path`). A path that doesn't exist (any more) also
/// counts as leaving: it can't be shown to stay inside.
pub fn leaves_the_root(path: &Path, root: &Path) -> bool {
    let Ok(below) = path.strip_prefix(root) else {
        return true;
    };
    let mut at = root.to_path_buf();
    for part in below.components() {
        match part {
            Component::Normal(name) => at.push(name),
            // `..`, a drive or a root inside the relative part: refuse rather than reason about it.
            _ => return true,
        }
        match std::fs::symlink_metadata(&at) {
            Ok(metadata) if is_link(&metadata) => return true,
            Ok(_) => {}
            Err(_) => return true,
        }
    }
    false
}

/// On Windows, Rust's `is_symlink` is true for every *name-surrogate* reparse point: symbolic links and
/// directory junctions (mount points) alike. Reparse points that keep the data where it is, such as
/// OneDrive's cloud placeholders, are not name surrogates and are handled by `cloud.rs`.
fn is_link(metadata: &std::fs::Metadata) -> bool {
    metadata.file_type().is_symlink()
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::*;

    #[test]
    fn digup_secret_names_are_sensitive() {
        for name in [
            "id_rsa", "id_ed25519.pub", ".env", ".env.local", "secrets.txt", "credentials.docx", "server.pem",
            "cert.PFX", "vault.kdbx", "my.key", "deploy.p12", ".netrc", ".npmrc", "htpasswd",
        ] {
            assert!(is_sensitive(&Path::new(r"D:\docs").join(name)), "{name}");
        }
    }

    #[test]
    fn seekgrain_additions_are_sensitive() {
        for name in [
            "密码.txt", "私钥备份.docx", "wallet.dat", "old.kdb", "work.rdp", ".git-credentials", "Passwords.xlsx",
            "密码本.xlsx", "账号密码.txt",
        ] {
            assert!(is_sensitive(&Path::new(r"D:\docs").join(name)), "{name}");
        }
        assert!(is_sensitive(Path::new(r"C:\Users\a\.ssh\config")));
        assert!(is_sensitive(Path::new(r"C:\Users\a\.gnupg")));
        assert!(is_sensitive(Path::new(r"C:\Users\a\AppData\Roaming\Microsoft\Credentials\ABC")));
    }

    #[test]
    fn ordinary_files_are_not() {
        for name in [
            "notes.txt", "keyboard.md", "report.pdf", "monkey.png", "密码学导论.pdf", "environment.md", "keys.md",
            "turkey.jpg", "sigma.txt", "密室.docx",
        ] {
            assert!(!is_sensitive(&Path::new(r"D:\docs").join(name)), "{name}");
        }
        assert!(!is_sensitive(Path::new(r"D:\docs\教材\算法.pdf")));
    }

    #[test]
    fn links_below_the_root_are_refused() {
        let root = std::env::temp_dir().join(format!("seekgrain-privacy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("inside")).unwrap();
        std::fs::write(root.join("inside").join("a.txt"), "x").unwrap();
        assert!(!leaves_the_root(&root.join("inside").join("a.txt"), &root));
        assert!(leaves_the_root(&root.join("missing.txt"), &root));
        assert!(leaves_the_root(&PathBuf::from(r"C:\elsewhere\a.txt"), &root));
        assert!(leaves_the_root(&root.join("..").join("a.txt"), &root));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(windows)]
    #[test]
    fn junctions_and_symlinks_below_the_root_are_refused() {
        let base = std::env::temp_dir().join(format!("seekgrain-junction-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (root, outside) = (base.join("root"), base.join("outside"));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("secret.txt"), "outside the chosen folder").unwrap();
        // A junction needs no special rights (unlike a symbolic link).
        let made = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(root.join("jump"))
            .arg(&outside)
            .output()
            .unwrap();
        assert!(made.status.success(), "{made:?}");
        let through = root.join("jump").join("secret.txt");
        assert!(through.exists());
        assert!(leaves_the_root(&through, &root));
        // A file symbolic link, if this account may make one (developer mode or admin).
        if std::os::windows::fs::symlink_file(outside.join("secret.txt"), root.join("link.txt")).is_ok() {
            assert!(leaves_the_root(&root.join("link.txt"), &root));
        }
        let _ = std::fs::remove_dir(root.join("jump"));
        let _ = std::fs::remove_dir_all(&base);
    }
}
