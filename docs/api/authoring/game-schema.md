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

The game's `main` registers its types, then calls
[`run_tooling`](../engine.md), which handles `--voxel-export-schema <path>`
and `--voxel-identity` before any window or device exists. A successful build
exports the schema beside the executable; the editor compares `build_id`
against the executable's current identity, marks a stale schema, and blocks
Play on a mismatch.

See also: [Component types](component-type.md),
[Engine](../engine.md), [Authoring model](../../authoring.md).
