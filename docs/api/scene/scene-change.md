# Scene change

```rust
use voxel_engine::prelude::{ChangeKind, SceneChange};
```

`Scene` records what happened to it in a read-only stream of `SceneChange`
values. It is data, not a callback: the engine never calls into game code, and
a game reads the stream when it suits its own schedule.

```rust
for change in scene.changes() {
    if change.kind == ChangeKind::EntityDestroyed {
        forget(change.entity);
    }
}
```

## The change

`SceneChange` is `Copy`.

| Field | Meaning |
| --- | --- |
| `sequence: u64` | The change's number, counted from 1 across the whole life of the scene. |
| `kind: ChangeKind` | Which kind of change this is. |
| `entity: Handle` | The entity the change is about. For a split it is the source entity. |
| `related: Handle` | A second entity when the kind has one, otherwise a default handle. |
| `component: Option<ChangedComponent>` | The component the change is about, otherwise `None`. |

| `ChangeKind` | Emitted when | `related` | `component` |
| --- | --- | --- | --- |
| `EntityCreated` | An entity is created, including a piece entity created by a split. | none | none |
| `ComponentAttached` | A component is attached to an entity. | none | the component |
| `ComponentRemoved` | A component is removed from an entity. | none | the component |
| `EntityDestroyQueued` | `Scene::queue_destroy_entity` accepts an entity. | none | none |
| `EntityDestroyed` | An entity is erased, whether immediately or by a flush. | none | none |
| `EntityActiveChanged` | An entity's `active_in_hierarchy` state changes, whether from its own flag or an ancestor's. | none | none |
| `VoxelBodySplit` | A destruction split produces a piece or retains the source. | the piece entity | the piece's voxel body |

A `VoxelBodySplit` change whose `related` equals its `entity` is the one that
retained the source, which is the same distinction `retained_source` draws in
[`voxel_body_splits`](../voxel/voxel-body.md).

## Component references

Component handles are untyped, so a change carries a `ChangedComponent`: a
`kind` of `voxel_scene::ComponentKind` plus the component's `handle`.
`ComponentKind` is `Camera`, `VoxelGrid`, `VoxelBody`, `DirectionalLight`,
`PointLight`, `SpotLight`, `RigidBody`, `StaticBody`, `AudioSource`,
`AudioListener`, `AudioZone`, `AnimationPlayer` or `ParticleEmitter`.

```rust
if let Some(component) = change.component
    && component.kind == ComponentKind::VoxelBody
    && component.handle == crate_body
{
    crate_body = Handle::default();
}
```

## Lifetime and ordering

`Scene::changes()` iterates the changes recorded since the last
`Scene::flush_destroy_queue` (or `clear_changes`), oldest first, in the order
they happened. The iterator borrows the scene and each `SceneChange` is a copy,
so read the stream within the frame or collect what is needed out of it.

The window therefore begins with the destructions that flush performed and
continues with everything the following physics steps, `App::update` and the
user interface record. The engine flushes once per frame, so a game sees one
frame of changes. `Scene::change_sequence()` returns the total number of
changes the scene has ever recorded; the difference between two reads of it is
the number of changes in between, whether or not a flush discarded them.

A game driving its own schedule must call `flush_destroy_queue` (or
`clear_changes`) once per frame, which is also what bounds the stream. Nothing
else clears it.

Ordering is deterministic and depends only on the scene's state and the calls
made against it, never on hash or slot iteration order:

- A destroy visits descendants before their ancestor, children in creation
  order, and emits each entity's `ComponentRemoved` changes before its
  `EntityDestroyed`.
- Removing a voxel body reports its own component first, then its physics body,
  then its grid, and reports each exactly once even though those handles also
  fill the entity's own slots.
- A flush destroys queued entities in ascending handle index order, whatever
  order they were queued in.
- An activation change visits the subtree parents before children, children in
  creation order, and reports only the entities whose derived state actually
  changed. Setting an entity's flag to the value it already has reports
  nothing.

See also: [Scene](scene.md), [Entity](entity.md),
[Voxel body](../voxel/voxel-body.md), [Handle](../core/handle.md).
