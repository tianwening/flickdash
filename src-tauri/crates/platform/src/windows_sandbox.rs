//! Job Object containment for the Windows plugin runtime process.
//!
//! The Node permission model (`--permission`) already limits file reads,
//! writes, child processes and workers inside Node, but it is rejected
//! outright by Node < 20 and it is not a kernel boundary. This module adds
//! the operating-system half that does not depend on Node: the runtime is
//! placed in its own Job Object that
//!
//! * allows a single active process, so the runtime cannot start persistent
//!   helper processes (the kernel refuses to create them),
//! * applies a memory ceiling so a runaway plugin is terminated instead of
//!   exhausting the machine,
//! * is terminated when the last handle closes, so a crashed host still
//!   takes the runtime (and anything it started) down with it.
//!
//! What this does **not** cover is documented in `docs/PLUGIN_SECURITY.md`:
//! file-system reads, registry access and network sockets are not restricted
//! by a Job Object. An AppContainer / restricted-token launch is still the
//! open item for those.

use std::ffi::c_void;
use std::os::windows::io::AsRawHandle;
use std::process::Child;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
    SetInformationJobObject, JOBOBJECT_BASIC_LIMIT_INFORMATION,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT, JOB_OBJECT_LIMIT_ACTIVE_PROCESS,
    JOB_OBJECT_LIMIT_JOB_MEMORY, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOB_OBJECT_LIMIT_PROCESS_MEMORY,
};
#[cfg(test)]
use windows::Win32::System::JobObjects::IsProcessInJob;

use crate::sandbox::{runtime_job_limits, JobLimits};

/// Owns the Job Object handle for as long as the runtime it contains runs.
///
/// Dropping it closes the last handle. Because the job is created with
/// `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`, that terminates every process still
/// in the job.
pub(crate) struct JobContainment {
    job: HANDLE,
}

// The handle is only passed to Win32 calls and closed in `Drop`; both are
// safe to call from any thread.
unsafe impl Send for JobContainment {}

impl Drop for JobContainment {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.job);
        }
    }
}

fn limit_flags(limits: &JobLimits) -> JOB_OBJECT_LIMIT {
    let mut flags = JOB_OBJECT_LIMIT(
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE.0 | JOB_OBJECT_LIMIT_ACTIVE_PROCESS.0,
    );
    if limits.memory_limit_bytes > 0 {
        flags = JOB_OBJECT_LIMIT(
            flags.0 | JOB_OBJECT_LIMIT_PROCESS_MEMORY.0 | JOB_OBJECT_LIMIT_JOB_MEMORY.0,
        );
    }
    flags
}

fn extended_limits(limits: &JobLimits) -> JOBOBJECT_EXTENDED_LIMIT_INFORMATION {
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION {
        BasicLimitInformation: JOBOBJECT_BASIC_LIMIT_INFORMATION {
            LimitFlags: limit_flags(limits),
            ActiveProcessLimit: limits.active_process_limit,
            ..Default::default()
        },
        ProcessMemoryLimit: limits.memory_limit_bytes,
        JobMemoryLimit: limits.memory_limit_bytes,
        ..Default::default()
    }
}

/// Places a freshly spawned runtime child in a constrained Job Object.
///
/// Must be called right after `spawn()`. A child that cannot be assigned is
/// reported as an error so the host can kill it instead of running it
/// uncontained.
pub(crate) fn adopt(child: &Child) -> Result<JobContainment, String> {
    let containment = JobContainment {
        job: unsafe { CreateJobObjectW(None, None::<&PCWSTR>) }
            .map_err(|error| format!("CreateJobObjectW failed: {error}"))?,
    };
    let extended = extended_limits(&runtime_job_limits());
    unsafe {
        SetInformationJobObject(
            containment.job,
            JobObjectExtendedLimitInformation,
            std::ptr::from_ref(&extended).cast::<c_void>(),
            std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        )
    }
    .map_err(|error| format!("SetInformationJobObject failed: {error}"))?;
    unsafe { AssignProcessToJobObject(containment.job, HANDLE(child.as_raw_handle())) }
        .map_err(|error| format!("AssignProcessToJobObject failed: {error}"))?;
    Ok(containment)
}

#[cfg(test)]
impl JobContainment {
    /// Whether `child` is a member of this job. Only used by tests.
    pub(crate) fn contains(&self, child: &Child) -> bool {
        let mut inside = windows::core::BOOL(0);
        let result = unsafe {
            IsProcessInJob(
                HANDLE(child.as_raw_handle()),
                Some(self.job),
                &mut inside,
            )
        };
        result.is_ok() && inside.as_bool()
    }
}
