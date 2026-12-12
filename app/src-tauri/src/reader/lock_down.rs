pub const MOST_MEMORY: u64 = if cfg!(test) { 1 << 30 } else { 4 << 30 };

pub fn lock_down() -> Result<String, String> {
    imp::lock_down()
}

#[cfg(test)]
pub const FAIL_FOR_TEST: &str = "SEEKGRAIN_READER_TEST_FAIL_LOCKDOWN";

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;

    use windows::{
        Win32::{
            Foundation::{CloseHandle, HANDLE},
            Security::{
                CreateWellKnownSid, GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, PSID,
                SECURITY_MAX_SID_SIZE, SID_AND_ATTRIBUTES, SetTokenInformation, TOKEN_ADJUST_DEFAULT,
                TOKEN_MANDATORY_LABEL, TOKEN_QUERY, TokenIntegrityLevel, WinLowLabelSid,
            },
            System::{
                JobObjects::{
                    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_ACTIVE_PROCESS,
                    JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION, JOB_OBJECT_LIMIT_PROCESS_MEMORY,
                    JOB_OBJECT_UILIMIT_DESKTOP, JOB_OBJECT_UILIMIT_DISPLAYSETTINGS, JOB_OBJECT_UILIMIT_EXITWINDOWS,
                    JOB_OBJECT_UILIMIT_GLOBALATOMS, JOB_OBJECT_UILIMIT_HANDLES, JOB_OBJECT_UILIMIT_READCLIPBOARD,
                    JOB_OBJECT_UILIMIT_SYSTEMPARAMETERS, JOB_OBJECT_UILIMIT_WRITECLIPBOARD,
                    JOBOBJECT_BASIC_UI_RESTRICTIONS, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
                    JobObjectBasicUIRestrictions, JobObjectExtendedLimitInformation, QueryInformationJobObject,
                    SetInformationJobObject,
                },
                Threading::{
                    GetCurrentProcess, OpenProcessToken, ProcessExtensionPointDisablePolicy, ProcessImageLoadPolicy,
                    SetProcessMitigationPolicy,
                },
            },
        },
        core::PCWSTR,
    };

    use super::MOST_MEMORY;

    const SE_GROUP_INTEGRITY: u32 = 0x20;
    const LOW_RID: u32 = 0x1000;

    fn ui_limits() -> u32 {
        (JOB_OBJECT_UILIMIT_DESKTOP
            | JOB_OBJECT_UILIMIT_DISPLAYSETTINGS
            | JOB_OBJECT_UILIMIT_EXITWINDOWS
            | JOB_OBJECT_UILIMIT_GLOBALATOMS
            | JOB_OBJECT_UILIMIT_HANDLES
            | JOB_OBJECT_UILIMIT_READCLIPBOARD
            | JOB_OBJECT_UILIMIT_SYSTEMPARAMETERS
            | JOB_OBJECT_UILIMIT_WRITECLIPBOARD)
            .0
    }

    pub fn lock_down() -> Result<String, String> {
        #[cfg(test)]
        if std::env::var_os(super::FAIL_FOR_TEST).is_some() {
            return Err("the restrictions were made to fail for a test".into());
        }
        let mitigations = mitigate();
        put_in_a_job(MOST_MEMORY).map_err(|e| format!("couldn't put the reader in a restricted job: {e}"))?;
        no_writing().map_err(|e| format!("couldn't lower the reader to low integrity: {e}"))?;
        let checked = verify(MOST_MEMORY)?;
        Ok(format!("{checked}; {mitigations}"))
    }

    /// Best effort, reported: the required part is the job and the integrity level.
    fn mitigate() -> String {
        let extension_points = unsafe {
            let flags: u32 = 1; // DisableExtensionPoints: no AppInit DLLs, no legacy IME/hook injection
            SetProcessMitigationPolicy(
                ProcessExtensionPointDisablePolicy,
                (&flags as *const u32).cast(),
                size_of::<u32>(),
            )
        };
        let image_load = unsafe {
            let flags: u32 = 0b11; // NoRemoteImages | NoLowMandatoryLabelImages
            SetProcessMitigationPolicy(ProcessImageLoadPolicy, (&flags as *const u32).cast(), size_of::<u32>())
        };
        let said = |done: windows::core::Result<()>| if done.is_ok() { "on" } else { "unavailable" };
        format!(
            "extension points disabled: {}; remote/low-label DLLs refused: {}",
            said(extension_points),
            said(image_load)
        )
    }

    pub fn no_writing() -> Result<(), String> {
        unsafe {
            let mut sid = [0u8; SECURITY_MAX_SID_SIZE as usize];
            let mut size = sid.len() as u32;
            let low = PSID(sid.as_mut_ptr().cast());
            CreateWellKnownSid(WinLowLabelSid, None, Some(low), &mut size).map_err(|e| e.to_string())?;
            let mut token = HANDLE::default();
            OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_DEFAULT | TOKEN_QUERY, &mut token)
                .map_err(|e| e.to_string())?;
            let label = TOKEN_MANDATORY_LABEL {
                Label: SID_AND_ATTRIBUTES {
                    Sid: low,
                    Attributes: SE_GROUP_INTEGRITY,
                },
            };
            let lowered = SetTokenInformation(
                token,
                TokenIntegrityLevel,
                &label as *const TOKEN_MANDATORY_LABEL as *const c_void,
                size_of::<TOKEN_MANDATORY_LABEL>() as u32 + size,
            );
            let _ = CloseHandle(token);
            lowered.map_err(|e| e.to_string())
        }
    }

    /// One job for this process: a memory ceiling, no second process, death on an unhandled exception, and
    /// no clipboard, desktops, other processes' windows or system settings.
    fn put_in_a_job(bytes: u64) -> Result<(), String> {
        unsafe {
            let job = CreateJobObjectW(None, PCWSTR::null()).map_err(|e| e.to_string())?;
            let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_PROCESS_MEMORY
                | JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION
                | JOB_OBJECT_LIMIT_ACTIVE_PROCESS;
            limits.BasicLimitInformation.ActiveProcessLimit = 1;
            limits.ProcessMemoryLimit = usize::try_from(bytes).unwrap_or(usize::MAX);
            SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                &limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION as *const c_void,
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
            .map_err(|e| e.to_string())?;
            let ui = JOBOBJECT_BASIC_UI_RESTRICTIONS {
                UIRestrictionsClass: windows::Win32::System::JobObjects::JOB_OBJECT_UILIMIT(ui_limits()),
            };
            SetInformationJobObject(
                job,
                JobObjectBasicUIRestrictions,
                &ui as *const JOBOBJECT_BASIC_UI_RESTRICTIONS as *const c_void,
                size_of::<JOBOBJECT_BASIC_UI_RESTRICTIONS>() as u32,
            )
            .map_err(|e| e.to_string())?;
            AssignProcessToJobObject(job, GetCurrentProcess()).map_err(|e| e.to_string())
            // The job handle stays open for the life of the process, so the job does too.
        }
    }

    /// Reads back what was set, from the process's own token and its innermost job.
    fn verify(bytes: u64) -> Result<String, String> {
        unsafe {
            let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            QueryInformationJobObject(
                None,
                JobObjectExtendedLimitInformation,
                (&mut limits as *mut JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                None,
            )
            .map_err(|e| format!("couldn't read the job's limits back: {e}"))?;
            let flags = limits.BasicLimitInformation.LimitFlags;
            let wanted = JOB_OBJECT_LIMIT_PROCESS_MEMORY
                | JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION
                | JOB_OBJECT_LIMIT_ACTIVE_PROCESS;
            if flags.0 & wanted.0 != wanted.0
                || limits.BasicLimitInformation.ActiveProcessLimit != 1
                || limits.ProcessMemoryLimit as u64 != bytes
            {
                return Err(format!(
                    "the job's limits didn't take (flags {:#x}, processes {}, memory {})",
                    flags.0, limits.BasicLimitInformation.ActiveProcessLimit, limits.ProcessMemoryLimit
                ));
            }
            let mut ui = JOBOBJECT_BASIC_UI_RESTRICTIONS::default();
            QueryInformationJobObject(
                None,
                JobObjectBasicUIRestrictions,
                (&mut ui as *mut JOBOBJECT_BASIC_UI_RESTRICTIONS).cast(),
                size_of::<JOBOBJECT_BASIC_UI_RESTRICTIONS>() as u32,
                None,
            )
            .map_err(|e| format!("couldn't read the job's UI limits back: {e}"))?;
            if ui.UIRestrictionsClass.0 & ui_limits() != ui_limits() {
                return Err(format!("the job's UI limits didn't take ({:#x})", ui.UIRestrictionsClass.0));
            }
            let rid = integrity_rid()?;
            if rid != LOW_RID {
                return Err(format!("the reader runs at integrity {rid:#x}, not low"));
            }
            Ok(format!(
                "integrity low ({rid:#x}); job: memory {} MB, 1 process, dies on unhandled exception, UI limits {:#x}",
                bytes >> 20,
                ui.UIRestrictionsClass.0
            ))
        }
    }

    fn integrity_rid() -> Result<u32, String> {
        unsafe {
            let mut token = HANDLE::default();
            OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).map_err(|e| e.to_string())?;
            let mut buffer = [0u64; 32];
            let mut needed = 0u32;
            let read = GetTokenInformation(
                token,
                TokenIntegrityLevel,
                Some(buffer.as_mut_ptr().cast()),
                size_of_val(&buffer) as u32,
                &mut needed,
            );
            let _ = CloseHandle(token);
            read.map_err(|e| format!("couldn't read the integrity level back: {e}"))?;
            let label = &*(buffer.as_ptr() as *const TOKEN_MANDATORY_LABEL);
            let sid = label.Label.Sid;
            let count = *GetSidSubAuthorityCount(sid);
            if count == 0 {
                return Err("the integrity label has no level".into());
            }
            Ok(*GetSidSubAuthority(sid, u32::from(count) - 1))
        }
    }
}

