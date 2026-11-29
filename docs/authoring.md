# Authoring model

Scenes contain entities, entities have components, and prefabs are reusable
entity hierarchies. Game behaviour is compiled Rust in the game's own
executable; the editor edits its data without running it. Voxel models stay
the engine's native visual asset.

This page is the architecture decision record for that model: what each piece
owns, how it is identified, how it is stored, and when it runs. The layer
rules it sits inside are in [architecture.md](architecture.md).

## Documents, assets and files

| File | Holds | Read by |
| --- | --- | --- |
| `project.voxel` | Project name, asset root, game executable and arguments, startup scene | Editor and game |
| `<name>.scene` | One level: entity records, prefab instance records, scene settings | Editor document, game |
| `<name>.prefab` | One reusable hierarchy: entity records and prefab instance records | Instantiated into scenes and prefabs |
| `<name>.ui` | One interface: entity records carrying `Interface` components | Realized into a scene's [`Ui`](ui.md) |
| `<name>.vox` | Voxel cells, palette and named models | Referenced by a `voxel.model` component |
| `<name>.anim` | One animation clip: duration, loop mode, tracks and their keys | Referenced by a `voxel.animation_player` component |
| `<name>.particles` | One particle effect: emission timing and shape, randomised parameters and their curves, colour ramps, collision, sub emitter and draw settings, or a stateless field of particles for rain, snow and dust | Referenced by a `voxel.particle_emitter` component |
| `<name>.audio` | One selection resource: weighted clip entries, selection mode, repeat avoidance, gain and pitch ranges | Referenced by a `voxel.audio_source` component |
| `<name>.wav`, `.flac`, `.mp3` | Audio samples | Referenced directly, or through a `.audio` resource |
| `<asset>.meta` | The asset's identity | Everything that resolves a reference |

`.scene`, `.prefab`, `.ui`, `.anim`, `.particles` and `.audio` are UTF-8 JSON
with stable field ordering and deterministic formatting, as is the exported game
schema. `project.voxel` is a plain `key = value` file.
The Rust crate `crates/voxel_document` holds the value types
(`EntityDocument`, `SceneSettings`, `AnimationClipAsset`, `ParticleEffectAsset`
and the rest) and the component schema registry. It parses and writes the JSON, reads and
writes each file, validates documents against the registered component types,
resolves prefab overrides, inserts fragments under fresh identifiers, reads and
writes `.meta` sidecars, replaces files atomically and scans a project for
assets. A file whose text is not UTF-8 is rejected with the byte offset.
The first three share one record model, `EntityDocument`; a scene adds
`SceneSettings`. Voxel payloads stay in `.vox` and audio samples stay in their
own files. This is the repository's own format.

`.meta` sidecars are committed project data, not editor preference, and live
beside the asset. `.voxel-editor/` holds only disposable editor state:
recovery snapshots, previous versions and the open-document list.

## Identity

`Guid` is a random 128-bit identifier serialised as 32 lowercase hex digits.
The same type identifies assets, authored entities, component records and
prefab instances. Runtime handles stay generational and are never serialised.

- An asset's `Guid` lives in its `.meta` sidecar. References store that id and
  a `last_known_path` used only for diagnostics; a missing id is an
  unresolved reference, never a silent path match.
- `voxel_project::AssetIndex` builds id-to-path from the sidecars under the asset root. Any
  cached index is disposable and rebuilt by scanning.
- Editor moves keep the sidecar. Editor duplication writes a new asset id.
  Duplicate ids are reported with both paths and repaired explicitly.
- A `.vox` submodel is addressed by its name inside the asset. Renaming it in
  another program breaks the reference explicitly; file identity does not
  make submodel identity stable.
- Entity references are an instance-id chain plus an entity id:
  `EntityReference{instances, entity}`. Component references add a component
  id. Duplicating a hierarchy regenerates the copied ids and remaps the
  references inside it; references leaving the copied hierarchy are kept
  inside one scene and reported when a prefab is extracted, because a prefab
  may not depend on one scene's instance.
- Runtime handles are generational: a handle from an unloaded scene, or to a
  destroyed entity, never resolves again.

## Records

```text
EntityRecord      id, name, transform, parent, active, groups, components[]
ComponentRecord   id, type, schema_version, enabled, properties[]
PrefabInstanceRecord  id, name, transform, parent, active, prefab, overrides[]
PropertyOverride  entity, component, property, value
```

