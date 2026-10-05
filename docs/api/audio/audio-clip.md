# Audio clips

```cpp
#include <voxel/audio_clip.hpp>
```

An `AudioClip` is immutable decoded audio: interleaved 32-bit float samples
plus the metadata describing them. Clips are the only thing the mixer plays;
everything else in the audio module refers to one.

## Formats

WAV, FLAC and MP3 are the supported source formats. `audio_format_of(path)`
classifies a path and `is_audio_extension(path)` answers whether the project
tree should treat it as audio at all. `audio_extensions()` lists the three
extensions so a panel or a file dialog does not hard-code them.

WAV decodes in the engine itself, so a build without the audio backend still
loads and mixes it. FLAC and MP3 need the Rust decoder driver, which
`VOXEL_ENABLE_AUDIO` builds; `audio_decoding_available(format)` reports which
formats this build can read. Ogg Vorbis and Opus are deferred until the project
picks its shipping format.

## `AudioClipInfo`

| Member | Default | Notes |
| --- | --- | --- |
| `format` | `Unknown` | |
| `sample_rate` | 48000 | The clip's own rate; the mixer resamples. |
| `channels` | 1 | Mono and stereo are what the first mixer uses. |
| `frames` | 0 | Length in frames, not samples. |
| `policy` | `Decompressed` | See below. |

`duration_seconds()` and `byte_size()` are derived.

## `AudioClip`

`AudioClip{info, samples}` takes ownership of the sample vector and repairs the
metadata: a zero channel count becomes 1, a zero sample rate becomes the
default, and a frame count that disagrees with the sample vector is replaced by
the count the samples actually hold.

| Method | Notes |
| --- | --- |
| `info`, `frames`, `channels`, `sample_rate`, `empty` | Metadata. |
| `samples()` | The interleaved samples. |
| `sample(frame, channel)` | Zero outside the clip, so callers need no bounds check. |

## Decoding

```cpp
[[nodiscard]] AudioClip decode_audio(std::span<const std::byte>, AudioFormat);
[[nodiscard]] AudioClip load_audio_clip(const std::filesystem::path&);
[[nodiscard]] AudioClipInfo read_audio_clip_info(const std::filesystem::path&);
```

`read_audio_clip_info` reads only the header, which is what decides whether a
file is worth decoding whole. It returns `Automatic` as the policy, leaving the
decision to `resolved_stream_policy`.

All three throw `std::runtime_error` naming the file and the problem. Games should
load through [`AssetLibrary::audio_clip`](../asset-library.md) instead, which
caches by path and resolves asset references; the audio backend never opens a
project path of its own.

## Streaming policy

```cpp
[[nodiscard]] AudioStreamPolicy
resolved_stream_policy(AudioStreamPolicy requested, const AudioClipInfo&);
```

`Automatic` becomes `Stream` once a clip runs 12 seconds or takes 2 MiB
decoded, and `Decompressed` otherwise, so short effects are decoded up front
and music and ambience stream. An explicit policy is returned unchanged, and an
asset's `.meta` sidecar is where that explicit choice is authored, so the same
file streams the same way wherever it is played.

A streamed file is never an `AudioClip`:
[`AudioWorld::add_streaming_clip`](audio-world.md) keeps the path and decodes
into a bounded ring as the voice consumes it.

## Test tones

`make_audio_tone(frequency_hz, seconds, sample_rate, channels)` builds a sine
clip. It exists so tests and the offline mixer have deterministic input without
a file on disk.

See also: [Audio values](audio.md), [Audio world](audio-world.md),
[Asset library](../asset-library.md).
