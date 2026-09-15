# Process

```cpp
#include <voxel/process.hpp>
```

A child process with its output captured. This is what a tool built on the
engine uses to launch a game as a separate process and show what it printed,
which is the only way a windowed child's standard output is visible on
Windows at all.

The header is not pulled in by `voxel/engine.hpp`; include it where it is
needed.

## `ProcessConfig`

| Field | Type | Meaning |
| --- | --- | --- |
| `executable` | `std::filesystem::path` | The program to run. Passed as the child's argument zero. |
| `arguments` | `std::vector<std::string>` | Arguments after the program name. |
| `working_directory` | `std::filesystem::path` | Directory the child starts in. Empty means the current one. |

## `Process`

```cpp
explicit Process(const ProcessConfig& config);
```

Starts the child immediately with its standard output and standard error
piped back, joined into one stream. A reader thread drains the pipe so a
child that prints faster than the caller polls never blocks. Construction
never throws: ask `started()` whether it worked and `error()` why it did not.

| Member | Meaning |
| --- | --- |
| `[[nodiscard]] bool started() const` | Whether the child was created. |
| `[[nodiscard]] const std::string& error() const` | Why creation failed. Empty after a successful start. |
| `[[nodiscard]] bool running()` | Whether the child is still alive. Does not block. |
| `[[nodiscard]] std::optional<int> exit_code()` | The exit code once the child has ended, `std::nullopt` while it runs. Does not block. |
| `[[nodiscard]] std::string take_output()` | Everything printed since the last call, and clears the buffer. |
| `void drain()` | Waits for the child to close its output and for the reader to finish, so the next `take_output` returns everything. Call it once the process has exited; before then it blocks until the child closes its output. |
| `void kill(bool force = false)` | Asks the child to stop, or forces it. |

The destructor forces the child to stop, waits for it and joins the reader
thread, so a `Process` never outlives its child. `Process` is movable and not
copyable.

`take_output` returns raw bytes as the child wrote them, so a caller that
wants lines must split on newlines itself and hold any trailing partial line
until the next call.

## Example

```cpp
voxel::ProcessConfig config;
config.executable = player_path;
config.arguments = {"--scene", "levels/warehouse.prefab"};
config.working_directory = project_root;

voxel::Process game{config};
if (!game.started()) {
    log_error(game.error());
    return;
}

// Each frame:
log_output(game.take_output());
if (const std::optional<int> code = game.exit_code(); code.has_value()) {
    log_info("exited with " + std::to_string(*code));
}
```

See also: [Desktop](desktop.md), [Engine entry point](engine.md).
