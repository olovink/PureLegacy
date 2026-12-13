//! Cross-platform system metrics for the profiler: process + system memory,
//! CPU load, thread count, uptime. Best-effort; missing values are `None`.
//!
//! - **Linux/Android**: `/proc/self/*` and `/proc/*`.
//! - **Windows**: `kernel32` + `psapi` FFI (no extra crate).
//! - **macOS/other Unix**: memory/uptime best-effort, CPU `None` where unknown.

use std::sync::Mutex;
use std::sync::OnceLock;
use std::time::Instant;

/// A point-in-time snapshot of resource usage.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemMetrics {
    /// Process resident set size in bytes.
    pub memory_rss_bytes: Option<u64>,
    /// Process peak resident set size in bytes.
    pub memory_peak_bytes: Option<u64>,
    /// Process virtual memory size in bytes.
    pub memory_virtual_bytes: Option<u64>,
    /// Total physical system memory in bytes.
    pub system_memory_total_bytes: Option<u64>,
    /// Available physical system memory in bytes.
    pub system_memory_available_bytes: Option<u64>,
    /// Process CPU usage % since the previous sample (100% == one full core).
    pub process_cpu_percent: Option<f64>,
    /// Whole-system CPU usage % since the previous sample (0..100).
    pub system_cpu_percent: Option<f64>,
    /// Number of OS threads in this process.
    pub thread_count: Option<u64>,
    /// Seconds since process start.
    pub process_uptime_secs: Option<f64>,
}

#[derive(Clone, Copy, Default)]
struct CpuTimes {
    /// Process user+kernel CPU, nanoseconds.
    process_ns: u128,
    /// Whole system idle, nanoseconds.
    system_idle_ns: u128,
    /// Whole system busy (user+kernel, excl. idle), nanoseconds.
    system_busy_ns: u128,
    /// Wall time, nanoseconds.
    wall_ns: u128,
}

struct CpuState {
    prev: Option<CpuTimes>,
    start: Instant,
}

static CPU_STATE: OnceLock<Mutex<CpuState>> = OnceLock::new();

fn cpu_state() -> &'static Mutex<CpuState> {
    CPU_STATE.get_or_init(|| {
        Mutex::new(CpuState {
            prev: None,
            start: Instant::now(),
        })
    })
}

/// Reset CPU delta baselines (called by `profiler::reset`).
pub fn reset_cpu() {
    if let Some(m) = CPU_STATE.get() {
        if let Ok(mut s) = m.lock() {
            s.prev = None;
        }
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    match m.lock() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    }
}

/// Sample current system metrics. CPU percentages are computed relative to the
/// previous `sample()` call; the first call returns `None` for CPU.
pub fn sample() -> SystemMetrics {
    let mut m = platform_memory();
    if let Some(t) = platform_thread_count() {
        m.thread_count = Some(t);
    }
    m.process_uptime_secs = Some(process_uptime_secs());
    let cur = platform_cpu_times();
    let mut state = lock(cpu_state());
    let wall_ns = state.start.elapsed().as_nanos();

    let cur = CpuTimes {
        process_ns: cur.process_ns,
        system_idle_ns: cur.system_idle_ns,
        system_busy_ns: cur.system_busy_ns,
        wall_ns,
    };

    if let Some(prev) = state.prev {
        let d_wall = cur.wall_ns.saturating_sub(prev.wall_ns);
        let d_proc = cur.process_ns.saturating_sub(prev.process_ns);
        if d_wall > 0 {
            m.process_cpu_percent = Some((d_proc as f64 / d_wall as f64) * 100.0);
        }
        let d_busy = cur.system_busy_ns.saturating_sub(prev.system_busy_ns);
        let d_idle = cur.system_idle_ns.saturating_sub(prev.system_idle_ns);
        let total = d_busy + d_idle;
        if total > 0 {
            m.system_cpu_percent = Some((d_busy as f64 / total as f64) * 100.0);
        }
    }
    state.prev = Some(cur);
    m
}

fn process_uptime_secs() -> f64 {
    lock(cpu_state()).start.elapsed().as_secs_f64()
}

