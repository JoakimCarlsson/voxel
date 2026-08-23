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

There are no comments inside a function body. Not above a statement, not
trailing at the end of a line, not narrating a step, not explaining a constant.
Reaching for one means the code is too advanced: extract a named function, name
the value, or simplify until the code says it itself.

The exceptions are directives the toolchain reads, such as `// zig fmt: off`.

There are two ways out, and one of them is almost always available: hoist the
note into the enclosing declaration's doc comment, or extract the block it
describes into a function whose name and contract say the same thing.

Wrong — a constraint buried beside the line it guards, where only someone
already reading the implementation will find it:

```zig
// Wrapping is intentional: 256 reuses of one slot before a stale handle can
// alias again, which is far beyond one frame's lifetime.
self.gens.items[id.index] +%= 1;
```

Right — the same constraint, stated in the contract of the function that has
it. This is `Map.remove` in `core/handle.zig`:

```zig
/// Remove the entry `id` refers to and return it by value, or null if it was
/// already gone.
///
/// The generation is one byte and wraps, so a stale handle can alias a live
/// one again only after 256 reuses of the same slot -- far beyond the lifetime
/// of a handle held across a frame.
pub fn remove(self: *Self, gpa: std.mem.Allocator, id: Id) ?T {
```

The reason did not disappear; it moved to where a caller reads it.

Section-marker comments inside a long function (`// -- normal ---`) are the same
smell with a different shape: the sections want to be functions. Where measuring
says otherwise, say so — `solver.solveContacts` is one function on purpose, and
`docs/decisions.md` records the number.

Comments that group declarations are not covered by any of this. A `// Physics.`
label over a run of enum members, or `// -- widgets ---` between two methods, is
organising a declaration list, not narrating a function body.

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
