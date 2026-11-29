# Audio clips

```rust
use voxel_engine::audio::{Clip, ClipInfo, Format, StreamPolicy};
```

A `Clip` is immutable decoded audio: interleaved 32-bit float samples plus the
metadata describing them. Clips are the only thing the mixer plays; everything
else in the audio module refers to one.

## Formats

WAV, FLAC and MP3 are the supported source formats. `Format::of(path)`
classifies a path by its extension, ignoring case, and returns `Format::Unknown`
for anything else. `Format::key()` is the lower-case name. Whether the project
tree treats a file as audio at all is `voxel_project::is_audio_path`, and
`voxel_project::AUDIO_EXTENSIONS` lists the three extensions so a panel or a
file dialog does not hard-code them.

WAV decodes in `voxel_audio` itself. FLAC and MP3 decode through the
`voxel_audio_device` crate, whose `DecoderOpener` is what a world opens streams
with; a world built directly with `WavOpener` can stream only WAV. Both read a
`voxel_audio::FileSpan`, a byte range of a file, so a stream can be a whole
file (`WavStream::open`, `open_stream`) or a file packed inside another
(`WavStream::from_span`, `open_stream_span`). Ogg Vorbis
and Opus are deferred until the project picks its shipping format.

## `ClipInfo`

| Field | Default | Notes |
| --- | --- | --- |
| `format` | `Unknown` | |
| `sample_rate` | 48000 | The clip's own rate; the mixer resamples. |
| `channels` | 1 | Mono and stereo are what the mixer uses. |
| `frames` | 0 | Length in frames, not samples. |
| `policy` | `Decompressed` | See below. |

`duration_seconds()` and `byte_size()` are derived.

## `Clip`

`Clip::new(info, samples)` takes ownership of the sample vector and repairs the
metadata: a zero channel count becomes 1, a zero sample rate becomes the
default, and a frame count that is not positive or exceeds the samples becomes
the count the samples actually hold.

| Method | Notes |
| --- | --- |
| `info()`, `frames()`, `channels()`, `sample_rate()` | Metadata. |
| `samples()` | The interleaved samples. |
| `sample(frame, channel)` | Zero outside the clip, so callers need no bounds check. |

## Decoding

```rust
pub fn decode_wav(bytes: &[u8]) -> Result<Clip, Error>;
pub fn probe_wav(bytes: &[u8]) -> Result<ClipInfo, Error>;
```

`voxel_audio_device::decode(bytes, format)` decodes every supported format the
same way.

`probe_wav` reads only the header, which is what decides whether a file is worth
decoding whole. `Error` carries a message naming the file and the problem
(`message()`, and it implements `Display`).

Games should load through [`AssetLibrary::audio_clip`](../asset-library.md)
instead, which caches by path and resolves asset references; the audio backend
never opens a project path of its own.

## Streaming policy

```rust
pub fn resolved_stream_policy(requested: StreamPolicy, info: &ClipInfo) -> StreamPolicy;
```

`Automatic` becomes `Stream` once a clip runs 12 seconds or takes 2 MiB
decoded, and `Decompressed` otherwise, so short effects are decoded up front
and music and ambience stream. An explicit policy is returned unchanged, and an
asset's `.meta` sidecar is where that explicit choice is authored, so the same
file streams the same way wherever it is played.

A streamed file is never a `Clip`:
[`AudioWorld::add_streaming_clip`](audio-world.md) keeps the path and decodes
into a bounded ring as the voice consumes it.

## Test tones

`tone(&Tone { frequency_hz, seconds, sample_rate, channels })` builds a sine
clip. It exists so tests and the offline mixer have deterministic input without
a file on disk.

See also: [Audio values](audio.md), [Audio world](audio-world.md),
[Asset library](../asset-library.md).