#[cfg(target_os = "linux")]
fn platform_memory() -> SystemMetrics {
    let mut m = SystemMetrics::default();
    if let Ok(status) = std::fs::read_to_string("/proc/self/status") {
        for line in status.lines() {
            if let Some(rest) = line.strip_prefix("VmRSS:") {
                m.memory_rss_bytes = parse_kib(rest);
            } else if let Some(rest) = line.strip_prefix("VmHWM:") {
                m.memory_peak_bytes = parse_kib(rest);
            } else if let Some(rest) = line.strip_prefix("VmSize:") {
                m.memory_virtual_bytes = parse_kib(rest);
            } else if let Some(rest) = line.strip_prefix("Threads:") {
                m.thread_count = rest.trim().parse::<u64>().ok();
            }
        }
    }
    if let Ok(meminfo) = std::fs::read_to_string("/proc/meminfo") {
        for line in meminfo.lines() {
            if let Some(rest) = line.strip_prefix("MemTotal:") {
                m.system_memory_total_bytes = parse_kib(rest);
            } else if let Some(rest) = line.strip_prefix("MemAvailable:") {
                m.system_memory_available_bytes = parse_kib(rest);
            }
        }
    }
    m
}

#[cfg(target_os = "linux")]
fn parse_kib(rest: &str) -> Option<u64> {
    rest.split_whitespace()
        .next()
        .and_then(|n| n.parse::<u64>().ok())
        .map(|kib| kib.saturating_mul(1024))
}

#[cfg(target_os = "linux")]
fn platform_cpu_times() -> CpuTimes {
    let mut out = CpuTimes::default();
    // process: /proc/self/stat fields utime(14) + stime(15), in clock ticks.
    if let Ok(stat) = std::fs::read_to_string("/proc/self/stat") {
        // comm may contain spaces inside parentheses; split after last ')'.
        if let Some(after) = stat.rfind(')').map(|i| &stat[i + 1..]) {
            let fields: Vec<&str> = after.split_whitespace().collect();
            // after ')' the first field is state(3); utime=14, stime=15 overall.
            let utime = fields
                .get(11)
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(0);
            let stime = fields
                .get(12)
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(0);
            let ticks = (utime + stime) as u128;
            out.process_ns = ticks * (1_000_000_000u128 / clock_ticks_per_sec());
        }
    }
    // system: first "cpu" aggregate line.
    if let Ok(stat) = std::fs::read_to_string("/proc/stat") {
        if let Some(line) = stat.lines().next() {
            let nums: Vec<u128> = line
                .split_whitespace()
                .skip(1)
                .filter_map(|s| s.parse::<u128>().ok())
                .collect();
            // user nice system idle iowait irq softirq steal guest guest_nice
            let get = |i: usize| nums.get(i).copied().unwrap_or(0);
            let idle = get(3) + get(4); // idle + iowait
            let busy: u128 = nums.iter().sum::<u128>().saturating_sub(idle);
            let ticks = clock_ticks_per_sec();
            let ns_per_tick = 1_000_000_000u128 / ticks;
            out.system_idle_ns = idle * ns_per_tick;
            out.system_busy_ns = busy * ns_per_tick;
        }
    }
    out
}

#[cfg(target_os = "linux")]
fn clock_ticks_per_sec() -> u128 {
    // _SC_CLK_TCK; virtually always 100. Read once.
    static TICKS: OnceLock<u128> = OnceLock::new();
    *TICKS.get_or_init(|| 100)
}

#[cfg(target_os = "linux")]
fn platform_thread_count() -> Option<u64> {
    None // filled from /proc/self/status Threads
}

// ---------------- Windows ----------------
#[cfg(windows)]
mod win {
    pub type FileTime = [u32; 2]; // dwLowDateTime, dwHighDateTime (100ns units)

    #[repr(C)]
    #[derive(Default)]
    pub struct ProcessMemoryCounters {
        pub cb: u32,
        pub page_fault_count: u32,
        pub peak_working_set_size: usize,
        pub working_set_size: usize,
        pub quota_peak_paged_pool_usage: usize,
        pub quota_paged_pool_usage: usize,
        pub quota_peak_non_paged_pool_usage: usize,
        pub quota_non_paged_pool_usage: usize,
        pub pagefile_usage: usize,
        pub peak_pagefile_usage: usize,
    }

    #[repr(C)]
    #[derive(Default)]
    pub struct MemoryStatusEx {
        pub length: u32,
        pub memory_load: u32,
        pub total_phys: u64,
        pub avail_phys: u64,
        pub total_page_file: u64,
        pub avail_page_file: u64,
        pub total_virtual: u64,
        pub avail_virtual: u64,
        pub avail_extended_virtual: u64,
    }

