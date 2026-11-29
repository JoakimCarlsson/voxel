//! Reading audio files into clips, clip information and streams, from disk or
//! from the mounted asset pack.

use std::path::Path;

use voxel_audio::{
    Clip, ClipInfo, Error, FileSpan, Format, Stream, StreamOpener, WavStream, decode_wav,
};
use voxel_document::{locate_file, read_file};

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
    let bytes = read_file(path)?;
    let decoded = if format == Format::Wav {
        decode_wav(&bytes)
    } else {
        voxel_audio_device::decode(&bytes, format)
    };
    decoded.map_err(|failure| format!("{}: {}", generic(path), failure.message()))
}

/// Opens an audio file for streaming decode, from the mounted asset pack when
/// the path lies below it.
fn open_stream(path: &Path) -> Result<Box<dyn Stream>, Error> {
    let format = format_of(path).map_err(Error::new)?;
    let shown = generic(path);
    let range = locate_file(path).map_err(Error::new)?;
    let span = FileSpan::open(&range.file, range.start, range.length)
        .map_err(|_| Error::new(format!("could not open {shown}")))?;
    if format == Format::Wav {
        Ok(Box::new(WavStream::from_span(span, &shown)?))
    } else {
        voxel_audio_device::open_stream_span(span, format)
            .map_err(|failure| Error::new(format!("{shown}: {}", failure.message())))
    }
}

/// Opens the streamed audio of an audio world wherever the asset library
/// reads it: a file on disk, or its range in the mounted asset pack.
#[derive(Clone, Copy, Debug, Default)]
pub struct AssetStreamOpener;

impl StreamOpener for AssetStreamOpener {
    /// Opens the file with the decoder of its format.
    fn open(&mut self, path: &Path) -> Result<Box<dyn Stream>, Error> {
        open_stream(path)
    }
}

/// Reads the shape of an audio file without decoding it.
pub(crate) fn read_clip_info(path: &Path) -> Result<ClipInfo, String> {
    let stream = open_stream(path).map_err(|failure| failure.message().to_owned())?;
    Ok(*stream.info())
}