Every spatial entity has exactly one transform, owned by the entity record and
by the entity at runtime. The inspector shows Transform as a section; it is not
a removable component and this refactor introduces no scaling. Hierarchy
parenting is spatial composition: a simulated body keeps its own authority,
and the existing transform resolution and interpolation boundaries are
unchanged.

A property value is self-describing in the file (`{"key":…, "type":…,
"value":…}`), so a component whose schema is temporarily unavailable still
round-trips instead of being erased. Supported types are `bool`, `int`,
`float`, `string`, `enum` (stable option keys), `vec3`, `color`, `rotation`,
`transform`, `asset`, `entity`, `component` and bounded `array`s of those. No
raw pointers and no arbitrary object graphs.

### Built-in component types

| Type key | Purpose | Rules |
| --- | --- | --- |
| `voxel.model` | `.vox` asset and submodel selection | One per entity |
| `voxel.body` | Static, dynamic or kinematic voxel physics (`mode`), the anchor layer (`anchor_below`), whether the sides of the grid anchor too (`anchor_sides`, default `false`) | One per entity, requires `voxel.model`, conflicts with nothing else today |
| `voxel.camera` | Projection, clip range, offsets, current flag | One per entity |
| `voxel.directional_light`, `voxel.point_light`, `voxel.spot_light` | Lights | One of each per entity, mutually exclusive |
| `voxel.audio_source` | Persistent spatial or non-spatial emitter | One per entity; references an audio asset |
| `voxel.audio_listener` | Output listener pose | One per entity; only one active in a realised scene |
| `voxel.audio_zone` | Box-shaped acoustic environment | One per entity |
| `voxel.animation_player` | A library of animation clips, an autoplay clip, speed, blend, capture and a root motion target | One per entity; references `.anim` assets |
| `voxel.particle_emitter` | A particle effect, emitting, speed scale, amount ratio, tint and seed | One per entity; references a `.particles` asset |

Each type declares a stable namespaced key, a schema version, stable property
keys, defaults, multiplicity and dependency rules in the component registry, whose built-in schemas are the Rust table in `crates/voxel_document/src/builtin_schema.rs`. The
data and runtime layers validate those rules, not only the inspector.
Registered defaults fill newly created components. A property a saved
component does not hold reads as its registered default, so adding a property
with a default to a type leaves its `schema_version` and every saved document
as they are; removing a property, or changing its key, type or meaning, is a
breaking change and takes a new `schema_version`.

`voxel.audio_source` exposes resource, autoplay, loop, spatial, bus, gain,
pitch, minimum and maximum distance, attenuation, cone, Doppler, reverb send,
priority and occlusion. Playback that game code triggers is runtime state and
is never written back into a `.scene` or `.prefab`. More than one active
`voxel.audio_listener` in a document is a validation error, which
`voxel validate` reports.

Game behaviour types register the same way, with
`ComponentRegistry::add_behavior`, from the game's executable and are
single-instance unless their schema opts into multiple instances. Every instance keeps
its own component id; singular typed lookup fails as ambiguous when several
exist, so plural lookup or an explicit component reference is required.

Add Component pulls in missing prerequisites when they have valid defaults, as
one undo transaction, and otherwise collects the missing input first.
Dependency cycles and conflicting combinations are rejected. Removing a
required component is blocked with the list of dependents; Remove with
Dependents removes the validated closure in one transaction. Loading and
runtime creation validate the same rules.

## Versions

`.anim` and `.audio` each carry their own `format_version`, currently 1, and follow the same
rule as every other versioned file below.

The container format version (`format_version`) and each component's
`schema_version` are separate. Only the current versions are accepted.
Versions detect mismatch; they do not promise compatibility. There are no old
readers, field aliases, coercions or migration chains: an incompatible file is
rejected with a diagnostic naming the file, the found version and the expected
version, and breaking schema changes mean recreating the affected data.

Opaque data for a component type whose game schema is unavailable is preserved
across save, shown as unavailable, and never deleted. That does not make it
runnable: Play requires a matching current schema, and a player that cannot
instantiate a required type fails with a clear message.

## Voxel ownership

`voxel.model` names the source asset. `voxel.body` configures the physical
instance. They describe one runtime voxel instance, never two grids:

- With `voxel.body` present, the voxel body owns the grid and the physics body.
- Without it, the model realisation owns a bare voxel grid.
- Adding or removing `voxel.body` at a structural boundary copies the cells
  and palette across the transition, creates no second grid, and invalidates
  the old handles. Backend handles are not stable across that change.

