# Process

```rust
use voxel_engine::desktop::{Process, ProcessConfig};
```

A child process with its output captured. This is what a tool built on the
engine uses to launch a game as a separate process and show what it printed,
which is the only way a windowed child's standard output is visible on
Windows at all. The types are defined in [`voxel_window`](window.md) and
re-exported by [`voxel_engine::desktop`](desktop.md).

## `ProcessConfig`

| Field | Type | Meaning |
| --- | --- | --- |
| `executable` | `PathBuf` | The program to run. |
| `arguments` | `Vec<String>` | Arguments after the program name. |
| `working_directory` | `PathBuf` | Directory the child starts in. Empty inherits the current one. |

## `Process`

```rust
pub fn spawn(config: &ProcessConfig) -> Result<Process, String>;
```

Starts the child immediately with its standard output and standard error
piped back, joined into one stream. A reader thread drains the pipe so a
child that prints faster than the caller polls never blocks. A failure to
create the child is the `Err`, holding the operating system's message.

| Method | Meaning |
| --- | --- |
| `fn id(&self) -> u32` | The operating system's process id. |
| `fn write_input(&mut self, input: &[u8]) -> Result<(), String>` | Writes bytes to the child's standard input pipe. |
| `fn exit_code(&mut self) -> Option<i32>` | The exit code once the child has ended, `None` while it runs. Does not block. A child ended by a signal reports the negated signal number. |
| `fn take_output(&self, capacity: usize, target: &mut Vec<u8>) -> usize` | Moves up to `capacity` bytes of what was printed since the last call into `target` and returns how many bytes are still waiting. |
| `fn drain(&mut self)` | Waits for the child to close its output and for the reader to finish, so the next `take_output` returns everything. Call it once the process has exited; before then it blocks until the child closes its output. |
| `fn kill(&mut self, force: bool)` | Asks the child to stop, or with `force` ends it at once. Does nothing once it has exited. |

Dropping a `Process` kills the child if it is still running and waits for it,
so a `Process` never outlives its child. The reader thread is left to end by
itself, so a grandchild that keeps the pipe open cannot block the caller.

`take_output` returns raw bytes as the child wrote them, so a caller that
wants lines must split on newlines itself and hold any trailing partial line
until the next call.

## Example

```rust
let config = ProcessConfig {
    executable: player_path,
    arguments: vec!["--scene".to_owned(), "levels/warehouse.prefab".to_owned()],
    working_directory: project_root,
};

let mut game = Process::spawn(&config)?;

let mut output = Vec::new();
game.take_output(usize::MAX, &mut output);
log_output(&String::from_utf8_lossy(&output));
if let Some(code) = game.exit_code() {
    game.drain();
    log_info(&format!("exited with {code}"));
}
```

See also: [Desktop](desktop.md), [Engine entry point](engine.md).
