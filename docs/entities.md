# Scene objects and entities

`SceneWorld(Payload)` is the authored scene layer above `SimWorld`. It owns
scene objects, hierarchy, prefab instances and links back to destructible voxel
bodies. `SimWorld` answers "what geometry is there and how does it fall";
`SceneWorld` answers "what authored object does this belong to".

Binary prefab and level files live under `assets/` and are parsed by the engine
`assets` module. Parsing only produces immutable documents. Instantiation lives
in `scene`, because creating bodies and object handles is runtime state, not an
asset concern.

Asset files use one outer payload envelope. The payload may be stored raw or as
zlib/deflate, and the header records both stored and decoded sizes; prefab chunk
RLE is still the inner voxel encoding.

Per-declaration detail lives in `engine/src/scene/`; this document covers the
contracts that span modules.

## Scene objects

`SceneWorld(Payload)` is generic so the engine can store game payloads without
interpreting them. A scene object has:

- a generational object id
- name, active flag, layer bits and tag bits
- parent, children, local transform and cached world transform
- prefab source path
- optional `VoxelBody` links to one or more `Body.Id`s

`VoxelBody` is the bridge to the simulator. A car, boat or building can own
many bodies under one scene object. After `SceneWorld.step`, each linked
`Body.Id` is resolved against `SimWorld`; vanished links detach, destroy the
object or stay as notifications according to their policy.

`v.World` remains a compatibility alias for `v.SimWorld` in this slice. New
authored content should use `v.SceneWorld(Payload)`.

## The shape, and why it is not an ECS

`Entities(Payload)` is still available as a small compatibility store in the
`scene` module. It is a dense array of records plus generational handles. One
record is a world position, an optional `Body.Id`, two lifecycle flags and a
consumer-supplied `Payload`.

There is no archetype ECS here, deliberately. The frame budget is spent in the
physics solve over thousands of bodies; entities number in the hundreds, are
visited once per fixed step, and never appear in a hot inner loop. An archetype
store would buy cache locality for a pass that is not the cost, and charge a
whole indirection layer for it. A deviation from this needs a measurement, not a
preference.

`Payload` is how the engine stays ignorant of game content. The game declares
its own tagged union — `game/src/entities.zig` — and the engine only stores it.
A `Player` variant in the engine would be exactly the mistake AGENTS.md
invariant 15 describes.

## Entities and bodies

Two registries, joined by id, never by pointer:

```
World ──> Body.Map ──> Body          voxels + rigid state
Entities ──> Entity ──> Body.Id      the body this entity owns, or none
          └─ by_body ──> Entity.Id   the reverse lookup, one slot per body
```

Either side may exist alone. Rubble, debris and scenery are bodies with no
entity; a spawner or a trigger volume is an entity with no body. The player is
the case that has both: `Character.spawn` creates the body and `attach` links
it. Collapse and the debris phase both skip kinematic bodies, so the split and
destroy rows of the table below never fire for it. A
record holds `Body.Id` and never `*Body`, because collapse destroys and creates
bodies inside a step — AGENTS.md invariant 1.

## What a step does to an entity's body

`World.step` splits and destroys bodies mid-frame, so the link has to have a
policy. `Entities.postStep` applies it:

| What happened to the body | What happens to the entity |
|---|---|
| Split into fragments | Keeps its handle, and so follows the component collapse kept: the largest anchored one, or simply the largest. The other fragments are new bodies with no entity. |
| Destroyed, or absorbed by the debris phase | The link is cleared and `orphaned` is set. `on_body_lost` decides: `.die` marks the entity for the same sweep, `.orphan` leaves it alive with no body. |

An absorbed body counts as destroyed: its voxels survive inside the neighbour,
its handle does not, and no rule could say which of two merged bodies the entity
should follow.

The split case is free rather than clever — collapse already leaves the handle
with the kept component, so the entity follows it by doing nothing. That is why
the policy is worth stating: it is invisible in the code.

## Order within a step

```
input  ->  update  ->  World.step  ->  postStep
```

`input` is once per frame; the other three run once per fixed step, and
`runtime.zig` drives them. Entity code therefore runs between steps and never
inside one, which is what makes it safe for an entity to carve voxels, move a
body or spawn another entity. Calling into entity code from inside a `World.step`
phase would break the phase separation AGENTS.md invariant 7 protects.

Destruction is deferred. `destroy` marks; `postStep` is the one point where
marked entities leave the store. Iteration is slot order and the slot range is
snapshotted, so an entity created during a pass is first updated by the next one
and two runs of the same scene visit entities in the same order.

## Budget

`config.budget.entities` records are reserved by `Entities.init`. `create`
never allocates and never grows the store: past the budget it returns null,
increments the store's `dropped` field and the `entities_dropped` profile
counter. A full budget is a behaviour, not an error — AGENTS.md invariant 4 —
and the caller decides what a scene with no room for another entity does.

## The game's kinds

| Kind | Body | What it does |
|---|---|---|
| `player` | one kinematic box, the character's collision volume | Reads the keyboard in `input`, walks its character in `update`. The camera is written from the character's eye, so the view follows the body rather than the keys |

One kind is not much of a union, and that is the point: `Payload` is the seam
that keeps the engine ignorant of game content, not a population count. The
demo has one kind today because it needs one.
