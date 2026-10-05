//! The child process calls: a process is named by a nonzero integer, never a
//! pointer. Its output is collected in Rust and taken in caller-sized chunks.

#![allow(
    unsafe_code,
    reason = "this module is where the caller's raw pointers become slices and references"
)]

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::slice;
use std::sync::{Mutex, PoisonError};

use voxel_window::{Process, ProcessConfig};

use super::buffer::Buffer;
use super::registry::Registry;

/// The call succeeded.
const STATUS_OK: i32 = 0;

/// The process could not be created; the message buffer says why.
const STATUS_SPAWN_FAILED: i32 = 2;

/// The process is still running.
const STATUS_RUNNING: i32 = 1;

/// The call panicked and did nothing.
const STATUS_PANIC: i32 = 0xFF00;

/// The token names no live process.
const STATUS_NO_PROCESS: i32 = 0xFF01;

/// A required pointer argument was null.
const STATUS_NULL_ARGUMENT: i32 = 0xFF02;

/// Every process.
static PROCESSES: Registry<Mutex<Process>> = Registry::new();

/// Runs `action` on the process a token names; `fallback` when there is none or
/// the action panics.
fn with_process<R>(token: u64, fallback: R, action: impl FnOnce(&mut Process) -> R) -> R {
    let Some(process) = PROCESSES.get(token) else {
        return fallback;
    };
    let mut process = process.lock().unwrap_or_else(PoisonError::into_inner);
    catch_unwind(AssertUnwindSafe(|| action(&mut process))).unwrap_or(fallback)
}

/// The text a pointer and length name, with invalid UTF-8 replaced.
///
/// # Safety
///
/// A non-zero `length` needs `data` valid for reads of that many bytes.
unsafe fn text(data: *const u8, length: usize) -> String {
    if length == 0 || data.is_null() {
        return String::new();
    }
    // SAFETY: guaranteed by the caller.
    String::from_utf8_lossy(unsafe { slice::from_raw_parts(data, length) }).into_owned()
}

/// Launches a process and starts collecting its output. The arguments are
/// `arguments_length` bytes holding each argument followed by a NUL byte.
///
/// Returns zero with the token in `token`, or [`STATUS_SPAWN_FAILED`] with the
/// reason in `message`.
///
/// # Safety
///
/// Every pointer must be valid for reads of its length, `token` and `message`
/// valid, and `message.data` valid for writes of its capacity.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_process_spawn(
    executable: *const u8,
    executable_length: usize,
    arguments: *const u8,
    arguments_length: usize,
    working_directory: *const u8,
    working_directory_length: usize,
    token: *mut u64,
    message: *mut Buffer,
) -> i32 {
    // SAFETY: the caller guarantees the pointers are valid.
    let (Some(token), Some(message)) = (unsafe { token.as_mut() }, unsafe { message.as_mut() })
    else {
        return STATUS_NULL_ARGUMENT;
    };
    // SAFETY: the caller guarantees the strings are readable.
    let (executable, arguments, directory) = unsafe {
        (
            text(executable, executable_length),
            text(arguments, arguments_length),
            text(working_directory, working_directory_length),
        )
    };
    let config = ProcessConfig {
        executable: PathBuf::from(executable),
        arguments: arguments
            .split_terminator('\0')
            .map(str::to_owned)
            .collect(),
        working_directory: PathBuf::from(directory),
    };
    match catch_unwind(|| Process::spawn(&config)) {
        Ok(Ok(process)) => {
            *token = PROCESSES.insert(Mutex::new(process));
            STATUS_OK
        }
        Ok(Err(reason)) => {
            // SAFETY: the caller guarantees `message` is writable for its capacity.
            unsafe { message.fill(reason.as_bytes()) };
            STATUS_SPAWN_FAILED
        }
        Err(_) => STATUS_PANIC,
    }
}

/// Kills the process if it is still running, waits for it and forgets it.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_process_destroy(token: u64) {
    let _ = catch_unwind(|| PROCESSES.remove(token));
}

/// The operating system process id, or zero.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_process_id(token: u64) -> u64 {
    with_process(token, 0, |process| u64::from(process.id()))
}

/// Writes the exit code to `code` and returns zero once the process has exited,
/// or returns one while it runs.
///
/// # Safety
///
/// `code` must be valid for writes of one `i32`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_process_exit_code(token: u64, code: *mut i32) -> i32 {
    // SAFETY: the caller guarantees `code` is valid.
    let Some(code) = (unsafe { code.as_mut() }) else {
        return STATUS_NULL_ARGUMENT;
    };
    with_process(token, STATUS_NO_PROCESS, |process| {
        process.exit_code().map_or(STATUS_RUNNING, |value| {
            *code = value;
            STATUS_OK
        })
    })
}

/// Moves collected output into `output`, as much as fits, and sets
/// `remaining` to the bytes still waiting; the caller calls again while it is
/// not zero.
///
/// # Safety
///
/// `output` must satisfy the contract of [`Buffer::fill`] and `remaining` be
/// valid for writes of one `usize`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_process_take_output(
    token: u64,
    output: *mut Buffer,
    remaining: *mut usize,
) -> i32 {
    // SAFETY: the caller guarantees the pointers are valid.
    let (Some(output), Some(remaining)) =
        (unsafe { output.as_mut() }, unsafe { remaining.as_mut() })
    else {
        return STATUS_NULL_ARGUMENT;
    };
    with_process(token, STATUS_NO_PROCESS, |process| {
        let mut taken = Vec::new();
        *remaining = process.take_output(output.capacity, &mut taken);
        // SAFETY: the caller guarantees `output` is writable for its capacity.
        unsafe { output.fill(&taken) };
        STATUS_OK
    })
}

/// Blocks until the output stream has been read to its end.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_process_drain(token: u64) {
    with_process(token, (), Process::drain);
}

/// Asks the process to terminate, immediately when `force` is not zero.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_process_kill(token: u64, force: u32) {
    with_process(token, (), |process| process.kill(force != 0));
}
