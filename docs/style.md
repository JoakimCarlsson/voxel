# Style

Conventions that a compiler, `zig fmt` or a test cannot enforce. Anything they
do enforce is deliberately absent from this file.

## Documentation

A doc comment states a **contract**. It tells a caller what to pass, in what
units, what changes, what can fail and what it costs.

It does not argue for the design, compare alternatives, or name who invented an
algorithm. That belongs in `docs/decisions.md`, where it is written once instead
of being restated beside every declaration that touches it.

Wrong — a rationale essay that leaves a caller no better off:

```zig
/// Substeps per frame. Substepping rather than solver iterations, following
/// findings that this is more stable for the high mass ratios and deep piles
/// that rubble produces.
pub const substeps: u32 = 8;
```

Right — the same declaration, saying what happens if you change it:

```zig
/// Solver substeps per frame. See `physics/solver.zig`.
///
/// Solver cost is linear in this. `contact_hertz` must stay well below
/// `substeps / (2 * dt)` or the constraint becomes unstable.
pub const substeps: u32 = 8;
```

### Module headers

One line on what the module provides, then only the sections that apply:

- **Model or algorithm** — enough to understand the data, concretely.
- **Units and conventions** — if the module has any.
- **Preconditions** — what must be true before calling in.
- **Mutates** — what the caller's state looks like afterwards.
- **Allocation and errors** — including "none", which is load-bearing here.
- **Thread safety** — always state it, even to say "none".
- **Usage** — only where the call protocol can be got wrong. `profile` and `ui`
  have one; `math` does not need one.

### Functions

Document parameters with units and valid ranges, the return value and what
invalidates it, errors, asserts, and complexity when it is not obvious:

```zig
/// Carve a world-space sphere out of every body it overlaps.
///
///   center: sphere centre in world metres
///   radius: sphere radius in metres
///
/// Returns the total voxels removed. Wakes every body it touches and marks it
/// dirty, so the next `step` relabels it. Never allocates.
```

A trivial accessor needs one line. Do not pad it to look thorough.

### Fields

Units, valid range, and who maintains it. A field maintained lazily or
conservatively must say so — `Chunk.mip` documents that it may over-report and
never under-report, because code that assumed exactness would be subtly wrong.

### When rationale does belong

Only where omitting it invites misuse, and then in one sentence:

- `Body.voxelBounds` is O(1) only while the body is clean.
- `Ui.endFrame` is required because clicks resolve on the release edge.
- `Body.neighbours` order is indexed by two other modules, so it cannot be
  reordered.

The test: does a caller who skips this sentence write a bug? If not, cut it.

## Comments in code

Explain why a line is the way it is, when that is not evident. Do not narrate
what the line does.

A comment marking a non-obvious constraint is worth keeping:

```zig
// Wrapping is intentional: 256 reuses of one slot before a stale handle can
// alias again, which is far beyond one frame's lifetime.
self.gens.items[id.index] +%= 1;
```

## Naming

- `Foo.zig` exposes type `Foo` and uses `const Foo = @This()`.
- `lowercase_with_underscores.zig` is a namespace of functions.
- Allocator parameters are named for their role: `gpa`, `arena`, `pool`.
- Counters and metrics use `snake_case` names that are stable across runs, since
  reports get diffed. Renaming one breaks comparison with old data.

## Structure

- Prefer one larger cohesive file to several small ones. Tests go at the bottom
  of the file they test, not in a parallel tree.
- Public API first, helpers after, tests last.
- Anything with an allocator takes it as the first parameter.

## Tests

Name a test for the behaviour it pins, as a sentence: "recomputing mass keeps
voxels in place in the world", not "test recomputeMass".

Prefer a test that would fail if an invariant broke over one that restates the
implementation. The valuable ones here check a property — every voxel lands in
exactly one component, no quad covers a hidden face, the mip never claims empty
where a voxel is solid.

Include the degenerate cases the code claims to handle: a single-voxel body, an
empty grid, a zero radius, a negative coordinate.
