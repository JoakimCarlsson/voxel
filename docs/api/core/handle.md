# Handles

```rust
use voxel_engine::Handle;
use voxel_slot::tagged::Handle as TaggedHandle;
```

Everything a [Scene](../scene/scene.md) owns is addressed by a handle rather
than a reference or an index. A handle is two 32-bit values: an index into the
owner's storage and a generation counter. The `voxel_slot` crate defines them.

Destroying an object increments the generation of its slot. A later creation
may reuse the index, but the generation differs, so a handle kept from before
the destroy is detected as stale instead of silently addressing the new object.
That is what makes it safe to store handles across frames, while references
stay valid only until the next create or destroy.

## `Handle`

`voxel_slot::Handle` is `Copy`, `Default`, comparable and hashable. The scene,
audio and animation worlds all use it, and `voxel_engine` re-exports it.

| Member | Notes |
| --- | --- |
| `index: u32` | Slot in the owner's storage. |
| `generation: u32` | 0 for `Handle::default()`, which is never valid. |
| `fn is_valid(self) -> bool` | True when the generation is non-zero. Does not prove the object still exists; ask the owner. |

`EntityHandle` is an alias of `Handle` for an [entity](../scene/entity.md).
The other kinds of object share the same type: which kind a handle names is
decided by the method it is passed to (`has_camera`, `has_voxel_grid`,
`has_light(kind, handle)`, and so on), so a handle of one kind is not rejected
by the type system when given to another.

## `tagged::Handle<Tag>`

Subsystems that want the kind in the type use `voxel_slot::tagged::Handle<Tag>`,
where `Tag` is a marker type that adds no size and no trait bounds. The handle
is `Copy`, comparable, orderable (by index, then generation) and hashable
whatever `Tag` implements, and has `Handle::new(index, generation)` and
`valid()`.

| Alias | Refers to |
| --- | --- |
| `voxel_physics::body::RigidHandle` | A [rigid body](../physics/rigid-body.md) of a physics world. |
| `voxel_physics::body::StaticHandle` | A [static body](../physics/static-body.md). |
| `voxel_particles::EffectHandle` | [A particle effect](../scene/particle-effect.md) loaded into a world. |
| `voxel_particles::EmitterHandle` | [A particle emitter](../scene/particles.md). |

A `RigidHandle` cannot be passed where a `StaticHandle` is expected.

## Slot maps

Both flavours come with a slot map that issues them. `SlotMap<T>` and
`tagged::SlotMap<T, Tag>` share the same behaviour:

- `insert` (`emplace` on the tagged map) stores a value and returns its handle. The most recently freed index is reused first; a new slot starts at generation 1.
- `get` and `get_mut` (`find`, `find_mut` on the tagged map) return `Option`, `None` for a stale handle. `contains` tests liveness.
- `remove` (`erase` on the tagged map) returns the value and bumps the slot's generation, wrapping on overflow. The plain map returns `Option<T>`; the tagged map returns `Result<T, StaleHandle>`.
- `handles()` lists the live handles. Removing one moves the last live handle into its place, so the order is insertion order disturbed by removals, and the slice is invalidated by the next insert or remove.
- `len` and `is_empty` count live values.

The tagged map also has `at` and `at_mut`, which panic on a stale handle, and
`slots_mut`, the value cells indexed by handle index: a caller that hands the
cells of distinct handles to different threads reaches each value with
`Slot::value_mut(generation)`, which is `None` for a stale generation.

## Checking validity

`is_valid` only says the handle was issued. To know whether the object still
exists, ask the owner:

```rust
if scene.has_camera(handle) {
    // the handle is live
}
```

Owner lookups return `Option` for a stale handle, so the check is only needed
where a stale handle is expected.

## Example

```rust
use voxel_slot::SlotMap;

let mut map = SlotMap::default();
let first = map.insert("a");
map.remove(first);

let reused = map.insert("b");
assert_eq!(reused.index, first.index);
assert_ne!(reused.generation, first.generation);
assert!(!map.contains(first));
```

See also: [Scene](../scene/scene.md).