#[cfg(target_os = "macos")]
mod imp {
    pub fn lock_down() -> Result<String, String> {
        limit_memory(super::MOST_MEMORY)?;
        no_writing()?;
        Ok("sandboxed".into())
    }

    use std::{
        ffi::{CStr, c_char, c_int},
        thread,
        time::Duration,
    };

    const SANDBOX_NAMED: u64 = 1;
    const NO_WRITE_EXCEPT_TEMPORARY: &CStr = c"no-write-except-temporary";

    unsafe extern "C" {
        fn sandbox_init(profile: *const c_char, flags: u64, errorbuf: *mut *mut c_char) -> c_int;
        fn sandbox_free_error(errorbuf: *mut c_char);
    }

    pub fn no_writing() -> Result<(), String> {
        unsafe {
            let mut error: *mut c_char = std::ptr::null_mut();
            if sandbox_init(NO_WRITE_EXCEPT_TEMPORARY.as_ptr(), SANDBOX_NAMED, &mut error) == 0 {
                return Ok(());
            }
            let why = if error.is_null() {
                "no reason given".to_owned()
            } else {
                let why = CStr::from_ptr(error).to_string_lossy().into_owned();
                sandbox_free_error(error);
                why
            };
            Err(why)
        }
    }

    pub fn limit_memory(bytes: u64) -> Result<(), String> {
        thread::Builder::new()
            .name("memory-watch".into())
            .spawn(move || watch(bytes))
            .map(drop)
            .map_err(|e| e.to_string())
    }

