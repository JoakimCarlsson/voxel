# Ui types

```rust
use voxel_ui::{Color, Margins, Rect, Vec2};
```

`Color` is straight red, green, blue and alpha as `f32`, opaque white by
default. `modulated` multiplies two colours, which is how
`World::effective_modulate` tints a whole subtree, and `with_alpha` replaces the
alpha channel alone. `Vec2`, `Rect` (position and size, with `contains`,
`intersection`, `grow` and `center`) and `Margins` (left, top, right, bottom,
with `size()`) are the plain geometry the tree is laid out in.

Textures are opaque `u64` identifiers; zero is the empty value, which draws
from the glyph atlas.

## Drawing

The control tree draws itself. An interface that has `enable_drawing` records
what it draws as vertices, indices and commands in a `ListPainter`, with a
TrueType glyph atlas rasterised on demand from the first common system font
(`find_system_font`). The engine hands the result to the renderer's interface
pass, which replays it over the frame in one alpha-blended pipeline with a
scissor per command.

Rounded rectangles and their borders are not tessellated. The vertex carries the
rectangle's centre, half extents, corner radius and stroke width, and the
fragment shader evaluates a rounded-box signed distance field and antialiases it
with `fwidth`, so corners stay clean at any size and a border costs the same
four vertices as a fill. Text is measured and drawn from the same glyph cache,
so layout and drawing never disagree. Without a font the interface measures with
fixed ratios (`NullPainter`) and records nothing.
