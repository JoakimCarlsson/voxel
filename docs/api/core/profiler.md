# Profiler

```rust
use voxel_core::Zone;
use voxel_diagnostic::{active, names};
```

Zones and counters a game adds to the engine's frame profile. They are
recorded only while the game runs with `--profile` (see
[`RunOptions`](../engine.md)), and cost a thread-local load and a branch
otherwise. What is recorded, and how to read it, is in
[Profiling](../../profiling.md).

Zones on the thread that runs the frame loop form the frame's CPU tree. Zones
on any other thread are collected into that thread's own tree and attached to
the next frame, so a thread pool shows up without any frame of its own.

## Names

```rust
pub fn names::intern(text: &str) -> u32;
```

A zone or counter name is an interned `u32` id. Interning takes a process-wide
lock, so do it once and keep the id, for example in a `static OnceLock<u32>`.
Names are shared by the whole process: two calls with the same text return the
same id.

## `Zone`

```rust
impl Zone {
    pub fn open(name: u32) -> Self;
}
```

Times the enclosing scope as a zone nested in whichever zone is open when it is
opened; dropping it closes the zone. Bind it to a named variable, `let _zone =
Zone::open(id);`, because `let _ =` drops it at once. Zones must close in the
reverse order they opened, which block scopes guarantee. When nothing is
recording the guard does nothing.

## Counters

```rust
pub fn active::profiling() -> bool;
pub fn active::counter(name: u32, value: f64);
```

`profiling` is true while a frame is being recorded on the calling thread;
check it before computing a counter that costs anything. Counters are recorded
from the frame loop's thread only; elsewhere `counter` does nothing.
`counter` records one value for the current frame. A `/` in a name groups
counters, as the engine's own `physics/contacts` and `render/grids` do.

## `active::thread_name`

```rust
pub fn active::thread_name(name: u32);
```

Names the calling thread's tree in captures. Call it once when the thread
starts; an unnamed thread appears as `worker`.

## Example

```rust
static OPEN_NODES: OnceLock<u32> = OnceLock::new();

fn search(&mut self) {
    let _zone = Zone::open(names::intern("ai/search"));
    if active::profiling() {
        let name = *OPEN_NODES.get_or_init(|| names::intern("ai/open nodes"));
        active::counter(name, self.open.len() as f64);
    }
}
```

See also: [Profile capture](profile-capture.md), [Engine](../engine.md).
