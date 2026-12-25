//! Cross-platform system metrics: CPU, memory and disk usage.
//!
//! The panel asks for a snapshot while a monitor view is open and stops
//! asking when it closes, so nothing is sampled in the background and the
//! cost of the feature is one call per refresh.
//!
//! The arithmetic lives in pure functions so it is unit tested on every
//! platform, even where the system call behind it cannot run.

use crate::PlatformError;

/// The CPU ticks of one sample.
///
/// `system` never contains the idle time, so the busy share of an interval
/// is `user + system + nice` on every platform.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CpuTicks {
    pub user: u64,
    pub system: u64,
    pub idle: u64,
    pub nice: u64,
}

/// The CPU share of one interval, in percent.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CpuUsage {
    /// Everything that was not idle.
    pub total: f32,
    pub user: f32,
    pub system: f32,
}

/// A snapshot of the machine.
#[derive(Debug, Clone, PartialEq)]
pub struct SystemMetrics {
    pub cpu_percent: f32,
    pub cpu_user_percent: f32,
    pub cpu_system_percent: f32,
    pub cpu_cores: u32,
    pub memory_used_kb: u64,
    pub memory_total_kb: u64,
    pub disk_used_kb: u64,
    pub disk_total_kb: u64,
}

/// The share of the interval that was not idle, in percent.
pub fn cpu_usage(previous: CpuTicks, current: CpuTicks) -> CpuUsage {
    let user = current.user.saturating_sub(previous.user);
    let system = current.system.saturating_sub(previous.system);
    let idle = current.idle.saturating_sub(previous.idle);
    let nice = current.nice.saturating_sub(previous.nice);
    let total = user + system + idle + nice;
    if total == 0 {
        return CpuUsage {
            total: 0.0,
            user: 0.0,
            system: 0.0,
        };
    }
    let share = |value: u64| (value as f32 / total as f32) * 100.0;
    CpuUsage {
        total: share(user + system + nice),
        user: share(user + nice),
        system: share(system),
    }
}

/// The share of the memory that is in use, in percent.
pub fn memory_percent(used_kb: u64, total_kb: u64) -> f32 {
    if total_kb == 0 {
        return 0.0;
    }
    ((used_kb as f64 / total_kb as f64) * 100.0).clamp(0.0, 100.0) as f32
}

/// The share of the disk that is in use, in percent.
pub fn disk_percent(used_kb: u64, total_kb: u64) -> f32 {
    memory_percent(used_kb, total_kb)
}

/// The number of logical cores of the machine.
pub fn core_count() -> u32 {
    std::thread::available_parallelism()
        .map(|value| value.get() as u32)
        .unwrap_or(1)
}

/// Reads a snapshot of the machine.
pub fn sample() -> Result<SystemMetrics, PlatformError> {
    sample_impl()
}

// The last CPU sample of the process. The system counts ticks since it
// booted, so the share of an interval is the difference of two samples.
static LAST_CPU: std::sync::Mutex<Option<CpuTicks>> = std::sync::Mutex::new(None);

/// Turns the current tick counts into the share since the last sample.
fn usage_since_last_sample(current: CpuTicks) -> CpuUsage {
    let mut guard = match LAST_CPU.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    let previous = guard.replace(current);
    cpu_usage(previous.unwrap_or_default(), current)
}

#[cfg(target_os = "macos")]
fn sample_impl() -> Result<SystemMetrics, PlatformError> {
    let usage = usage_since_last_sample(macos_cpu_ticks()?);
    let (memory_used_kb, memory_total_kb) = macos_memory()?;
    let (disk_used_kb, disk_total_kb) = macos_disk()?;
    Ok(SystemMetrics {
        cpu_percent: usage.total,
        cpu_user_percent: usage.user,
        cpu_system_percent: usage.system,
        cpu_cores: core_count(),
        memory_used_kb,
        memory_total_kb,
        disk_used_kb,
        disk_total_kb,
    })
}

