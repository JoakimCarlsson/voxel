//! Running child processes: the game, the build, the tests and git.

use std::io::{Read, pipe};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

/// How long to wait between looks at a running child's output.
const POLL_INTERVAL: Duration = Duration::from_millis(5);
/// How many bytes are read from a child's output at once.
const READ_CHUNK: usize = 4096;

/// The program, arguments and working directory to launch.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProcessConfig {
    /// The program.
    pub executable: PathBuf,
    /// The arguments after the program name.
    pub arguments: Vec<String>,
    /// The directory it starts in; empty inherits this process's.
    pub working_directory: PathBuf,
}

impl ProcessConfig {
    /// Describes a program with arguments and a working directory.
    pub fn new(executable: impl Into<PathBuf>, arguments: &[&str], directory: &Path) -> Self {
        Self {
            executable: executable.into(),
            arguments: arguments.iter().map(|text| (*text).to_owned()).collect(),
            working_directory: directory.to_path_buf(),
        }
    }

    /// The command that launches the process.
    fn command(&self) -> Command {
        let mut command = Command::new(&self.executable);
        command.args(&self.arguments);
        if !self.working_directory.as_os_str().is_empty() {
            command.current_dir(&self.working_directory);
        }
        command
    }
}

/// The outcome of a child process: whether it started, its exit code and its
/// combined output.
#[derive(Clone, Debug)]
pub struct CommandOutput {
    /// Whether the operating system created the process.
    pub started: bool,
    /// The exit code; a process ended by a signal reports the negated signal.
    pub exit_code: i32,
    /// Standard output and standard error together, or the reason the process
    /// did not start.
    pub output: String,
}

impl CommandOutput {
    /// Whether the process started and exited with code zero.
    pub const fn ok(&self) -> bool {
        self.started && self.exit_code == 0
    }
}

/// The exit code of a finished process.
#[cfg(unix)]
fn exit_value(status: ExitStatus) -> i32 {
    use std::os::unix::process::ExitStatusExt;
    status
        .code()
        .or_else(|| status.signal().map(|signal| -signal))
        .unwrap_or(-1)
}

/// The exit code of a finished process.
#[cfg(not(unix))]
fn exit_value(status: ExitStatus) -> i32 {
    status.code().unwrap_or(-1)
}

/// Splits off the longest valid UTF-8 prefix of the bytes, keeping an incomplete
/// trailing character for the next read and replacing invalid bytes.
fn take_text(pending: &mut Vec<u8>, finished: bool) -> String {
    let mut text = String::new();
    loop {
        match std::str::from_utf8(pending) {
            Ok(valid) => {
                text.push_str(valid);
                pending.clear();
                return text;
            }
            Err(error) => {
                let valid = error.valid_up_to();
                text.push_str(&String::from_utf8_lossy(&pending[..valid]));
                match error.error_len() {
                    Some(length) => {
                        text.push('\u{fffd}');
                        pending.drain(..valid + length);
                    }
                    None if finished => {
                        text.push('\u{fffd}');
                        pending.clear();
                        return text;
                    }
                    None => {
                        pending.drain(..valid);
                        return text;
                    }
                }
            }
        }
    }
}

/// Copies a pipe into the shared buffer until it ends.
fn collect(mut reader: impl Read, collected: &Mutex<Vec<u8>>) {
    let mut chunk = vec![0_u8; READ_CHUNK];
    while let Ok(count) = reader.read(&mut chunk) {
        if count == 0 {
            break;
        }
        collected
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend_from_slice(&chunk[..count]);
    }
}

/// Takes everything collected so far.
fn take_collected(collected: &Mutex<Vec<u8>>) -> Vec<u8> {
    std::mem::take(&mut *collected.lock().unwrap_or_else(PoisonError::into_inner))
}

/// Runs a child process to completion, forwarding its output as it arrives: the
/// output collected since the last look goes to the sink as one chunk, looking
/// every few milliseconds while the process runs.
///
/// When the process cannot start, `started` is false and `output` holds the
/// reason.
pub fn run_process(config: &ProcessConfig, sink: &mut dyn FnMut(&str)) -> CommandOutput {
    let failure = |reason: String| CommandOutput {
        started: false,
        exit_code: 1,
        output: reason,
    };
    let (reader, writer) = match pipe() {
        Ok(ends) => ends,
        Err(error) => return failure(error.to_string()),
    };
    let duplicate = match writer.try_clone() {
        Ok(duplicate) => duplicate,
        Err(error) => return failure(error.to_string()),
    };
    let mut child = {
        let mut command = config.command();
        command
            .stdin(Stdio::null())
            .stdout(duplicate)
            .stderr(writer);
        match command.spawn() {
            Ok(child) => child,
            Err(error) => return failure(error.to_string()),
        }
    };
    let collected = Arc::new(Mutex::new(Vec::new()));
    let shared = Arc::clone(&collected);
    let collector = thread::spawn(move || collect(reader, &shared));
    let mut output = String::new();
    let mut pending: Vec<u8> = Vec::new();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => {}
            Err(_) => break None,
        }
        pending.extend(take_collected(&collected));
        if pending.is_empty() {
            thread::sleep(POLL_INTERVAL);
            continue;
        }
        let text = take_text(&mut pending, false);
        if !text.is_empty() {
            sink(&text);
            output.push_str(&text);
        }
    };
    let _ = collector.join();
    pending.extend(take_collected(&collected));
    let tail = take_text(&mut pending, true);
    if !tail.is_empty() {
        sink(&tail);
        output.push_str(&tail);
    }
    CommandOutput {
        started: true,
        exit_code: status.map_or(1, exit_value),
        output,
    }
}

/// Starts a process that keeps running after this one returns; its id, or the
/// reason it could not start.
pub fn spawn_detached(config: &ProcessConfig) -> Result<u32, String> {
    let mut command = config.command();
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command
        .spawn()
        .map(|child| child.id())
        .map_err(|error| error.to_string())
}

/// Runs git in a directory.
pub fn run_git(root: &Path, arguments: &[&str]) -> CommandOutput {
    run_process(&ProcessConfig::new("git", arguments, root), &mut |_| {})
}

/// Whether a directory is inside a git work tree.
pub fn git_available(root: &Path) -> bool {
    run_git(root, &["rev-parse", "--is-inside-work-tree"]).ok()
}

/// The directory's path relative to its git work tree root, with a trailing
/// slash; empty at the work tree root or on failure.
pub fn git_prefix(root: &Path) -> String {
    let result = run_git(root, &["rev-parse", "--show-prefix"]);
    if !result.ok() {
        return String::new();
    }
    result.output.trim_end_matches(['\n', '\r', ' ']).to_owned()
}
