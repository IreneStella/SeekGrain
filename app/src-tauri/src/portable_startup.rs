//! Windows portable launch-at-sign-in ownership. No enumeration of the Run key.
//! A directory's volume/file identity survives a same-volume move, but not a copy.
//! Across volumes (or filesystems without stable IDs), opt in again; never claim a stale entry.
use std::{fs, io, path::{Path, PathBuf}, os::windows::{fs::OpenOptionsExt, io::AsRawHandle}};
use serde::{Deserialize, Serialize};
use winreg::{RegKey, enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE}};
use windows::Win32::{Foundation::HANDLE, Storage::FileSystem::{BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle, FILE_FLAG_BACKUP_SEMANTICS}};

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const LEGACY: &str = "SeekGrain Portable";
const RECORD: &str = "portable-startup.json";

pub struct Portable { key: RegKey, name: String, command: String, record: PathBuf }
#[derive(Serialize, Deserialize)]
struct Receipt { name: String, command: String, #[serde(default)] previous: Option<String> }

pub(crate) fn identity(folder: &Path) -> Result<String, String> {
    let handle = fs::OpenOptions::new().read(true).custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0).open(folder).map_err(|e| e.to_string())?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    unsafe { GetFileInformationByHandle(HANDLE(handle.as_raw_handle()), &mut info) }.map_err(|e| e.to_string())?;
    if info.nFileIndexHigh == 0 && info.nFileIndexLow == 0 { return Err("Filesystem has no stable directory identity".into()); }
    Ok(format!("SeekGrain Portable {:08x}-{:08x}{:08x}", info.dwVolumeSerialNumber, info.nFileIndexHigh, info.nFileIndexLow))
}

pub fn current() -> Result<Portable, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let folder = exe.parent().ok_or("Missing executable directory")?;
    // Read-only checks do not require creating a key. Windows normally already has Run.
    let key = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(RUN, KEY_READ | KEY_WRITE).map_err(|e| e.to_string())?;
    Portable::new(key, &exe, folder.join("data"))
}

impl Portable {
    fn new(key: RegKey, exe: &Path, data: PathBuf) -> Result<Self, String> {
        let name = identity(exe.parent().ok_or("Missing executable directory")?)?;
        let path = crate::folder_identity::chosen(exe);
        let command = format!("\"{}\" --background", path.display());
        Ok(Self { key, name, command, record: data.join(RECORD) })
    }