#[cfg(target_os = "macos")]
fn macos_cpu_ticks() -> Result<CpuTicks, PlatformError> {
    // `mach_host_self` is the only way to reach the host port without
    // pulling in another crate for a single call.
    #[allow(deprecated)]
    let host = unsafe { libc::mach_host_self() };
    let mut info: libc::host_cpu_load_info = unsafe { std::mem::zeroed() };
    let mut count = libc::HOST_CPU_LOAD_INFO_COUNT;
    let status = unsafe {
        libc::host_statistics(
            host,
            libc::HOST_CPU_LOAD_INFO,
            &mut info as *mut _ as libc::host_info_t,
            &mut count,
        )
    };
    if status != libc::KERN_SUCCESS {
        return Err(PlatformError::LaunchFailed("host_statistics".to_string()));
    }
    Ok(CpuTicks {
        user: info.cpu_ticks[libc::CPU_STATE_USER as usize] as u64,
        system: info.cpu_ticks[libc::CPU_STATE_SYSTEM as usize] as u64,
        idle: info.cpu_ticks[libc::CPU_STATE_IDLE as usize] as u64,
        nice: info.cpu_ticks[3] as u64,
    })
}

#[cfg(target_os = "macos")]
fn macos_memory() -> Result<(u64, u64), PlatformError> {
    #[allow(deprecated)]
    let host = unsafe { libc::mach_host_self() };
    let mut stats: libc::vm_statistics64 = unsafe { std::mem::zeroed() };
    let mut count = libc::HOST_VM_INFO64_COUNT;
    let status = unsafe {
        libc::host_statistics64(
            host,
            libc::HOST_VM_INFO64,
            &mut stats as *mut _ as libc::host_info64_t,
            &mut count,
        )
    };
    if status != libc::KERN_SUCCESS {
        return Err(PlatformError::LaunchFailed("host_statistics64".to_string()));
    }
    let page_size = unsafe { libc::sysconf(libc::_SC_PAGESIZE) } as u64;
    if page_size == 0 {
        return Err(PlatformError::LaunchFailed("sysconf".to_string()));
    }
    // The pages that are really in use: the active ones, the wired ones and
    // the ones the compressor holds.
    let used_pages = stats.active_count as u64
        + stats.wire_count as u64
        + stats.compressor_page_count as u64;
    let used_kb = used_pages.saturating_mul(page_size) / 1024;
    let total_kb = macos_total_memory_kb()?;
    Ok((used_kb.min(total_kb), total_kb))
}

