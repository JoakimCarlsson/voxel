# Image

```cpp
#include <voxel/image.hpp>
```

A block of pixels and the one thing the engine does with it: write a PNG.

## `voxel::Image`

| Field | Meaning |
| --- | --- |
| `std::uint32_t width` | |
| `std::uint32_t height` | |
| `std::vector<std::uint8_t> pixels` | Eight bits per channel, four channels in red, green, blue, alpha order, the top row first. |

| Member | Notes |
| --- | --- |
| `bool empty() const` | True when either side is zero or there are no pixels. |
| `std::size_t expected_bytes() const` | `width * height * 4`, what `pixels` must hold. |

The row order and channel order are the ones a readback from the renderer
produces and the ones a PNG stores, so neither end has to flip or swizzle.

## Functions

| Function | Notes |
| --- | --- |
| `std::string write_png(const Image& image)` | The encoded file as bytes. Throws `std::invalid_argument` when the image is empty or holds fewer than `expected_bytes()`. |
| `void save_png(const Image& image, const std::filesystem::path& path)` | `write_png` written to a file. |

The encoder is the Rust crate `voxel_image`, reached through `voxel_png_encode`;
`write_png` only hands it the pixels and raises its failure as the exception
above. It emits 8-bit RGBA, and deflates with stored blocks only. The file
is larger than a compressed one and every reader still takes it, which is the
trade a screenshot can afford and which keeps a compression library out of the
engine's dependencies.

## Getting one

`RunOptions::screenshot` names a file for `run` to write one frame to, taken
from the renderer's own colour attachment rather than from the window:

```sh
voxel run --screenshot shot.png --after 120
```

See also: [Engine](engine.md), [The command line](../cli.md).
