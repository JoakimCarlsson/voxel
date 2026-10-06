//! A child process whose combined standard output and standard error is
//! captured.

#![allow(
    unsafe_code,
    reason = "asking a process to terminate gracefully is a signal or window message call"
)]

use std::io::{Read, Write, pipe};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};

/// How many bytes the reader asks the pipe for at once.
const READ_CHUNK: usize = 4096;

/// What to launch.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProcessConfig {
    /// The program.
    pub executable: PathBuf,
    /// The arguments after the program name.
    pub arguments: Vec<String>,
    /// The directory it starts in; empty inherits this process's.
    pub working_directory: PathBuf,
}

/// A running or finished child process.
pub struct Process {
    /// The child.
    child: Child,
    /// What the reader thread has collected and nothing has taken yet.
    output: Arc<Mutex<Vec<u8>>>,
    /// The thread copying the pipe into `output`, until it is joined.
    reader: Option<JoinHandle<()>>,
    /// The exit code, once the child has exited.
    exit: Option<i32>,
}

/// Copies a pipe into the shared output until it ends.
fn collect(mut pipe: impl Read, output: &Mutex<Vec<u8>>) {
    let mut chunk = vec![0_u8; READ_CHUNK];
    while let Ok(count) = pipe.read(&mut chunk) {
        if count == 0 {
            break;
        }
        output
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend_from_slice(chunk.get(..count).unwrap_or_default());
    }
}

impl Process {
    /// Launches the process and starts a thread that collects its output.
    ///
    /// # Errors
    ///
    /// Returns the operating system's message when the process cannot be created.
    pub fn spawn(config: &ProcessConfig) -> Result<Self, String> {
        let (reader, writer) = pipe().map_err(|error| error.to_string())?;
        let child = {
            let mut command = Command::new(&config.executable);
            command.args(&config.arguments);
            if !config.working_directory.as_os_str().is_empty() {
                command.current_dir(&config.working_directory);
            }
            command.stdout(writer.try_clone().map_err(|error| error.to_string())?);
            command.stderr(writer);
            command.stdin(Stdio::piped());
            command.spawn().map_err(|error| error.to_string())?
        };
        let output = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&output);
        let reader = thread::spawn(move || collect(reader, &sink));
        Ok(Self {
            child,
            output,
            reader: Some(reader),
            exit: None,
        })
    }

    /// The operating system's process id.
    pub fn id(&self) -> u32 {
        self.child.id()
    }

    /// Writes a command to the child process's standard input.
    ///
    /// # Errors
    ///
    /// Returns the operating system's message when the pipe is closed.
    pub fn write_input(&mut self, input: &[u8]) -> Result<(), String> {
        self.child
            .stdin
            .as_mut()
            .ok_or("The process has no input pipe")?
            .write_all(input)
            .map_err(|error| error.to_string())
    }

    /// The exit code once the process has exited, `None` while it runs. A
    /// process ended by a signal reports the negated signal number.
    pub fn exit_code(&mut self) -> Option<i32> {
        if self.exit.is_none() {
            let status = self.child.try_wait().ok().flatten()?;
            self.exit = Some(exit_value(status));
        }
        self.exit
    }

    /// Moves up to `capacity` bytes of the collected output into `target` and
    /// returns how many bytes are still waiting.
    pub fn take_output(&self, capacity: usize, target: &mut Vec<u8>) -> usize {
        let mut output = self.output.lock().unwrap_or_else(PoisonError::into_inner);
        let count = capacity.min(output.len());
        target.extend(output.drain(..count));
        output.len()
    }

    /// Blocks until the output stream has been read to its end.
    pub fn drain(&mut self) {
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }

    /// Asks the process to terminate; `force` ends it immediately instead of
    /// requesting a graceful exit.
    pub fn kill(&mut self, force: bool) {
        if self.exit_code().is_some() {
            return;
        }
        if force || !request_exit(self.child.id()) {
            let _ = self.child.kill();
        }
    }
}

impl Drop for Process {
    /// Kills the process if it is still running and waits for it. The reader
    /// thread is left to end by itself, so a grandchild that keeps the pipe open
    /// cannot block the caller.
    fn drop(&mut self) {
        if self.exit_code().is_none() {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

/// The exit code of a finished process.
#[cfg(unix)]
fn exit_value(status: std::process::ExitStatus) -> i32 {
    use std::os::unix::process::ExitStatusExt;
    status
        .code()
        .or_else(|| status.signal().map(|signal| -signal))
        .unwrap_or(-1)
}

/// The exit code of a finished process.
#[cfg(not(unix))]
fn exit_value(status: std::process::ExitStatus) -> i32 {
    status.code().unwrap_or(-1)
}

/// Sends the process a terminate signal. Returns whether it was delivered.
#[cfg(unix)]
fn request_exit(id: u32) -> bool {
    let Ok(pid) = i32::try_from(id) else {
        return false;
    };
    // SAFETY: `kill` takes plain values and fails for a process that is gone.
    unsafe { libc::kill(pid, libc::SIGTERM) == 0 }
}

/// Posts a close message to every top-level window of the process. Returns
/// whether there was one.
#[cfg(windows)]
fn request_exit(id: u32) -> bool {
    use windows_sys::Win32::Foundation::{HWND, LPARAM, TRUE};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowThreadProcessId, PostMessageW, WM_CLOSE,
    };

    /// The process searched for and whether a window was found.
    struct Search {
        /// The process id.
        id: u32,
        /// Whether a close message was posted.
        posted: bool,
    }

    /// Posts a close message when the window belongs to the searched process.
    unsafe extern "system" fn close_window(window: HWND, parameter: LPARAM) -> i32 {
        // SAFETY: `parameter` is the address of the `Search` that the caller
        // keeps alive for the whole synchronous `EnumWindows` call.
        let search = unsafe { &mut *(parameter as *mut Search) };
        let mut owner = 0;
        // SAFETY: `window` comes from `EnumWindows` and `owner` is a valid out pointer.
        unsafe { GetWindowThreadProcessId(window, &mut owner) };
        if owner == search.id {
            // SAFETY: posting a message to a window handle from `EnumWindows` is
            // always allowed to fail.
            unsafe { PostMessageW(window, WM_CLOSE, 0, 0) };
            search.posted = true;
        }
        TRUE
    }

    let mut search = Search { id, posted: false };
    // SAFETY: the callback only touches `search` through the pointer, which
    // outlives this synchronous call.
    unsafe { EnumWindows(Some(close_window), &mut search as *mut Search as LPARAM) };
    search.posted
}

/// Nothing to ask on this platform: the caller kills the process instead.
#[cfg(not(any(unix, windows)))]
fn request_exit(_id: u32) -> bool {
    false
}
