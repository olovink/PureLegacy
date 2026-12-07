//! Server logging: filtered `tracing` events, interactive console output,
//! non-blocking file writes and compressed startup rotation.

use std::io::{self, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender, TrySendError};
use std::sync::Arc;
use std::thread::JoinHandle;
use tracing_subscriber::fmt::format::Writer;
use tracing_subscriber::fmt::{FmtContext, FormatEvent, FormatFields};
use tracing_subscriber::registry::LookupSpan;

const LOG_QUEUE_CAPACITY: usize = 8192;

#[derive(Clone, Copy)]
struct FormatOptions {
    timestamp: bool,
    target: bool,
    threads: bool,
    thread_ids: bool,
    color: bool,
}

impl<S, N> FormatEvent<S, N> for FormatOptions
where
    S: tracing::Subscriber + for<'a> LookupSpan<'a>,
    N: for<'a> FormatFields<'a> + 'static,
{
    fn format_event(
        &self,
        context: &FmtContext<'_, S, N>,
        mut writer: Writer<'_>,
        event: &tracing::Event<'_>,
    ) -> std::fmt::Result {
        if self.timestamp {
            write!(
                writer,
                "{} ",
                chrono::Local::now().format("%Y-%m-%d %H:%M:%S%.3f")
            )?;
        }

        let level = *event.metadata().level();
        let (style, reset) = if self.color {
            match level {
                tracing::Level::ERROR => ("\x1b[1;31m", "\x1b[0m"),
                tracing::Level::WARN => ("\x1b[1;33m", "\x1b[0m"),
                tracing::Level::INFO => ("\x1b[32m", "\x1b[0m"),
                tracing::Level::DEBUG => ("\x1b[36m", "\x1b[0m"),
                tracing::Level::TRACE => ("\x1b[90m", "\x1b[0m"),
            }
        } else {
            ("", "")
        };
        write!(writer, "{style}[{level}]{reset}")?;

        let current = std::thread::current();
        if self.threads {
            if let Some(name) = current.name() {
                write!(writer, " [{name}]")?;
            }
        }
        if self.thread_ids {
            write!(writer, " [{:?}]", current.id())?;
        }
        if self.target {
            write!(writer, " [{}]", event.metadata().target())?;
        }
        write!(writer, " ")?;

        context
            .field_format()
            .format_fields(writer.by_ref(), event)?;
        writeln!(writer)
    }
}

enum LogMessage {
    Line(Vec<u8>),
    Console(String),
    Flush(mpsc::SyncSender<()>),
    Shutdown(mpsc::SyncSender<()>),
}

#[derive(Clone)]
struct LogRouter {
    tx: SyncSender<LogMessage>,
    dropped: Arc<AtomicU64>,
}

struct EventBuffer {
    router: LogRouter,
    bytes: Vec<u8>,
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for LogRouter {
    type Writer = EventBuffer;

    fn make_writer(&'a self) -> Self::Writer {
        EventBuffer {
            router: self.clone(),
            bytes: Vec::with_capacity(256),
        }
    }
}

impl Write for EventBuffer {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.bytes.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        if self.bytes.is_empty() {
            return Ok(());
        }

        let mut start = 0;
        for index in 0..self.bytes.len() {
            if self.bytes[index] == b'\n' {
                self.router.send_line(self.bytes[start..=index].to_vec());
                start = index + 1;
            }
        }
        if start < self.bytes.len() {
            self.router.send_line(self.bytes[start..].to_vec());
        }
        self.bytes.clear();
        Ok(())
    }
}

impl Drop for EventBuffer {
    fn drop(&mut self) {
        let _ = self.flush();
    }
}

impl LogRouter {
    fn send_line(&self, line: Vec<u8>) {
        match self.tx.try_send(LogMessage::Line(line)) {
            Ok(()) => {}
            Err(TrySendError::Full(_)) => {
                self.dropped.fetch_add(1, Ordering::Relaxed);
            }
            Err(TrySendError::Disconnected(_)) => {
                eprintln!("[PureLegacy logger] output worker stopped; log line was lost");
            }
        }
    }
}

