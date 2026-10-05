# Ui types

```cpp
#include <voxel/ui_types.hpp>
```

`Color4` is straight red, green, blue and alpha. `modulated` multiplies two
colours, which is how `Node::effective_modulate` tints a whole subtree, and
`with_alpha` replaces the alpha channel alone.

A `TextureId` is an opaque handle for an interface texture; `no_texture` is the
empty value.

## Drawing

The control tree draws itself in Rust. A `Ui` that has `enable_drawing` records
what it draws as vertices, indices and commands, with a TrueType glyph atlas
rasterised on demand from the first common system font, and `present` hands the
result to the renderer's interface pass, which replays it over the frame in one
alpha-blended pipeline with a scissor per command.

Rounded rectangles and their borders are not tessellated. The vertex carries the
rectangle's centre, half extents, corner radius and stroke width, and the
fragment shader evaluates a rounded-box signed distance field and antialiases it
with `fwidth`, so corners stay clean at any size and a border costs the same
four vertices as a fill. Text is measured and drawn from the same glyph cache,
so layout and drawing never disagree. Without a font a `Ui` measures with fixed
ratios and records nothing.
