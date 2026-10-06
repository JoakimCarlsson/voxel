# Game schema

```rust
use voxel_engine::{export_game_schema, export_schema_if_requested, save_game_schema};
use voxel_document::{GameSchema, read_game_schema, write_game_schema};
```

How an external game's component types reach the editor. The game exports its
registered types as data; the editor reads that data and can edit authored
values without running any game code.

## `GameSchema`

| Field | Notes |
| --- | --- |
| `protocol_version: u32` | Must equal `SCHEMA_PROTOCOL_VERSION`. |
| `build_id: String` | The identity of the executable that exported it. |
| `fingerprint: String` | `ComponentRegistry::fingerprint()` at export time. |
| `types: Vec<ComponentSchema>` | The `Game` types only. |

## Functions

| Function | Notes |
| --- | --- |
| `export_game_schema(&ComponentRegistry, build_id: String) -> GameSchema` | `voxel_engine`. |
| `write_game_schema(&GameSchema) -> String` | `voxel_document`. |
| `read_game_schema(&str) -> Result<GameSchema, String>` | Rejects another protocol version. |
| `save_game_schema(&GameSchema, &Path) -> EngineResult` | `voxel_engine`. Replaces the file atomically. |
| `read_schema_state(root, &ProjectSettings) -> SchemaState` | `voxel_authoring::registry`. Reads and judges the project's exported schema: `Missing`, `Fresh`, `Stale` or `Unreadable`. |
| `load_registry(root, &ProjectSettings, SchemaPolicy) -> LoadedRegistry` | `voxel_authoring::registry`. The built-in types plus the game types of a fresh schema; `SchemaPolicy::Require` refuses a stale or unreadable one, `Report` applies it and says so. |
| `Registry::apply_game_schema(&GameSchema)` | Replaces every `Game` type in the registry, leaving the engine types alone. |
| `executable_identity(&Path) -> String` | A hash of the file's size and modification time. Empty when the file cannot be read. |

## Transport

A project's own component types are compiled into its executable, so only that
process can export them. The game's `main` registers its types, and answers
`--voxel-export-schema <path>` itself by calling `export_schema_if_requested`
(`EXPORT_SCHEMA_OPTION` names the flag) before any window or device exists. It
returns `true` when it wrote the schema, in which case `main` returns without
running the game. The decision to exit belongs to the program, not to the
engine; the project template's `main` is written that way by **File, New
Project** and by `voxel project init`. A successful build exports the schema
beside the executable; the editor compares `build_id` against the executable's
current identity, marks a stale schema, and blocks Play on a mismatch.

See also: [Component types](component-type.md),
[Engine](../engine.md), [Authoring model](../../authoring.md).