/// Owns the logger worker and drains its queue during normal shutdown.
pub struct LoggerGuard {
    tx: SyncSender<LogMessage>,
    worker: Option<JoinHandle<()>>,
    file_enabled: bool,
    stopped: bool,
}

impl LoggerGuard {
    pub fn file_enabled(&self) -> bool {
        self.file_enabled
    }

    /// Console command output bypasses the severity filter, but goes through
    /// the same formatter and output sinks as tracing events.
    pub fn console_message(&self, message: &str) {
        for line in message.lines().filter(|line| !line.is_empty()) {
            if self.tx.send(LogMessage::Console(line.to_string())).is_err() {
                eprintln!("[PureLegacy logger] output worker stopped; console output was lost");
                break;
            }
        }
    }

    pub fn flush(&self) {
        let (tx, rx) = mpsc::sync_channel(0);
        if self.tx.send(LogMessage::Flush(tx)).is_ok() {
            let _ = rx.recv();
        }
    }

    pub fn shutdown(&mut self) {
        if self.stopped {
            return;
        }
        self.stopped = true;

        let (tx, rx) = mpsc::sync_channel(0);
        if self.tx.send(LogMessage::Shutdown(tx)).is_ok() {
            let _ = rx.recv();
        }
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

impl Drop for LoggerGuard {
    fn drop(&mut self) {
        self.shutdown();
    }
}

struct Output {
    console: bool,
    printer: Option<Box<dyn rustyline::ExternalPrinter + Send>>,
    stdout: io::Stdout,
    file: Option<std::io::BufWriter<std::fs::File>>,
    color: bool,
    timestamp: bool,
}

impl Output {
    fn write(&mut self, line: &[u8], dropped: &AtomicU64) {
        let lost = dropped.swap(0, Ordering::Relaxed);
        if lost > 0 {
            let warning =
                format!("[PureLegacy logger] dropped {lost} log event(s): output queue was full\n");
            self.write_raw(warning.as_bytes());
        }
        self.write_raw(line);
        // Keep diagnostics visible in the live file while isolating this I/O
        // latency on the logger worker instead of the server tick thread.
        self.flush_file();
    }

    fn write_console_message(&mut self, message: &str, dropped: &AtomicU64) {
        let lost = dropped.swap(0, Ordering::Relaxed);
        if lost > 0 {
            self.write_raw(
                format!("[PureLegacy logger] dropped {lost} log event(s): output queue was full\n")
                    .as_bytes(),
            );
        }

        let mut formatted = String::with_capacity(message.len() + 40);
        if self.timestamp {
            formatted.push_str(
                &chrono::Local::now()
                    .format("%Y-%m-%d %H:%M:%S%.3f")
                    .to_string(),
            );
            formatted.push(' ');
        }
        if self.color {
            formatted.push_str("\x1b[32m[INFO]\x1b[0m ");
        } else {
            formatted.push_str("[INFO] ");
        }
        formatted.push_str(message);
        formatted.push('\n');
        let console = self.console;
        self.console = true;
        self.write_raw(formatted.as_bytes());
        self.console = console;
        self.flush_file();
    }

    fn write_raw(&mut self, line: &[u8]) {
        let mut printed = false;
        if self.console {
            if let Some(printer) = self.printer.as_mut() {
                if printer
                    .print(String::from_utf8_lossy(line).into_owned())
                    .is_err()
                {
                    self.printer = None;
                } else {
                    printed = true;
                }
            }
            if !printed {
                let mut stdout = self.stdout.lock();
                if let Err(error) = stdout.write_all(line).and_then(|_| stdout.flush()) {
                    eprintln!("[PureLegacy logger] failed to write stdout: {error}");
                }
            }
        }

        if let Some(file) = self.file.as_mut() {
            let clean = strip_ansi(&String::from_utf8_lossy(line));
            if let Err(error) = file.write_all(clean.as_bytes()) {
                eprintln!("[PureLegacy logger] failed to write log file: {error}");
                self.file = None;
            }
        }
    }

    fn flush_file(&mut self) {
        if let Some(file) = self.file.as_mut() {
            if let Err(error) = file.flush() {
                eprintln!("[PureLegacy logger] failed to flush log file: {error}");
                self.file = None;
            }
        }
    }

    fn flush(&mut self) {
        self.flush_file();
        if self.console {
            let _ = self.stdout.lock().flush();
        }
    }
}

fn output_worker(rx: Receiver<LogMessage>, mut output: Output, dropped: Arc<AtomicU64>) {
    while let Ok(message) = rx.recv() {
        match message {
            LogMessage::Line(line) => output.write(&line, &dropped),
            LogMessage::Console(line) => output.write_console_message(&line, &dropped),
            LogMessage::Flush(ack) => {
                output.flush();
                let _ = ack.send(());
            }
            LogMessage::Shutdown(ack) => {
                let lost = dropped.swap(0, Ordering::Relaxed);
                if lost > 0 {
                    output.write_raw(
                        format!(
                            "[PureLegacy logger] dropped {lost} log event(s): output queue was full\n"
                        )
                        .as_bytes(),
                    );
                }
                output.flush();
                let _ = ack.send(());
                break;
            }
        }
    }
}

fn rotated_path(path: &Path) -> PathBuf {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let stem = path
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or("latest");
    let timestamp = chrono::Local::now().format("%Y-%m-%d_%H-%M-%S");
    let prefix = if stem == "latest" {
        String::new()
    } else {
        format!("{stem}-")
    };
    let mut counter = 0u32;
    loop {
        let suffix = if counter == 0 {
            String::new()
        } else {
            format!("-{counter}")
        };
        let candidate = parent.join(format!("{prefix}{timestamp}{suffix}.log.gz"));
        if !candidate.exists() {
            return candidate;
        }
        counter = counter.saturating_add(1);
    }
}

#[cfg(test)]
mod rotation_tests {
    use super::rotated_path;
    use std::path::Path;

    #[test]
    fn rotation_path_uses_parent_and_gzip_extension() {
        let path = rotated_path(Path::new("logs/latest.log"));
        assert_eq!(path.parent(), Some(Path::new("logs")));
        assert!(path
            .file_name()
            .unwrap()
            .to_string_lossy()
            .ends_with(".log.gz"));
    }

    #[test]
    fn rotation_path_keeps_custom_log_name() {
        let path = rotated_path(Path::new("custom/server.log"));
        assert!(path
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("server-"));
    }
}

fn open_log_file(path: &Path) -> Option<std::io::BufWriter<std::fs::File>> {
    use flate2::write::GzEncoder;
    use flate2::Compression;
    use std::fs::{self, File, OpenOptions};
    use std::io::copy;

    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        if let Err(error) = fs::create_dir_all(parent) {
            eprintln!(
                "[PureLegacy logger] cannot create {}: {error}",
                parent.display()
            );
            return None;
        }
    }

    let nonempty = fs::metadata(path)
        .map(|metadata| metadata.is_file() && metadata.len() > 0)
        .unwrap_or(false);
    if nonempty {
        let rotated = rotated_path(path);
        let result = (|| -> io::Result<()> {
            let mut input = File::open(path)?;
            let output = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&rotated)?;
            let mut encoder = GzEncoder::new(output, Compression::default());
            copy(&mut input, &mut encoder)?;
            encoder.finish()?.sync_all()?;
            fs::remove_file(path)
        })();
        if let Err(error) = result {
            eprintln!(
                "[PureLegacy logger] cannot rotate {} to {}: {error}; appending",
                path.display(),
                rotated.display()
            );
            return OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
                .map(std::io::BufWriter::new)
                .map_err(|error| {
                    eprintln!(
                        "[PureLegacy logger] cannot open {}: {error}",
                        path.display()
                    )
                })
                .ok();
        }
    }

    OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(path)
        .map(std::io::BufWriter::new)
        .map_err(|error| {
            eprintln!(
                "[PureLegacy logger] cannot open {}: {error}",
                path.display()
            )
        })
        .ok()
}

/// Installs the global tracing subscriber and starts the serialized output
/// worker. File rotation happens once at startup; older files remain compressed.
pub fn init_logging(
    config: &crate::server::Config,
    printer: Option<Box<dyn rustyline::ExternalPrinter + Send>>,
) -> LoggerGuard {
    use tracing_subscriber::prelude::*;

    let color =
        config.log_color && std::env::var_os("NO_COLOR").is_none() && io::stdout().is_terminal();
    let file = if config.log_file {
        open_log_file(Path::new(&config.log_file_path))
    } else {
        None
    };
    let file_enabled = file.is_some();
    let (tx, rx) = mpsc::sync_channel(LOG_QUEUE_CAPACITY);
    let dropped = Arc::new(AtomicU64::new(0));
    let worker_dropped = Arc::clone(&dropped);
    let output = Output {
        console: config.log_console,
        printer,
        stdout: io::stdout(),
        file,
        color,
        timestamp: config.log_timestamp,
    };
    let worker = std::thread::Builder::new()
        .name("purelegacy-logger".into())
        .spawn(move || output_worker(rx, output, worker_dropped))
        .unwrap_or_else(|error| {
            eprintln!("[PureLegacy logger] cannot start output worker: {error}");
            std::process::exit(1);
        });

    let router = LogRouter {
        tx: tx.clone(),
        dropped,
    };
    let format = FormatOptions {
        timestamp: config.log_timestamp,
        target: config.log_target,
        threads: config.log_threads,
        thread_ids: config.log_thread_ids,
        color,
    };
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new(&config.log_level))
        // rustyline emits extremely chatty `log::ExternalPrinter` debug events;
        // don't let `RUST_LOG=debug` flood console/file and stall the server.
        .add_directive("log=off".parse().expect("valid tracing directive"))
        .add_directive("rustyline=off".parse().expect("valid tracing directive"))
        // Keep RakNet protocol payload dumps opt-in instead of flooding `RUST_LOG=debug`.
        .add_directive("raknet=info".parse().expect("valid tracing directive"));
    tracing_subscriber::registry()
        .with(filter)
        .with(
            tracing_subscriber::fmt::layer()
                .event_format(format)
                .with_writer(router),
        )
        .init();

    LoggerGuard {
        tx,
        worker: Some(worker),
        file_enabled,
        stopped: false,
    }
}