    extern "system" {
        pub fn GetCurrentProcess() -> *mut core::ffi::c_void;
    }

    #[link(name = "kernel32")]
    extern "system" {
        pub fn GetProcessTimes(
            process: *mut core::ffi::c_void,
            creation: *mut FileTime,
            exit: *mut FileTime,
            kernel: *mut FileTime,
            user: *mut FileTime,
        ) -> i32;
        pub fn GetSystemTimes(
            idle: *mut FileTime,
            kernel: *mut FileTime,
            user: *mut FileTime,
        ) -> i32;
        pub fn GlobalMemoryStatusEx(status: *mut MemoryStatusEx) -> i32;
    }

    #[link(name = "psapi")]
    extern "system" {
        pub fn GetProcessMemoryInfo(
            process: *mut core::ffi::c_void,
            counters: *mut ProcessMemoryCounters,
            cb: u32,
        ) -> i32;
    }

    pub fn filetime_to_u128(ft: FileTime) -> u128 {
        ((ft[1] as u128) << 32) | (ft[0] as u128)
    }
}

#[cfg(windows)]
fn platform_memory() -> SystemMetrics {
    let mut m = SystemMetrics::default();
    unsafe {
        let mut counters = win::ProcessMemoryCounters {
            cb: std::mem::size_of::<win::ProcessMemoryCounters>() as u32,
            ..Default::default()
        };
        if win::GetProcessMemoryInfo(win::GetCurrentProcess(), &mut counters, counters.cb) != 0 {
            m.memory_rss_bytes = Some(counters.working_set_size as u64);
            m.memory_peak_bytes = Some(counters.peak_working_set_size as u64);
            m.memory_virtual_bytes = Some(counters.pagefile_usage as u64);
        }
        let mut status = win::MemoryStatusEx {
            length: std::mem::size_of::<win::MemoryStatusEx>() as u32,
            ..Default::default()
        };
        if win::GlobalMemoryStatusEx(&mut status) != 0 {
            m.system_memory_total_bytes = Some(status.total_phys);
            m.system_memory_available_bytes = Some(status.avail_phys);
        }
    }
    m
}

#[cfg(windows)]
fn platform_cpu_times() -> CpuTimes {
    let mut out = CpuTimes::default();
    unsafe {
        let mut creation: win::FileTime = [0; 2];
        let mut exit: win::FileTime = [0; 2];
        let mut kernel: win::FileTime = [0; 2];
        let mut user: win::FileTime = [0; 2];
        if win::GetProcessTimes(
            win::GetCurrentProcess(),
            &mut creation,
            &mut exit,
            &mut kernel,
            &mut user,
        ) != 0
        {
            // FILETIME is in 100ns units.
            out.process_ns = (win::filetime_to_u128(kernel) + win::filetime_to_u128(user)) * 100;
        }
        let mut idle: win::FileTime = [0; 2];
        let mut sys_kernel: win::FileTime = [0; 2];
        let mut sys_user: win::FileTime = [0; 2];
        if win::GetSystemTimes(&mut idle, &mut sys_kernel, &mut sys_user) != 0 {
            let idle_ns = win::filetime_to_u128(idle) * 100;
            // On Windows, system kernel time INCLUDES idle time.
            let kernel_ns = win::filetime_to_u128(sys_kernel) * 100;
            let user_ns = win::filetime_to_u128(sys_user) * 100;
            let total = kernel_ns + user_ns;
            out.system_idle_ns = idle_ns;
            out.system_busy_ns = total.saturating_sub(idle_ns);
        }
    }
    out
}

#[cfg(windows)]
fn platform_thread_count() -> Option<u64> {
    // Approximate via Toolhelp32 snapshot would need more FFI; skip.
    None
}

// ---------------- other Unix (macOS, BSD) ----------------
#[cfg(all(not(target_os = "linux"), not(windows)))]
fn platform_memory() -> SystemMetrics {
    SystemMetrics::default()
}

#[cfg(all(not(target_os = "linux"), not(windows)))]
fn platform_cpu_times() -> CpuTimes {
    CpuTimes::default()
}

#[cfg(all(not(target_os = "linux"), not(windows)))]
fn platform_thread_count() -> Option<u64> {
    None
}
