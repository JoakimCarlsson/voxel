# Guid

```cpp
#include <voxel/guid.hpp>
```

A random 128-bit identifier. The same type identifies assets, authored
entities, component records and prefab instances, so an identity survives
renames, reordering and reparenting. Runtime [handles](../core/handle.md) stay
generational and are never serialised in its place.

## `Guid`

| Member | Notes |
| --- | --- |
| `std::uint64_t high` | |
| `std::uint64_t low` | |
| `bool valid() const noexcept` | `constexpr`. False only for the default-constructed value. |
| `operator==`, `operator<=>` | `constexpr`, defaulted, so a `Guid` orders deterministically. |

`GuidHash` makes it a key for `std::unordered_map` and `std::unordered_set`.

## Functions

| Function | Notes |
| --- | --- |
| `Guid generate_guid()` | A new random identifier, never the invalid value. Thread-local generator. |
| `std::string to_string(Guid value)` | 32 lowercase hex digits. |
| `std::optional<Guid> guid_from_string(std::string_view text)` | Empty when the text is not 32 hex digits. |

## Example

```cpp
const voxel::Guid id = voxel::generate_guid();
const std::string text = voxel::to_string(id);
const std::optional<voxel::Guid> parsed = voxel::guid_from_string(text);
```

See also: [Entity document](entity-document.md),
[Asset metadata](asset-meta.md), [Authoring model](../../authoring.md).