/// Removes terminal escapes before placing command output on RCON.
pub fn strip_ansi(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch != '\x1b' {
            output.push(ch);
            continue;
        }
        match chars.next() {
            Some('[') => {
                for next in chars.by_ref() {
                    if ('@'..='~').contains(&next) {
                        break;
                    }
                }
            }
            Some(']') => {
                let mut escaped = false;
                for next in chars.by_ref() {
                    if next == '\x07' || (escaped && next == '\\') {
                        break;
                    }
                    escaped = next == '\x1b';
                }
            }
            Some(_) | None => {}
        }
    }
    output
}

#[cfg(test)]
mod ansi_tests {
    use super::strip_ansi;

    #[test]
    fn removes_color_and_terminal_title_sequences() {
        assert_eq!(
            strip_ansi("\x1b[32m[INFO]\x1b[0m ready\x1b]0;title\x07"),
            "[INFO] ready"
        );
    }

    #[test]
    fn preserves_plain_unicode() {
        assert_eq!(
            strip_ansi("СЏРґСЂРѕ РіРѕС‚РѕРІРѕ\n"),
            "СЏРґСЂРѕ РіРѕС‚РѕРІРѕ\n"
        );
    }
}

#[cfg(windows)]
pub fn enable_ansi() {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetStdHandle(nStdHandle: u32) -> *mut core::ffi::c_void;
        fn GetConsoleMode(hConsoleHandle: *mut core::ffi::c_void, lpMode: *mut u32) -> i32;
        fn SetConsoleMode(hConsoleHandle: *mut core::ffi::c_void, dwMode: u32) -> i32;
    }
    unsafe {
        let handle = GetStdHandle((-11i32) as u32);
        let mut mode: u32 = 0;
        if GetConsoleMode(handle, &mut mode) != 0 {
            SetConsoleMode(handle, mode | 0x0004);
        }
    }
}
