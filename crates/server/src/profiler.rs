//! Strong scoped profiler for finding server hot paths.
//!
//! Enable with `PURELEGACY_PROFILE=1` (or `true`/`yes`/`on`) or `--profile`,
//! or at runtime with `/profiler on`.
//!
//! Three kinds of telemetry are collected per reporting window:
//! - **timing scopes** (`scope`): count/total/avg/max/p95 in ms;
//! - **counters** (`counter`/`count`): monotonic event + byte tallies;
//! - **gauges** (`gauge`): latest sampled value (ping, tps, memory, cpu, ...).
//!
//! Every periodic `log_report` also samples **system metrics** (process +
//! system memory, process CPU %, thread count) from `sysmetrics`. Periodic
//! reports are logged; detailed reports can be written to file.

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

pub mod sysmetrics;
pub use sysmetrics::SystemMetrics;

const MAX_SAMPLES_PER_SCOPE: usize = 2048;

#[derive(Clone, Debug, Default)]
struct Stat {
    count: u64,
    total_ns: u64,
    max_ns: u64,
    min_ns: u64,
    samples: Vec<u64>,
}

impl Stat {
    fn record(&mut self, elapsed_ns: u64) {
        self.count = self.count.saturating_add(1);
        self.total_ns = self.total_ns.saturating_add(elapsed_ns);
        if self.count == 1 || elapsed_ns < self.min_ns {
            self.min_ns = elapsed_ns;
        }
        if elapsed_ns > self.max_ns {
            self.max_ns = elapsed_ns;
        }
        if self.samples.len() < MAX_SAMPLES_PER_SCOPE {
            self.samples.push(elapsed_ns);
        } else {
            // Reservoir-ish replacement: keep recent distribution cheap.
            let idx = (self.count as usize) % MAX_SAMPLES_PER_SCOPE;
            self.samples[idx] = elapsed_ns;
        }
    }
}

#[derive(Clone, Debug)]
pub struct ReportRow {
    pub name: String,
    pub count: u64,
    pub total_ms: f64,
    pub avg_ms: f64,
    pub min_ms: f64,
    pub p50_ms: f64,
    pub p95_ms: f64,
    pub p99_ms: f64,
    pub max_ms: f64,
}

static ENABLED: OnceLock<AtomicBool> = OnceLock::new();
static STATS: OnceLock<Mutex<HashMap<&'static str, Stat>>> = OnceLock::new();
static COUNTERS: OnceLock<Mutex<HashMap<&'static str, u64>>> = OnceLock::new();
static GAUGES: OnceLock<Mutex<HashMap<&'static str, f64>>> = OnceLock::new();
static REPORTING: AtomicBool = AtomicBool::new(false);

fn counters() -> &'static Mutex<HashMap<&'static str, u64>> {
    COUNTERS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn gauges() -> &'static Mutex<HashMap<&'static str, f64>> {
    GAUGES.get_or_init(|| Mutex::new(HashMap::new()))
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    match m.lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    }
}

fn enabled_flag() -> &'static AtomicBool {
    ENABLED.get_or_init(|| {
        let on = std::env::var("PURELEGACY_PROFILE")
            .map(|v| matches!(v.as_str(), "1" | "true" | "yes" | "on"))
            .unwrap_or(false);
        AtomicBool::new(on)
    })
}

