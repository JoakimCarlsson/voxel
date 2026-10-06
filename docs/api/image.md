# Image

```rust
use voxel_image::{PngError, encode_png};
```

The `voxel_image` crate holds the one thing the engine does with a block of
pixels: write a PNG. There is no image type; the encoder takes the dimensions
and the bytes.

## `encode_png`

```rust
pub fn encode_png(width: u32, height: u32, pixels: &[u8]) -> Result<Vec<u8>, PngError>;
```

Returns the encoded file as bytes. `pixels` holds eight bits per channel, four
channels in red, green, blue, alpha order, the top row first, `width * height * 4`
bytes; extra bytes beyond that are ignored.

The row order and channel order are the ones a readback from the renderer
produces and the ones a PNG stores, so neither end has to flip or swizzle.

| `PngError` | When |
| --- | --- |
| `Empty` | The width or the height is zero, or there are no pixels. |
| `Short` | There are fewer pixel bytes than the dimensions need. |

`PngError` implements `Display` and `std::error::Error`.

The encoder emits 8-bit RGBA and deflates with stored blocks only. The file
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
