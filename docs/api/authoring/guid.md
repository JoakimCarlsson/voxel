# Guid

```rust
use voxel_engine::document::Guid;
```

A random 128-bit identifier. The same type identifies assets, authored
entities, component records and prefab instances, so an identity survives
renames, reordering and reparenting. Runtime [handles](../core/handle.md) stay
generational and are never serialised in its place.

## `Guid`

| Member | Notes |
| --- | --- |
| `high: u64`, `low: u64` | |
| `Guid::NONE` | The invalid value, which is also `Guid::default()`. |
| `valid(self) -> bool` | `const`. False only for `NONE`. |

It derives `Copy`, `Eq`, `Hash` and `Ord`, so a `Guid` is a key for `HashMap`,
`HashSet` and `BTreeMap` and orders deterministically.

## Functions

| Function | Notes |
| --- | --- |
| `Guid::generate() -> Guid` | A new random identifier, never the invalid value. |
| `to_text(self) -> String` | 32 lowercase hex digits. |
| `Guid::from_text(&str) -> Option<Guid>` | `None` when the text is not 32 hex digits. |

## Example

```rust
let id = Guid::generate();
let text = id.to_text();
let parsed = Guid::from_text(&text);
```

See also: [Entity document](entity-document.md),
[Asset metadata](asset-meta.md), [Authoring model](../../authoring.md).
