# Game schema

```cpp
#include <voxel/game_schema.hpp>
```

How an external game's component types reach the editor. The game exports its
registered types as data; the editor reads that data and can edit authored
values without running any game code.

## `GameSchema`

| Member | Notes |
| --- | --- |
| `std::uint32_t protocol_version` | Must equal `schema_protocol_version`. |
| `std::string build_id` | The identity of the executable that exported it. |
| `std::string fingerprint` | `ComponentRegistry::fingerprint()` at export time. |
| `std::vector<ComponentTypeDescriptor> types` | The `Game` types only. |

## Functions

| Function | Notes |
| --- | --- |
| `GameSchema export_game_schema(const ComponentRegistry& registry, std::string build_id)` | |
| `std::string write_game_schema(const GameSchema& schema)` | |
| `GameSchema read_game_schema(std::string_view source)` | Rejects another protocol version. |
| `void save_game_schema(const GameSchema& schema, const std::filesystem::path& path)` | |
| `GameSchema load_game_schema(const std::filesystem::path& path)` | |
| `void apply_game_schema(const GameSchema& schema, ComponentRegistry& registry)` | Replaces every `Game` type in the registry, leaving the engine types alone. |
| `std::string executable_identity(const std::filesystem::path& executable)` | A hash of the file's size and modification time. Empty when the file cannot be read. |

## Transport

A project's own component types are compiled into its executable, so only that
process can export them. The game's `main` registers its types, and answers
`--voxel-export-schema <path>` itself by calling `export_game_schema` and
`save_game_schema` before any window or device exists. The flag name and the
decision to exit belong to the program, not to the engine; the project
template's `main` is written that way by **File, New Project** and by
`voxel project init`. A successful build exports the schema beside the
executable; the editor compares `build_id` against the executable's current
identity, marks a stale schema, and blocks Play on a mismatch.

See also: [Component types](component-type.md),
[Engine](../engine.md), [Authoring model](../../authoring.md).
