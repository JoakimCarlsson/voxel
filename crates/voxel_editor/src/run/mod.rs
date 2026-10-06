//! Launching and building the game as a separate process: the launcher that
//! drains the game's output, the builder that runs a project's build steps and
//! the feed of the game's profile capture.

pub mod game_launcher;
pub mod profile_feed;
pub mod project_builder;

use voxel_window::Process;

/// How many bytes of process output are taken at once.
const OUTPUT_CHUNK: usize = 64 * 1024;

/// Takes everything a process has written since the last call.
pub(crate) fn take_all_output(process: &Process) -> Vec<u8> {
    let mut output = Vec::new();
    while process.take_output(OUTPUT_CHUNK, &mut output) > 0 {}
    output
}