#[cfg(target_os = "macos")]
fn macos_total_memory_kb() -> Result<u64, PlatformError> {
    let mut value: u64 = 0;
    let mut size = std::mem::size_of::<u64>();
    let name = std::ffi::CString::new("hw.memsize").unwrap_or_default();
    let status = unsafe {
        libc::sysctlbyname(
            name.as_ptr(),
            &mut value as *mut u64 as *mut libc::c_void,
            &mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    if status != 0 {
        return Err(PlatformError::LaunchFailed("hw.memsize".to_string()));
    }
    Ok(value / 1024)
}

#[cfg(target_os = "macos")]
fn macos_disk() -> Result<(u64, u64), PlatformError> {
    let mut stats: libc::statfs = unsafe { std::mem::zeroed() };
    let root = std::ffi::CString::new("/").unwrap_or_default();
    let status = unsafe { libc::statfs(root.as_ptr(), &mut stats) };
    if status != 0 {
        return Err(PlatformError::LaunchFailed("statfs".to_string()));
    }
    let block_size = stats.f_bsize as u64;
    let total_kb = stats.f_blocks.saturating_mul(block_size) / 1024;
    let free_kb = stats.f_bavail.saturating_mul(block_size) / 1024;
    Ok((total_kb.saturating_sub(free_kb), total_kb))
}

#[cfg(target_os = "windows")]
fn sample_impl() -> Result<SystemMetrics, PlatformError> {
    use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

    let usage = usage_since_last_sample(windows_cpu_ticks()?);

    let mut memory = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    unsafe { GlobalMemoryStatusEx(&mut memory) }
        .map_err(|error| PlatformError::LaunchFailed(format!("GlobalMemoryStatusEx: {error}")))?;
    let memory_total_kb = memory.ullTotalPhys / 1024;
    let memory_used_kb = memory
        .ullTotalPhys
        .saturating_sub(memory.ullAvailPhys)
        / 1024;

    let mut free_bytes: u64 = 0;
    let mut total_bytes: u64 = 0;
    let mut free_to_caller: u64 = 0;
    unsafe {
        GetDiskFreeSpaceExW(
            windows::core::w!("C:\\"),
            Some(&mut free_to_caller),
            Some(&mut total_bytes),
            Some(&mut free_bytes),
        )
    }
    .map_err(|error| PlatformError::LaunchFailed(format!("GetDiskFreeSpaceExW: {error}")))?;
    let disk_total_kb = total_bytes / 1024;
    let disk_used_kb = total_bytes.saturating_sub(free_bytes) / 1024;

    Ok(SystemMetrics {
        cpu_percent: usage.total,
        cpu_user_percent: usage.user,
        cpu_system_percent: usage.system,
        cpu_cores: core_count(),
        memory_used_kb,
        memory_total_kb,
        disk_used_kb,
        disk_total_kb,
    })
}

#[cfg(target_os = "windows")]
fn windows_cpu_ticks() -> Result<CpuTicks, PlatformError> {
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::Threading::GetSystemTimes;

    let mut idle = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }
        .map_err(|error| PlatformError::LaunchFailed(format!("GetSystemTimes: {error}")))?;

    let idle_ticks = filetime_ticks(&idle);
    let kernel_ticks = filetime_ticks(&kernel);
    let user_ticks = filetime_ticks(&user);
    Ok(CpuTicks {
        user: user_ticks,
        // The kernel time of Windows contains the idle time, so it is taken
        // out here to keep the same meaning as on macOS.
        system: kernel_ticks.saturating_sub(idle_ticks),
        idle: idle_ticks,
        nice: 0,
    })
}

#[cfg(target_os = "windows")]
fn filetime_ticks(value: &windows::Win32::Foundation::FILETIME) -> u64 {
    ((value.dwHighDateTime as u64) << 32) | value.dwLowDateTime as u64
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn sample_impl() -> Result<SystemMetrics, PlatformError> {
    Err(PlatformError::Unsupported("system.metrics".to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpu_usage_reports_the_busy_share_of_an_interval() {
        let previous = CpuTicks {
            user: 100,
            system: 50,
            idle: 850,
            nice: 0,
        };
        let current = CpuTicks {
            user: 200,
            system: 100,
            idle: 1700,
            nice: 0,
        };
        let usage = cpu_usage(previous, current);
        assert!((usage.total - 15.0).abs() < 0.01, "total was {}", usage.total);
        assert!((usage.user - 10.0).abs() < 0.01, "user was {}", usage.user);
        assert!((usage.system - 5.0).abs() < 0.01, "system was {}", usage.system);
    }

    #[test]
    fn cpu_usage_of_an_empty_interval_is_zero() {
        let usage = cpu_usage(CpuTicks::default(), CpuTicks::default());
        assert_eq!(usage.total, 0.0);
        assert_eq!(usage.user, 0.0);
        assert_eq!(usage.system, 0.0);
    }

    #[test]
    fn cpu_usage_never_goes_below_zero_when_a_counter_resets() {
        let previous = CpuTicks {
            user: 500,
            system: 0,
            idle: 0,
            nice: 0,
        };
        let current = CpuTicks {
            user: 10,
            system: 0,
            idle: 0,
            nice: 0,
        };
        let usage = cpu_usage(previous, current);
        assert_eq!(usage.total, 0.0);
    }

    #[test]
    fn memory_and_disk_percent_are_clamped_to_a_hundred() {
        assert!((memory_percent(512, 1024) - 50.0).abs() < 0.01);
        assert_eq!(memory_percent(10, 0), 0.0);
        assert_eq!(memory_percent(2048, 1024), 100.0);
        assert_eq!(disk_percent(0, 1024), 0.0);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn the_sample_of_this_machine_is_plausible() {
        let metrics = sample().expect("the machine can be read");
        assert!(metrics.cpu_cores >= 1, "cores were {}", metrics.cpu_cores);
        assert!(
            metrics.cpu_percent >= 0.0 && metrics.cpu_percent <= 100.0,
            "cpu was {}",
            metrics.cpu_percent
        );
        assert!(
            metrics.memory_total_kb > 0,
            "the machine has no memory?"
        );
        assert!(
            metrics.memory_used_kb <= metrics.memory_total_kb,
            "used {} of {}",
            metrics.memory_used_kb,
            metrics.memory_total_kb
        );
        assert!(
            metrics.disk_total_kb > 0,
            "the disk has no size?"
        );
        assert!(
            metrics.disk_used_kb <= metrics.disk_total_kb,
            "used {} of {}",
            metrics.disk_used_kb,
            metrics.disk_total_kb
        );
    }
}
