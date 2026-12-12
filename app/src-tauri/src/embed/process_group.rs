use std::{ffi::c_void, os::windows::io::AsRawHandle, process::Child, sync::OnceLock};

use windows::{
    Win32::{
        Foundation::HANDLE,
        System::JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
            JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation, SetInformationJobObject,
        },
    },
    core::PCWSTR,
};

struct Job(HANDLE);

unsafe impl Send for Job {}
unsafe impl Sync for Job {}

pub fn tie_to_app(child: &Child) {
    static JOB: OnceLock<Option<Job>> = OnceLock::new();
    let job = JOB.get_or_init(|| unsafe {
        let job = CreateJobObjectW(None, PCWSTR::null()).ok()?;
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            &limits as *const _ as *const c_void,
            size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        )
        .ok()?;
        Some(Job(job))
    });
    if let Some(Job(job)) = job {
        let _ = unsafe { AssignProcessToJobObject(*job, HANDLE(child.as_raw_handle())) };
    }
}

/// Bound all production embedding servers including the probe and the GPU comparison.
/// At most three simultaneous servers. Returning false is fatal to launch.
pub fn limit(child:&Child)->bool {
    use windows::Win32::System::JobObjects::{JOB_OBJECT_LIMIT_PROCESS_MEMORY,JOB_OBJECT_LIMIT_ACTIVE_PROCESS};
    static JOB: OnceLock<Option<Job>> = OnceLock::new();
    let job=JOB.get_or_init(||unsafe{
        let job=CreateJobObjectW(None,PCWSTR::null()).ok()?;
        let mut limits=JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags=JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE|JOB_OBJECT_LIMIT_PROCESS_MEMORY|JOB_OBJECT_LIMIT_ACTIVE_PROCESS;
        limits.BasicLimitInformation.ActiveProcessLimit=3;
        limits.ProcessMemoryLimit=4usize<<30;
        SetInformationJobObject(job,JobObjectExtendedLimitInformation,&limits as *const _ as *const c_void,size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32).ok()?;
        Some(Job(job))
    });
    job.as_ref().is_some_and(|job|unsafe{AssignProcessToJobObject(job.0,HANDLE(child.as_raw_handle())).is_ok()})
}
