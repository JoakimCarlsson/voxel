//! The `voxel` command.

use std::cell::Cell;
use std::io::{IsTerminal, Write};
use std::process::ExitCode;
use std::rc::Rc;

use voxel_cli::command::{Execution, execute};
use voxel_cli::output::{Format, Value, render, render_event, render_failure};

/// Writes text to a stream and flushes it; nothing happens when empty.
fn write_to(stream: &mut dyn Write, text: &str) {
    if text.is_empty() {
        return;
    }
    let _ = stream.write_all(text.as_bytes());
    let _ = stream.flush();
}

/// Runs the command line and prints events, the result and any failure; the
/// exit code.
fn run() -> i32 {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let working_directory = std::env::current_dir().unwrap_or_default();
    let interactive = std::io::stdout().is_terminal();

    let streaming = Rc::new(Cell::new(if interactive {
        Format::Human
    } else {
        Format::Tsv
    }));
    let listener_format = Rc::clone(&streaming);
    let listener: Box<dyn Fn(&Value)> = Box::new(move |event: &Value| {
        write_to(
            &mut std::io::stdout(),
            &render_event(event, listener_format.get()),
        );
    });

    let Execution { result, options } =
        execute(&arguments, &working_directory, interactive, Some(listener));
    streaming.set(options.format);

    if let Some(failure) = result.failure.as_ref().filter(|found| found.is_uncaught()) {
        write_to(&mut std::io::stderr(), &format!("{}\n", failure.message));
        return result.code().number();
    }
    let mut stdout = std::io::stdout();
    for event in &result.events {
        write_to(&mut stdout, &render_event(event, options.format));
    }
    write_to(&mut stdout, &render(&result, options.format, options.color));
    if let Some(failure) = &result.failure {
        write_to(
            &mut std::io::stderr(),
            &render_failure(failure, options.format, options.color),
        );
    }
    result.code().number()
}

/// Runs the command line and exits with its code.
fn main() -> ExitCode {
    let code = run();
    ExitCode::from(u8::try_from(code).unwrap_or(1))
}