    fn watch(bytes: u64) {
        while footprint() <= bytes {
            thread::sleep(Duration::from_millis(250));
        }
        eprintln!("SeekGrain: the file reader needed more than {} GB, so it stops", bytes >> 30);
        unsafe { libc::_exit(70) }
    }

    fn footprint() -> u64 {
        let mut info: libc::rusage_info_v2 = unsafe { std::mem::zeroed() };
        let read = unsafe {
            libc::proc_pid_rusage(
                libc::getpid(),
                libc::RUSAGE_INFO_V2,
                (&mut info as *mut libc::rusage_info_v2).cast(),
            )
        };
        if read == 0 { info.ri_phys_footprint } else { 0 }
    }
}

#[cfg(target_os = "linux")]
mod imp {
    pub fn lock_down() -> Result<String, String> {
        limit_memory(super::MOST_MEMORY)?;
        no_writing()?;
        Ok("landlocked".into())
    }

    use std::ffi::{c_long, c_ulong};

    const CREATE_RULESET_VERSION: u32 = 1;
    const RULE_PATH_BENEATH: c_long = 1;

    const WRITE_FILE: u64 = 1 << 1;
    const REMOVE_DIR: u64 = 1 << 4;
    const REMOVE_FILE: u64 = 1 << 5;
    const MAKE_CHAR: u64 = 1 << 6;
    const MAKE_DIR: u64 = 1 << 7;
    const MAKE_REG: u64 = 1 << 8;
    const MAKE_SOCK: u64 = 1 << 9;
    const MAKE_FIFO: u64 = 1 << 10;
    const MAKE_BLOCK: u64 = 1 << 11;
    const MAKE_SYM: u64 = 1 << 12;
    const REFER: u64 = 1 << 13;
    const TRUNCATE: u64 = 1 << 14;