Runtime voxel instances own independent mutable grids: destroying one crate
never touches another or the `.vox` asset. Immutable source data is shared;
copy-on-write waits for profiling.

On splitting, the surviving source entity keeps its behaviours and children.
New fragments receive voxel rendering and physics plus group and activation
inheritance only, never cloned gameplay behaviour. If the source is removed,
normal subtree destruction applies and references to it become invalid rather
than retargeted. `Scene::voxel_body_splits` (on `voxel_stage::Stage`) reports source and fragment
handles, and consumers check liveness.

## Realisation

`voxel_stage::realize_document` turns records into runtime objects through the
typed `Scene` API, and is the single path used by both the editor preview and
the game. The walk (entity order, parent lookup, nested instances, the depth
limit and the cleanup of a failed realization) is `voxel_scene`'s `realize`; the
component adapters live on the stage, and the runtime constructs behaviours
through the `ComponentRegistry`'s factories:

1. Create entities in document order, then apply parenting.
2. Realise prefab instances recursively, applying overrides.
3. Create components through registered adapters.
4. Resolve references against the instance context.
5. Construct behaviours, apply properties, validate the batch.
6. Initialise behaviours once, in entity handle order then component id order.

Every object created by one operation is tracked, so an asset or component
failure destroys exactly what that operation created and leaves the scene as
it was. Behaviour initialisation therefore always sees a complete hierarchy
with resolved references.

## Behaviour lifecycle

```text
construct -> apply properties -> resolve references -> validate batch
          -> initialize (once) -> enable/disable follow activation
          -> fixed_update / update while initialised and enabled
          -> disable -> destroy
```

The stages are the `Behavior` trait's methods: `apply_property`, `apply_entity`
and `apply_component`, `validate`, `initialize`, `enable` and `disable`,
`fixed_update`, `update` and `destroy`, each taking a `BehaviorContext` that
carries the scene, the runtime, the assets and the input, and returning
`EngineResult`. Every method has a default that does nothing. Constructors, the
registered factories, have no scene side effects. Initialisation does not imply that
another behaviour has initialised; cross-object work begins after the batch
barrier. There is no editable execution priority: application-level
coordination handles specific ordering.

Per fixed step: application fixed update, behaviour fixed updates, physics,
then that step's physics and destruction events. Per rendered frame:
application update, behaviour frame updates, user interface, structural
boundary, transform resolution, interpolation, frame snapshot, draw. Behaviour
fixed updates stay inside the existing simulation gate, and event handlers
never mutate the solver while it steps.

At the structural boundary the runtime detaches pending requests, flushes
destruction and removals, then realises additions, revalidating parents and
references and rejecting requests whose owner is gone. Destruction requested
from a callback is queued for the next boundary and never recursively flushed.
Rollback covers allocation, validation and reference resolution; a game
callback's own side effects cannot be rolled back. A callback that returns an
`Err` rolls a scene load back, and from an update ends the frame loop with the
error reported.

Runtime prefab spawning is two-stage: submit asset, placement and overrides,
call `Runtime::spawn` with a `SpawnRequest`, receive a `SpawnToken`, and read `Runtime::spawn_result` for the root handle once the batch is realised and
initialised at the post-user-interface boundary. Newly spawned behaviours
first update on the following frame or step. Initial scene setup realises
synchronously before the frame loop starts.

Communication is typed component references for direct calls, plus buffered
engine events for contacts and voxel destruction that carry handles and copied
values, never borrowed pointers into mutable storage. Subscriptions are scoped
to the scene and the owning behaviour and are discarded when it is destroyed.
Events produced while dispatching wait for the next delivery boundary. There
is no global string message bus; game-specific events are game code.

## Scene transitions and session state

Scene replacement is queued for the structural boundary. The new scene's data
and dependencies are parsed and validated before the current scene is torn
down, so invalid input leaves the running scene alone. After teardown a
realisation failure enters a reported empty state; there is no transactional
rollback of a destroyed scene and no double residency of two complete worlds.

Session state belongs to the application object that outlives scenes. There
are no persistent scene entities and no automatic cross-scene reference
repair: the game passes ordinary values into the next scene's spawn
configuration. Unload clears subscriptions and invalidates old handles.

## Saving

A save writes the complete validated document to a uniquely named temporary
file in the destination directory, flushes and closes it, then replaces the
target through the platform's replacement operation. The original is never
truncated first. The previous version is kept under `.voxel-editor/`, and a
failed save reports the error and leaves the document dirty.