    fn value(&self, name: &str) -> Result<Option<String>, String> {
        match self.key.get_value::<String, _>(name) {
            Ok(value) => Ok(Some(value)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    fn receipt(&self) -> Option<Receipt> {
        fs::read(&self.record).ok().and_then(|b| serde_json::from_slice::<Receipt>(&b).ok()).filter(|r| r.name == self.name)
    }

    fn owns(&self, value: &str) -> bool {
        value == self.command || self.receipt().is_some_and(|r| r.command == value || r.previous.as_deref() == Some(value))
    }

    fn save(&self) -> Result<(), String> {
        let receipt = Receipt { name: self.name.clone(), command: self.command.clone(), previous: self.value(&self.name)? };
        let parent = self.record.parent().ok_or("Missing data directory")?;
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        let tmp = self.record.with_extension("json.tmp");
        fs::write(&tmp, serde_json::to_vec(&receipt).map_err(|e| e.to_string())?).and_then(|_| fs::rename(&tmp, &self.record)).map_err(|e| e.to_string())
    }

    pub fn enabled(&self) -> Result<bool, String> {
        match self.value(&self.name)? {
            None if self.value(LEGACY)?.as_deref() == Some(&self.command) =>
                Err("Legacy startup entry left unchanged; review Windows startup settings or explicitly set startup for this copy".into()),
            None => Ok(false),
            Some(v) if self.owns(&v) => Ok(true),
            Some(_) => Err("Startup entry has an unknown owner; left unchanged".into()),
        }
    }

    pub fn set(&self, on: bool) -> Result<(), String> {
        let legacy_owned = self.value(LEGACY)?.as_deref() == Some(&self.command);
        let previous = self.value(&self.name)?;
        if previous.as_deref().is_some_and(|v| !self.owns(v)) { return Err("Startup entry has an unknown owner; left unchanged".into()); }
        if on {
            // Keep the receipt before changing Run. If this fails, leave Run unchanged.
            self.save()?;
            self.key.set_value(&self.name, &self.command).map_err(|e| e.to_string())?;
        } else if previous.is_some() {
            self.key.delete_value(&self.name).map_err(|e| e.to_string())?;
        }
        // Only an explicit user toggle may replace/remove an exactly owned legacy entry.
        // Do not touch Windows' StartupApproved state (its format is not a supported API).
        if legacy_owned && self.value(LEGACY)?.as_deref() == Some(&self.command) {
            self.key.delete_value(LEGACY).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    pub fn reconcile(&self) -> Result<bool, String> {
        // Run presence does not establish that Windows allows this entry to start. Renaming
        // a legacy value would lose a user's Task Manager disable decision. There is no
        // supported StartupApproved contract here, so leave *all* legacy entries unchanged
        // until the user explicitly opts in/out. Refresh only the same owned value name.
        let on = self.enabled()?;
        if on {
            self.save()?;
            self.key.set_value(&self.name, &self.command).map_err(|e| e.to_string())?;
        }
        Ok(on)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn real_registry_ownership_copy_move_legacy_and_corruption() {
        let root = std::env::temp_dir().join(format!("seekgrain-test-startup-{}", std::process::id()));
        fs::create_dir_all(root.join("a/data")).unwrap();
        fs::create_dir_all(root.join("b/data")).unwrap();
        let hive = RegKey::predef(HKEY_CURRENT_USER);
        let branch = format!(r"Software\SeekGrain\Tests\case-{}", std::process::id());
        let (key, disposition) = hive.create_subkey(&branch).unwrap();
        assert_eq!(disposition, winreg::enums::RegDisposition::REG_CREATED_NEW_KEY);
        let make = |folder: &str| Portable::new(hive.open_subkey_with_flags(&branch, KEY_READ | KEY_WRITE).unwrap(), &root.join(folder).join("SeekGrain.exe"), root.join(folder).join("data")).unwrap();
        let a = make("a"); let b = make("b");
        assert_ne!(a.name, b.name);
        key.set_value(LEGACY, &b.command).unwrap();
        assert!(!a.reconcile().unwrap());
        assert_eq!(a.value(LEGACY).unwrap(), Some(b.command.clone()));
        assert!(b.reconcile().is_err()); // unknown Windows approval: never rename automatically
        assert_eq!(b.value(LEGACY).unwrap(), Some(b.command.clone()));
        b.set(true).unwrap(); assert_eq!(b.value(LEGACY).unwrap(), None);
        a.set(true).unwrap(); b.set(false).unwrap(); assert!(a.enabled().unwrap());
        fs::copy(&a.record, &b.record).unwrap();
        assert!(!b.reconcile().unwrap()); // a copied receipt cannot claim A
        fs::rename(root.join("a"), root.join("moved")).unwrap();
        let moved = make("moved"); assert_eq!(a.name, moved.name);
        assert!(moved.reconcile().unwrap()); assert_eq!(moved.value(&moved.name).unwrap(), Some(moved.command.clone()));
        fs::write(&moved.record, b"invalid").unwrap(); assert!(moved.enabled().unwrap());
        moved.set(false).unwrap(); assert!(!moved.enabled().unwrap());
        key.set_value(&moved.name, &"unknown.exe --background").unwrap();
        assert!(moved.set(true).is_err()); assert!(moved.set(false).is_err()); assert!(moved.reconcile().is_err());
        assert_eq!(moved.value(&moved.name).unwrap().as_deref(), Some("unknown.exe --background"));
        hive.delete_subkey_all(&branch).unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn legacy_windows_disabled_enabled_missing_and_unknown_states_are_never_migrated() {
        let root = std::env::temp_dir().join(format!("seekgrain-test-approval-{}", std::process::id()));
        fs::create_dir_all(root.join("data")).unwrap();
        let hive = RegKey::predef(HKEY_CURRENT_USER);
        let branch = format!(r"Software\SeekGrain\Tests\case-approval-{}", std::process::id());
        let (base, disposition) = hive.create_subkey(&branch).unwrap();
        assert_eq!(disposition, winreg::enums::RegDisposition::REG_CREATED_NEW_KEY);
        let (run, _) = base.create_subkey("Run").unwrap();
        let (approval, _) = base.create_subkey("StartupApproved").unwrap();
        let p = Portable::new(run, &root.join("SeekGrain.exe"), root.join("data")).unwrap();
        for state in [None, Some(vec![3,0,0,0,1,0,0,0,0,0,0,0]), Some(vec![2,0,0,0,0,0,0,0,0,0,0,0]), Some(vec![7]), Some(vec![])] {
            let _ = approval.delete_value(LEGACY);
            if let Some(bytes) = &state { approval.set_raw_value(LEGACY, &winreg::RegValue { bytes: bytes.clone().into(), vtype: winreg::enums::REG_BINARY }).unwrap(); }
            p.key.set_value(LEGACY, &p.command).unwrap();
            assert!(p.reconcile().is_err());
            assert_eq!(p.value(&p.name).unwrap(), None);
            assert_eq!(p.value(LEGACY).unwrap(), Some(p.command.clone()));
            assert_eq!(approval.get_raw_value(LEGACY).ok().map(|v| v.bytes.into_owned()), state);
            assert!(!p.record.exists());
        }
        p.set(false).unwrap(); assert_eq!(p.value(LEGACY).unwrap(), None);
        p.key.set_value(LEGACY, &"unrelated.exe --background").unwrap();
        p.set(true).unwrap(); p.set(false).unwrap();
        assert_eq!(p.value(LEGACY).unwrap().as_deref(), Some("unrelated.exe --background"));
        hive.delete_subkey_all(&branch).unwrap();
        fs::remove_dir_all(root).unwrap();
    }
}