    #[repr(C)]
    struct RulesetAttr {
        handled_access_fs: u64,
    }

    #[repr(C, packed)]
    struct PathBeneathAttr {
        allowed_access: u64,
        parent_fd: i32,
    }

    pub fn no_writing() -> Result<(), String> {
        let failed = |what: &str| format!("{what}: {}", std::io::Error::last_os_error());
        unsafe {
            let abi = libc::syscall(
                libc::SYS_landlock_create_ruleset,
                std::ptr::null::<RulesetAttr>(),
                0usize,
                CREATE_RULESET_VERSION,
            );
            if abi < 1 {
                return Err(failed("this Linux can't restrict it"));
            }
            let mut handled = WRITE_FILE
                | REMOVE_DIR
                | REMOVE_FILE
                | MAKE_CHAR
                | MAKE_DIR
                | MAKE_REG
                | MAKE_SOCK
                | MAKE_FIFO
                | MAKE_BLOCK
                | MAKE_SYM;
            if abi >= 2 {
                handled |= REFER;
            }
            if abi >= 3 {
                handled |= TRUNCATE;
            }
            let attr = RulesetAttr {
                handled_access_fs: handled,
            };
            let ruleset = libc::syscall(
                libc::SYS_landlock_create_ruleset,
                &attr as *const RulesetAttr,
                size_of::<RulesetAttr>(),
                0u32,
            ) as libc::c_int;
            if ruleset < 0 {
                return Err(failed("can't make the rules"));
            }
            let devices = libc::open(c"/dev".as_ptr(), libc::O_PATH | libc::O_CLOEXEC);
            if devices >= 0 {
                let rule = PathBeneathAttr {
                    allowed_access: WRITE_FILE,
                    parent_fd: devices,
                };
                libc::syscall(
                    libc::SYS_landlock_add_rule,
                    ruleset,
                    RULE_PATH_BENEATH,
                    &rule as *const PathBeneathAttr,
                    0u32,
                );
                libc::close(devices);
            }
            let restricted = libc::prctl(
                libc::PR_SET_NO_NEW_PRIVS,
                1 as c_ulong,
                0 as c_ulong,
                0 as c_ulong,
                0 as c_ulong,
            ) == 0
                && libc::syscall(libc::SYS_landlock_restrict_self, ruleset, 0u32) == 0;
            let why = (!restricted).then(|| failed("can't apply the rules"));
            libc::close(ruleset);
            why.map_or(Ok(()), Err)
        }
    }

    pub fn limit_memory(bytes: u64) -> Result<(), String> {
        let mut limit = libc::rlimit {
            rlim_cur: 0,
            rlim_max: 0,
        };
        if unsafe { libc::getrlimit(libc::RLIMIT_DATA, &mut limit) } != 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        limit.rlim_cur = limit.rlim_max.min(bytes as libc::rlim_t);
        if unsafe { libc::setrlimit(libc::RLIMIT_DATA, &limit) } == 0 {
            Ok(())
        } else {
            Err(std::io::Error::last_os_error().to_string())
        }
    }
}
