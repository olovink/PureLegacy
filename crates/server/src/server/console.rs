//! Interactive console with basic command autocompletion.
//!
//! Follows the Pumpkin pattern: the tracing console writer owns the
//! rustyline `ExternalPrinter`, so log lines don't break the prompt.

use rustyline::completion::{Completer, Pair};
use rustyline::error::ReadlineError;
use rustyline::highlight::Highlighter;
use rustyline::hint::Hinter;
use rustyline::validate::Validator;
use rustyline::{Context, Editor, ExternalPrinter, Helper};
use tokio::sync::mpsc;

pub(crate) struct CommandHelper;

fn command_names() -> Vec<&'static str> {
    let mut names = Vec::new();
    for c in crate::server::command::registry() {
        names.push(c.name);
        names.extend_from_slice(c.aliases);
    }
    names
}

impl Completer for CommandHelper {
    type Candidate = Pair;
    fn complete(
        &self,
        line: &str,
        pos: usize,
        _ctx: &Context<'_>,
    ) -> rustyline::Result<(usize, Vec<Pair>)> {
        let start = &line[..pos];
        let trimmed = start.trim_start();
        if trimmed.contains(' ') {
            return Ok((pos, vec![]));
        }
        let prefix = trimmed.trim_start_matches('/');
        let mut out = Vec::new();
        for cmd in command_names() {
            if cmd.starts_with(prefix) {
                out.push(Pair {
                    display: cmd.to_string(),
                    replacement: cmd.to_string(),
                });
            }
        }
        let replace_pos = start.len() - prefix.len();
        Ok((replace_pos, out))
    }
}

impl Hinter for CommandHelper {
    type Hint = String;
}
impl Highlighter for CommandHelper {}
impl Validator for CommandHelper {}
impl Helper for CommandHelper {}

pub type ConsoleEditor = Editor<CommandHelper, rustyline::history::DefaultHistory>;

/// Create a readline editor and its external printer for log output.
/// The printer should be passed to `init_logging` before spawning the read loop.
/// Returns None when stdin/stdout is not a TTY (e.g. redirected output).
pub fn create() -> Option<(ConsoleEditor, Box<dyn ExternalPrinter + Send>)> {
    use std::io::IsTerminal;
    if !std::io::stdin().is_terminal() || !std::io::stdout().is_terminal() {
        return None;
    }
    let mut rl: ConsoleEditor = Editor::new().ok()?;
    rl.set_helper(Some(CommandHelper));
    let printer = rl.create_external_printer().ok()?;
    let printer: Box<dyn ExternalPrinter + Send> = Box::new(printer);
    Some((rl, printer))
}

/// Spawn the readline loop on a dedicated thread.
/// Returns immediately; commands are sent to `tx`.
pub fn spawn_readloop(mut rl: ConsoleEditor, tx: mpsc::Sender<String>) {
    std::thread::spawn(move || loop {
        match rl.readline("> ") {
            Ok(line) => {
                let line = line.trim().to_string();
                if line.is_empty() {
                    continue;
                }
                let _ = rl.add_history_entry(line.as_str());
                if tx.blocking_send(line).is_err() {
                    break;
                }
            }
            Err(ReadlineError::Interrupted) | Err(ReadlineError::Eof) => {
                let _ = tx.blocking_send("stop".to_string());
                break;
            }
            Err(_) => break,
        }
    });
}

/// Spawn a basic line reader when the process has stdin but no interactive TTY.
/// This keeps console commands usable when launched from IDEs and wrappers
/// that provide redirected or pipe-backed standard streams.
pub fn spawn_stdin_readloop(tx: mpsc::Sender<String>) {
    std::thread::spawn(move || {
        use std::io::BufRead;

        let stdin = std::io::stdin();
        for line in stdin.lock().lines() {
            let Ok(line) = line else { break };
            let line = line.trim().to_string();
            if line.is_empty() {
                continue;
            }
            if tx.blocking_send(line).is_err() {
                break;
            }
        }
    });
}
