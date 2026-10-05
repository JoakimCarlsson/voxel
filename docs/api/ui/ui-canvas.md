# Canvas

```cpp
#include <voxel/ui_canvas.hpp>
```

`Canvas` is the drawing surface the interface renders through. It is an
abstract interface so the control tree never names a graphics backend: the
engine supplies its own implementation over its 2D pass when a window exists,
and `NullCanvas` otherwise.

```cpp
class Canvas {
    void push_offset(Vec2 delta);
    void pop_offset();

    virtual void push_clip(const Rect2& rect) = 0;
    virtual void pop_clip() = 0;

    virtual void fill_rect(const Rect2&, Color4, float corner_radius) = 0;
    virtual void stroke_rect(const Rect2&, Color4, Stroke) = 0;
    virtual void fill_texture_rect(const Rect2&, TextureId, const Rect2& uv,
                                   Color4 modulate) = 0;
    virtual void draw_line(Segment, Color4, float width) = 0;
    virtual void draw_text(Vec2, std::string_view, float font_size, Color4) = 0;

    virtual Vec2 measure_text(std::string_view, float font_size) const = 0;
    virtual FontMetrics metrics(float font_size) const = 0;

    virtual TextureId create_texture(const Image&) = 0;
    virtual void destroy_texture(TextureId) = 0;
};
```

Controls draw in their own local coordinates. `Ui::draw` pushes each control's
position as it descends, and the implementation adds `offset()` when it emits.
The offset stack is handled by the base class; a backend only has to add it.

`Stroke` carries an outline's width and corner radius, and `Segment` a line's
two endpoints, so neither call can have its arguments transposed.

`Color4` is straight red, green, blue and alpha. `modulated` multiplies two
colours, which is how `Control::effective_modulate` tints a whole subtree, and
`with_alpha` replaces the alpha channel alone.

A `TextureId` is an opaque handle produced by `create_texture` from a
[`voxel::Image`](../image.md); `no_texture` is the empty value. The handle is
only meaningful to the canvas that produced it, and the canvas owns the
underlying resource until `destroy_texture`.

Text measurement is part of the interface because layout needs it:
`Label::get_minimum_size` measures before anything is drawn, and containers
need that answer to place the label at all.

## The engine backend

`DrawCanvas` builds a backend-agnostic `DrawData`: interleaved vertices, a
32-bit index buffer, and draw commands carrying a clip rectangle and a texture.
`UiCanvas` hands it to the renderer each frame, and the Rust interface pass
uploads it into its vertex and index buffers and replays it over the frame
with one wgpu pipeline, alpha blending and a scissor per command.

Each vertex carries its rectangle's centre, half extents, corner radius and
stroke width alongside position, UV and colour. The fragment shader branches on
a mode: a plain textured quad, a rounded-box signed distance field for fills
and strokes, or a glyph sampled from the font atlas's alpha channel. Antialiasing
comes from `fwidth` on the distance field rather than from extra geometry.

Glyphs come from `FontAtlas`, which rasterises with stb_truetype on demand and
packs into a growing RGBA atlas; the atlas is re-uploaded only when a new glyph
has been baked. A white block reserved in its corner is what untextured
geometry samples, so a frame with no images is a single texture binding.

## NullCanvas

`NullCanvas` discards every draw call and answers measurement with a fixed
advance per byte and a fixed line height. It exists so `Ui` works with no
canvas set, which keeps headless tests, and the headless run mode, free of a
window and a device. Its metrics are deterministic, so layout tests assert
exact numbers.