fn stats() -> &'static Mutex<HashMap<&'static str, Stat>> {
    STATS.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn enabled() -> bool {
    enabled_flag().load(Ordering::Relaxed)
}

pub fn set_enabled(on: bool) {
    enabled_flag().store(on, Ordering::Relaxed);
}

pub fn reset() {
    lock(stats()).clear();
    lock(counters()).clear();
    lock(gauges()).clear();
    sysmetrics::reset_cpu();
}

/// Add `n` to a cumulative counter (events, bytes, packets, chunks...).
pub fn counter(name: &'static str, n: u64) {
    if !enabled() {
        return;
    }
    let mut g = lock(counters());
    let cur = g.entry(name).or_insert(0);
    *cur = cur.saturating_add(n);
}

/// Convenience: increment a counter by one.
pub fn count(name: &'static str) {
    counter(name, 1);
}

/// Set the latest value of a gauge (ping, tps, memory, cpu, queue depth...).
pub fn gauge(name: &'static str, value: f64) {
    if !enabled() {
        return;
    }
    lock(gauges()).insert(name, value);
}

/// Record a single timing observation (nanoseconds) under `name`.
pub fn record_timing(name: &'static str, elapsed_ns: u64) {
    if !enabled() {
        return;
    }
    lock(stats()).entry(name).or_default().record(elapsed_ns);
}

/// Counters snapshot for the current window (not auto-reset).
pub fn counters_snapshot() -> Vec<(String, u64)> {
    let mut v: Vec<(String, u64)> = lock(counters())
        .iter()
        .map(|(k, v)| (k.to_string(), *v))
        .collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    v
}

/// Gauges snapshot for the current window (not auto-reset).
pub fn gauges_snapshot() -> Vec<(String, f64)> {
    let mut v: Vec<(String, f64)> = lock(gauges())
        .iter()
        .map(|(k, v)| (k.to_string(), *v))
        .collect();
    v.sort_by(|a, b| a.0.cmp(&b.0));
    v
}

/// System/process metrics sampled on demand.
pub fn system_metrics() -> sysmetrics::SystemMetrics {
    sysmetrics::sample()
}

pub struct Scope {
    name: &'static str,
    start: Instant,
    active: bool,
}

impl Scope {
    #[inline]
    fn new(name: &'static str) -> Self {
        let active = enabled();
        Self {
            name,
            start: Instant::now(),
            active,
        }
    }
}

impl Drop for Scope {
    #[inline]
    fn drop(&mut self) {
        if !self.active {
            return;
        }
        let elapsed_ns = self.start.elapsed().as_nanos() as u64;
        // Avoid synchronous log writes from hot paths. Aggregated reports
        // retain max/p95 timing without producing one warning per slow tick.
        let mut guard = match stats().lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        let entry = guard.entry(self.name).or_default();
        entry.record(elapsed_ns);
    }
}

/// Record `elapsed` as a scoped timing observation (no Drop guard needed).
#[inline]
pub fn timing(name: &'static str, elapsed: Duration) {
    record_timing(name, elapsed.as_nanos() as u64);
}

#[inline]
pub fn scope(name: &'static str) -> Scope {
    Scope::new(name)
}

fn percentile_ms(samples: &[u64], pct: f64) -> f64 {
    if samples.is_empty() {
        return 0.0;
    }
    let mut v = samples.to_vec();
    v.sort_unstable();
    let idx = ((v.len() - 1) as f64 * pct).round() as usize;
    v[idx.min(v.len() - 1)] as f64 / 1_000_000.0
}

fn rows_from_snapshot(snapshot: HashMap<&'static str, Stat>) -> Vec<ReportRow> {
    let mut rows: Vec<ReportRow> = snapshot
        .into_iter()
        .map(|(name, s)| {
            let total_ms = s.total_ns as f64 / 1_000_000.0;
            let avg_ms = if s.count == 0 {
                0.0
            } else {
                total_ms / s.count as f64
            };
            let max_ms = s.max_ns as f64 / 1_000_000.0;
            let min_ms = if s.count == 0 {
                0.0
            } else {
                s.min_ns as f64 / 1_000_000.0
            };
            let p50_ms = percentile_ms(&s.samples, 0.50);
            let p95_ms = percentile_ms(&s.samples, 0.95);
            let p99_ms = percentile_ms(&s.samples, 0.99);
            ReportRow {
                name: name.to_string(),
                count: s.count,
                total_ms,
                avg_ms,
                min_ms,
                p50_ms,
                max_ms,
                p95_ms,
                p99_ms,
            }
        })
        .collect();
    rows.sort_by(|a, b| {
        b.total_ms
            .partial_cmp(&a.total_ms)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    rows
}

pub fn snapshot() -> Vec<(String, u64, f64, f64, f64, f64)> {
    if !enabled() {
        return Vec::new();
    }
    let guard = match stats().lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    let rows = rows_from_snapshot(guard.clone());
    rows.into_iter()
        .map(|r| (r.name, r.count, r.total_ms, r.avg_ms, r.max_ms, r.p95_ms))
        .collect()
}

/// Clone of every timing scope without clearing (for a "strong" full dump).
pub fn snapshot_rows() -> Vec<ReportRow> {
    let guard = lock(stats());
    rows_from_snapshot(guard.clone())
}

pub fn report_and_reset() -> Vec<(String, u64, f64, f64, f64, f64)> {
    if !enabled() {
        return Vec::new();
    }
    if REPORTING
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return Vec::new();
    }
    let snapshot_map = {
        let mut guard = match stats().lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        let snap = guard.clone();
        guard.clear();
        snap
    };
    REPORTING.store(false, Ordering::Release);
    let rows = rows_from_snapshot(snapshot_map);
    rows.into_iter()
        .map(|r| (r.name, r.count, r.total_ms, r.avg_ms, r.max_ms, r.p95_ms))
        .collect()
}

/// Counters + gauges + system metrics without clearing anything.
pub struct SystemSnapshot {
    pub metrics: sysmetrics::SystemMetrics,
    pub counters: Vec<(String, u64)>,
    pub gauges: Vec<(String, f64)>,
}

pub fn system_snapshot() -> SystemSnapshot {
    SystemSnapshot {
        metrics: sysmetrics::sample(),
        counters: counters_snapshot(),
        gauges: gauges_snapshot(),
    }
}

pub fn log_report(window: Duration) {
    let rows = report_and_reset();
    if !enabled() {
        return;
    }
    let window_ms = window.as_secs_f64() * 1000.0;

    // System metrics sampled at report time.
    let sys = sysmetrics::sample();
    // Counters for this window (drain them) and current gauges.
    let counters_now = {
        let mut g = lock(counters());
        let v: Vec<(String, u64)> = g.iter().map(|(k, v)| (k.to_string(), *v)).collect();
        g.clear();
        v
    };
    let gauges_now = gauges_snapshot();

    if rows.is_empty() && counters_now.is_empty() && gauges_now.is_empty() {
        // Still emit system metrics so memory/cpu are visible even when idle.
    } else {
        tracing::info!(
            "Profiler ({:.1}s window): {} scopes",
            window.as_secs_f64(),
            rows.len()
        );
    }

    for (name, count, total_ms, avg_ms, max_ms, p95_ms) in rows.iter().take(25) {
        let pct = if window_ms > 0.0 {
            (*total_ms / window_ms) * 100.0
        } else {
            0.0
        };
        tracing::info!(
            "  prof {name}: count={count} total={total_ms:.2}ms ({pct:.2}%) avg={avg_ms:.3}ms p95={p95_ms:.3}ms max={max_ms:.3}ms"
        );
    }

    tracing::info!(
        "  system: cpu_process={}% cpu_system={}% mem_rss={} mem_peak={} mem_total={} mem_avail={} threads={} uptime={}",
        fmt_opt(sys.process_cpu_percent, "{:.1}"),
        fmt_opt(sys.system_cpu_percent, "{:.1}"),
        fmt_bytes(sys.memory_rss_bytes),
        fmt_bytes(sys.memory_peak_bytes),
        fmt_bytes(sys.system_memory_total_bytes),
        fmt_bytes(sys.system_memory_available_bytes),
        sys.thread_count.map(|t| t.to_string()).unwrap_or_else(|| "n/a".to_string()),
        fmt_secs(sys.process_uptime_secs),
    );

    let mut counters_sorted = counters_now;
    counters_sorted.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    for (name, n) in counters_sorted.iter().take(25) {
        let rate = if window.as_secs_f64() > 0.0 {
            *n as f64 / window.as_secs_f64()
        } else {
            0.0
        };
        tracing::info!("  count {name}: total={n} rate={rate:.1}/s");
    }

    for (name, value) in gauges_now.iter().take(40) {
        tracing::info!("  gauge {name}: {value:.3}");
    }

    let _ = write_report_file_tuples(&rows);
}

fn fmt_opt(v: Option<f64>, fmt: &str) -> String {
    match v {
        Some(x) => {
            // `fmt` only ever carries a numeric placeholder; keep it simple.
            let _ = fmt;
            format!("{x:.1}")
        }
        None => "n/a".to_string(),
    }
}

fn fmt_bytes(v: Option<u64>) -> String {
    match v {
        Some(b) => {
            const KB: f64 = 1024.0;
            const MB: f64 = 1024.0 * 1024.0;
            const GB: f64 = 1024.0 * 1024.0 * 1024.0;
            let b = b as f64;
            if b >= GB {
                format!("{:.2}GB", b / GB)
            } else if b >= MB {
                format!("{:.2}MB", b / MB)
            } else if b >= KB {
                format!("{:.1}KB", b / KB)
            } else {
                format!("{b:.0}B")
            }
        }
        None => "n/a".to_string(),
    }
}

fn fmt_secs(v: Option<f64>) -> String {
    match v {
        Some(s) => format!("{s:.0}s"),
        None => "n/a".to_string(),
    }
}

pub fn write_report_file(rows: &[(String, u64, f64, f64, f64, f64)]) -> std::io::Result<PathBuf> {
    write_report_file_tuples(rows)
}

/// Write a complete report: timing scopes (rich percentiles) + counters +
/// gauges + system metrics. `logs/profiler-full.txt`.
///
/// Separate from `logs/profiler-latest.txt` (periodic 6-column scope dump and
/// `write_report_file`) so a periodic `log_report` can't clobber this.
pub fn write_full_report() -> std::io::Result<PathBuf> {
    let path = PathBuf::from("logs/profiler-full.txt");
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut out = String::new();

    out.push_str(
        "# scopes\nname\tcount\ttotal_ms\tavg_ms\tmin_ms\tp50_ms\tp95_ms\tp99_ms\tmax_ms\n",
    );
    for r in snapshot_rows() {
        out.push_str(&format!(
            "{}\t{}\t{:.3}\t{:.3}\t{:.3}\t{:.3}\t{:.3}\t{:.3}\t{:.3}\n",
            r.name, r.count, r.total_ms, r.avg_ms, r.min_ms, r.p50_ms, r.p95_ms, r.p99_ms, r.max_ms
        ));
    }

    out.push_str("\n# counters\nname\ttotal\n");
    for (name, total) in counters_snapshot() {
        out.push_str(&format!("{name}\t{total}\n"));
    }

    out.push_str("\n# gauges\nname\tvalue\n");
    for (name, value) in gauges_snapshot() {
        out.push_str(&format!("{name}\t{value:.4}\n"));
    }

    let sys = sysmetrics::sample();
    out.push_str("\n# system\nkey\tvalue\n");
    out.push_str(&format!(
        "memory_rss_bytes\t{}\n",
        opt_u64(sys.memory_rss_bytes)
    ));
    out.push_str(&format!(
        "memory_peak_bytes\t{}\n",
        opt_u64(sys.memory_peak_bytes)
    ));
    out.push_str(&format!(
        "memory_virtual_bytes\t{}\n",
        opt_u64(sys.memory_virtual_bytes)
    ));
    out.push_str(&format!(
        "system_memory_total_bytes\t{}\n",
        opt_u64(sys.system_memory_total_bytes)
    ));
    out.push_str(&format!(
        "system_memory_available_bytes\t{}\n",
        opt_u64(sys.system_memory_available_bytes)
    ));
    out.push_str(&format!(
        "process_cpu_percent\t{}\n",
        opt_f64(sys.process_cpu_percent)
    ));
    out.push_str(&format!(
        "system_cpu_percent\t{}\n",
        opt_f64(sys.system_cpu_percent)
    ));
    out.push_str(&format!("thread_count\t{}\n", opt_u64(sys.thread_count)));
    out.push_str(&format!(
        "process_uptime_secs\t{}\n",
        opt_f64(sys.process_uptime_secs)
    ));

    fs::write(&path, out)?;
    Ok(path)
}

fn opt_u64(v: Option<u64>) -> String {
    v.map(|x| x.to_string())
        .unwrap_or_else(|| "n/a".to_string())
}

fn opt_f64(v: Option<f64>) -> String {
    v.map(|x| format!("{x:.3}"))
        .unwrap_or_else(|| "n/a".to_string())
}

fn write_report_file_tuples(
    rows: &[(String, u64, f64, f64, f64, f64)],
) -> std::io::Result<PathBuf> {
    let path = PathBuf::from("logs/profiler-latest.txt");
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut out = String::new();
    out.push_str("name\tcount\ttotal_ms\tavg_ms\tp95_ms\tmax_ms\n");
    for (name, count, total_ms, avg_ms, max_ms, p95_ms) in rows {
        out.push_str(&format!(
            "{name}\t{count}\t{total_ms:.3}\t{avg_ms:.3}\t{p95_ms:.3}\t{max_ms:.3}\n"
        ));
    }
    fs::write(&path, out)?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counters_and_gauges_are_collected_when_enabled() {
        set_enabled(true);
        reset();
        counter("net.packets_sent", 3);
        counter("net.packets_sent", 2);
        count("chunks.serialized");
        gauge("net.avg_ping_ms", 12.5);
        record_timing("world.chunk_data", 1_000_000);
        timing("world.chunk_data", Duration::from_millis(3));

        let counters = counters_snapshot();
        assert!(counters
            .iter()
            .any(|(k, v)| k == "net.packets_sent" && *v == 5));
        assert!(counters
            .iter()
            .any(|(k, v)| k == "chunks.serialized" && *v == 1));

        let gauges = gauges_snapshot();
        assert!(gauges
            .iter()
            .any(|(k, v)| k == "net.avg_ping_ms" && (*v - 12.5).abs() < 1e-9));

        let rows = snapshot_rows();
        let row = rows.iter().find(|r| r.name == "world.chunk_data").unwrap();
        assert_eq!(row.count, 2);
        assert!((row.total_ms - 4.0).abs() < 0.01);
        assert!((row.max_ms - 3.0).abs() < 0.01);

        // Sampling system metrics never panics.
        let _ = system_metrics();

        let snap = system_snapshot();
        assert!(snap.counters.iter().any(|(k, _)| k == "net.packets_sent"));

        // Disabled profiler drops everything.
        set_enabled(false);
        reset();
        counter("x", 1);
        gauge("y", 1.0);
        record_timing("z", 1);
        assert!(counters_snapshot().is_empty());
        assert!(gauges_snapshot().is_empty());
        assert!(snapshot_rows().is_empty());
        set_enabled(true);
    }
}
