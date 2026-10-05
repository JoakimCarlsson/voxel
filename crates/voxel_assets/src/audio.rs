//! Reading audio files into clips and clip information.

use std::path::Path;

use voxel_audio::{Clip, ClipInfo, Format, Stream, WavStream, decode_wav};

/// The path with forward slashes, as shown in messages.
fn generic(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

/// The format of an audio file, or the reason it is not supported.
fn format_of(path: &Path) -> Result<Format, String> {
    match Format::of(path) {
        Format::Unknown => Err(format!("unsupported audio file {}", generic(path))),
        format => Ok(format),
    }
}

/// Decodes an audio file into a clip.
pub(crate) fn load_clip(path: &Path) -> Result<Clip, String> {
    let format = format_of(path)?;
    let bytes = std::fs::read(path).map_err(|_| format!("could not open {}", generic(path)))?;
    let decoded = if format == Format::Wav {
        decode_wav(&bytes)
    } else {
        voxel_audio_device::decode(&bytes, format)
    };
    decoded.map_err(|failure| format!("{}: {}", generic(path), failure.message()))
}

/// Reads the shape of an audio file without decoding it.
pub(crate) fn read_clip_info(path: &Path) -> Result<ClipInfo, String> {
    let format = format_of(path)?;
    let stream: Box<dyn Stream> = if format == Format::Wav {
        Box::new(WavStream::open(path).map_err(|failure| failure.message().to_owned())?)
    } else {
        voxel_audio_device::open_stream(path, format)
            .map_err(|failure| format!("{}: {}", generic(path), failure.message()))?
    };
    Ok(*stream.info())
}