An atomic namespace replacement is not a power-loss guarantee; the platform
failure cases are handled and tested instead of claimed away. External
modification since open or last save is detected and offers reload or Save As
rather than silently overwriting. Each file save is independent, and Save and
Play launches only after every required save succeeds. Moving an asset with a
sidecar is two files, so it goes through a recoverable operation record.

## External Rust projects

A game is an external Cargo project that depends on the `voxel_engine` crate
by path and registers its behaviours in its own executable. Its `main` builds a
`ComponentRegistry`, registers the behaviours, and calls
`export_schema_if_requested(&registry, &arguments)` before any window or device
exists: with `--voxel-export-schema <path>` it writes the schema and returns
`true`, and `main` exits without constructing behaviours or starting gameplay.
Otherwise it hands the registry to `run`. The engine parses no arguments in
`export_schema_if_requested` beyond that option.

The schema file carries the engine schema protocol version, the game build id
and a fingerprint of the registered types. The executable reports the same
identifiers. The editor keeps the last valid schema after a failed build,
marks it stale, and blocks Play when the binary and schema do not match.
Cargo output is shown through the existing console process capture. Editing
serialised property values never needs a rebuild; changing Rust does.

Registration is explicit: a behaviour module has a `register` function, and
`src/behaviors/mod.rs` lists every module and calls each one from
`register_all`. `voxel behavior new` and the editor write the module and
regenerate that list, in name order, so adding a behaviour touches those two
files and never the manifest. The build that follows re-exports the schema,
which is what makes the new component appear in the inspector.

Build and Play runs build, schema refresh, the required document saves, then
launch. Plain Play uses the last successful matching build and shows its
identity. No game code is loaded into the editor process and no game project
lives in this repository.

## Editor

Panels issue undoable commands against authored data; the live preview is
disposable and never the source of truth. Selection, history, property editing
and preview mapping are keyed by persistent entity and component ids, so
component add and remove and property edits all participate in undo and redo,
and one drag stays one history entry.

Registered component adapters provide runtime realisation, preview updates,
gizmos and, where useful, a specialised inspector; anything else uses the
generic inspector driven by the registry. Shared document and viewport code
carries no per-component switches. Built-in components can preview themselves;
gameplay behaviours are inert authored data in the editor.

The document workflow is New Scene, Open Scene, Save Scene, Save As, and the
same operations for prefab documents. Play is Save and Play: the selected
scene and any dirty referenced prefab documents are saved, then the game is
launched in the asset root with `--scene <scene path>`, which is how it finds
its project: the game resolves the project from the directory it is started
in, and neither the editor nor the CLI passes a project path. An untitled
document needs a destination first; cancelling or any failure cancels Play.
Unrelated documents are not saved. Without `--scene` the game may use the
project's configured startup scene.

There is one active gameplay scene. Additive loading, streaming, cross-scene
references and runtime save games are separate features.

### Editor play mode

The editor never runs a scene itself and has no `--play` mode: it launches the
project's `game_executable` as a separate process and parks its window over
the Game panel on Windows. A project without a `game_executable` cannot be
played and Play says so.

## Worked example: a door

1. Create an entity named `Door`. It gets an id and a transform.
2. Drag `props/door.vox` onto it: a `voxel.model` component referencing the
   asset id, and a `voxel.body` component set to `dynamic`.
3. Add a child entity `Panel` with its own transform and `voxel.model`.
4. Add Component, `game.door`, on `Door`. Its registered schema exposes
   `open_speed` (float, default `1.5`) and `panel` (entity reference).
5. Set `panel` to the `Panel` child. The reference stores an empty instance
   chain and `Panel`'s entity id, because both live in the same document.
6. Save as `prefabs/door.prefab`. A `.meta` sidecar gives the prefab its asset
   id.
7. Drag the prefab into `scenes/hall.scene` twice. Each placement is a
   `PrefabInstanceRecord` with its own instance id and transform.
8. Set `open_speed` to `0.8` on the second instance. That writes one
   `PropertyOverride` keyed by the door entity id, the behaviour component id
   and the property key `open_speed`; the first instance is untouched.
9. Press Play. The scene saves, the game launches in the asset root with
   `--scene`, and each instance resolves `panel` to its own `Panel` entity
   because resolution runs inside that instance's context.
10. Change the Rust and rebuild: the schema is re-exported and refreshed, and
    both authored values survive because they are keyed by stable ids.
