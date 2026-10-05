//! The `voxel_editor` binary: opens the editor in a window, or renders it
//! offscreen into a PNG with `--capture`.

use std::process::ExitCode;

use voxel_editor::app::host::{run_capture, run_window};
use voxel_editor::app::options::Options;

/// Runs the editor as the command line says and returns the exit code.
fn main() -> ExitCode {
    let options = Options::parse(std::env::args().skip(1));
    for argument in &options.unknown {
        eprintln!("voxel_editor: ignoring unknown argument {argument}");
    }
    let result = match &options.capture {
        Some(path) => run_capture(&options, path),
        None => run_window(&options),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(problem) => {
            eprintln!("voxel_editor: {problem}");
            ExitCode::FAILURE
        }
    }
}
