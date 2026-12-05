//! Lightweight scoped profiler for finding server hot paths.
//!
//! Enable with `PURELEGACY_PROFILE=1` (or `true`/`yes`/`on`) or `--profile`,
//! or at runtime with `/profiler on`. Coarse scopes record count/total/avg/max/p95
//! and periodic reports are logged; detailed reports can be written to file.

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const MAX_SAMPLES_PER_SCOPE: usize = 2048;

#[derive(Clone, Debug, Default)]
struct Stat {
    count: u64,
    total_ns: u64,
    max_ns: u64,
    samples: Vec<u64>,
}

impl Stat {
    fn record(&mut self, elapsed_ns: u64) {
        self.count = self.count.saturating_add(1);
        self.total_ns = self.total_ns.saturating_add(elapsed_ns);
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
    pub max_ms: f64,
    pub p95_ms: f64,
}

static ENABLED: OnceLock<AtomicBool> = OnceLock::new();
static STATS: OnceLock<Mutex<HashMap<&'static str, Stat>>> = OnceLock::new();
static REPORTING: AtomicBool = AtomicBool::new(false);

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
    let mut guard = match stats().lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    guard.clear();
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
            let p95_ms = percentile_ms(&s.samples, 0.95);
            ReportRow {
                name: name.to_string(),
                count: s.count,
                total_ms,
                avg_ms,
                max_ms,
                p95_ms,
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

pub fn log_report(window: Duration) {
    let rows = report_and_reset();
    if rows.is_empty() {
        return;
    }
    let window_ms = window.as_secs_f64() * 1000.0;
    tracing::info!(
        "Profiler ({:.1}s window): {} scopes",
        window.as_secs_f64(),
        rows.len()
    );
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
    let _ = write_report_file_tuples(&rows);
}

pub fn write_report_file(rows: &[(String, u64, f64, f64, f64, f64)]) -> std::io::Result<PathBuf> {
    write_report_file_tuples(rows)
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
