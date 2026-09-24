# Profiler

```cpp
#include <voxel/profiler.hpp>
```

Zones and counters a game adds to the engine's frame profile. They are
recorded only while the game runs with `--profile` (see
[`RunOptions`](../engine.md)), and cost a thread-local load and a branch
otherwise. What is recorded, and how to read it, is in
[Profiling](../../profiling.md).

Zones on the thread that runs the frame loop form the frame's CPU tree. Zones
on any other thread are collected into that thread's own tree and attached to
the next frame, so a thread pool shows up without any frame of its own.

## `ProfileName`

```cpp
class ProfileName final {
  public:
    explicit ProfileName(std::string_view text);
    [[nodiscard]] std::uint32_t id() const noexcept;
};
```

A zone or counter name, interned once. Construct it as a function-local
`static` so the lookup happens on the first call only. Names are shared by the
whole process: two `ProfileName`s with the same text have the same `id`.

## `ProfileScope`

```cpp
class ProfileScope final {
  public:
    explicit ProfileScope(const ProfileName& name) noexcept;
    ~ProfileScope();
};
```

Times the enclosing scope as a CPU zone nested in whichever zone is open when
it is constructed. Not copyable or movable. Scopes must close in the reverse
order they opened, which a block scope guarantees.

## Counters

```cpp
[[nodiscard]] bool profiling() noexcept;
void profile_counter(const ProfileName& name, double value);
void profile_counter(std::string_view name, double value);
```

`profiling` is true while a frame is being recorded, on the frame loop's
thread; check it before computing a counter that costs anything. Counters are
recorded from that thread only. `profile_counter` records one value for the
current frame. The `string_view` overload interns the name on every call, so
prefer a static `ProfileName` in hot code. A `/` in a name groups counters, as
the engine's own `physics/contacts` and `render/grids` do.

## `profile_thread_name`

```cpp
void profile_thread_name(std::string_view name);
```

Names the calling thread's tree in captures. Call it once when the thread
starts; an unnamed thread appears as `worker`.

See also: [Profile capture](profile-capture.md), [Engine](../engine.md).
