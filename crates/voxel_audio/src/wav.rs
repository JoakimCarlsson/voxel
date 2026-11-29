//! RIFF WAVE files: decoding a whole file from bytes, and streaming one from
//! disk. Integer PCM at 8, 16, 24 and 32 bits and IEEE float at 32 and 64 bits
//! are supported.

use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use crate::clip::{Clip, ClipInfo, Format, StreamPolicy};
use crate::error::Error;
use crate::span::FileSpan;
use crate::stream::Stream;

/// The format tag of integer PCM.
const FORMAT_PCM: u16 = 1;

/// The format tag of IEEE float.
const FORMAT_FLOAT: u16 = 3;

/// The format tag that says the real tag is in the extension.
const FORMAT_EXTENSIBLE: u16 = 0xFFFE;

/// The error for data that ends inside a header.
fn truncated() -> Error {
    Error::new("the audio file ends inside a header")
}

/// Reads a little-endian `u16` at an offset.
fn u16_at(bytes: &[u8], offset: usize) -> Result<u16, Error> {
    let end = offset.checked_add(2).ok_or_else(truncated)?;
    let field = bytes.get(offset..end).ok_or_else(truncated)?;
    Ok(u16::from_le_bytes([field[0], field[1]]))
}

/// Reads a little-endian `u32` at an offset.
fn u32_at(bytes: &[u8], offset: usize) -> Result<u32, Error> {
    let end = offset.checked_add(4).ok_or_else(truncated)?;
    let field = bytes.get(offset..end).ok_or_else(truncated)?;
    Ok(u32::from_le_bytes([field[0], field[1], field[2], field[3]]))
}

/// Reports whether `bytes` has `tag` at `offset`.
fn tag_is(bytes: &[u8], offset: usize, tag: &[u8; 4]) -> bool {
    offset
        .checked_add(4)
        .and_then(|end| bytes.get(offset..end))
        .is_some_and(|found| found == tag)
}

/// How samples are stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Encoding {
    /// Whether samples are IEEE floats rather than integers.
    floating: bool,
    /// The bits of one sample.
    bits: u16,
}

impl Encoding {
    /// Chooses the encoding of a format tag and width, or fails when the pair
    /// is not supported.
    fn new(format_tag: u16, bits: u16) -> Result<Self, Error> {
        if format_tag != FORMAT_PCM && format_tag != FORMAT_FLOAT {
            return Err(Error::new("only PCM and IEEE float WAV are supported"));
        }
        let floating = format_tag == FORMAT_FLOAT;
        let supported = if floating {
            matches!(bits, 32 | 64)
        } else {
            matches!(bits, 8 | 16 | 24 | 32)
        };
        if supported {
            Ok(Self { floating, bits })
        } else {
            Err(Error::new(format!("unsupported WAV sample width {bits}")))
        }
    }

    /// The bytes of one sample.
    fn stride(self) -> usize {
        usize::from(self.bits / 8)
    }

    /// Decodes the sample at the start of `field`, which must be `stride` bytes.
    fn decode(self, field: &[u8]) -> f32 {
        let array = |count: usize| -> [u8; 8] {
            let mut padded = [0_u8; 8];
            for (target, source) in padded.iter_mut().zip(field.iter().take(count)) {
                *target = *source;
            }
            padded
        };
        if self.floating {
            let padded = array(8);
            return if self.bits == 32 {
                f32::from_le_bytes([padded[0], padded[1], padded[2], padded[3]])
            } else {
                f64::from_le_bytes(padded) as f32
            };
        }
        let padded = array(4);
        match self.bits {
            8 => (f32::from(padded[0]) - 128.0) / 128.0,
            16 => f32::from(i16::from_le_bytes([padded[0], padded[1]])) / 32768.0,
            24 => {
                let value = i32::from_le_bytes([padded[0], padded[1], padded[2], 0]);
                let extended = if value & 0x0080_0000 != 0 {
                    value | -0x0100_0000
                } else {
                    value
                };
                extended as f32 / 8_388_608.0
            }
            _ => {
                i32::from_le_bytes([padded[0], padded[1], padded[2], padded[3]]) as f32
                    / 2_147_483_648.0
            }
        }
    }
}

/// What the `fmt ` and `data` chunks of a WAV file say.
struct Layout {
    /// The format tag, resolved through the extension when extensible.
    format_tag: u16,
    /// Samples per frame.
    channels: u16,
    /// Frames per second.
    sample_rate: u32,
    /// The bits of one sample.
    bits: u16,
    /// Where the sample data starts.
    data_offset: usize,
    /// The size of the sample data that is present.
    data_size: usize,
}

/// Scans the chunks of a whole WAV file.
fn scan(bytes: &[u8]) -> Result<Layout, Error> {
    if bytes.len() < 12 || !tag_is(bytes, 0, b"RIFF") || !tag_is(bytes, 8, b"WAVE") {
        return Err(Error::new("the file is not a RIFF/WAVE stream"));
    }
    let mut layout = Layout {
        format_tag: 0,
        channels: 0,
        sample_rate: 0,
        bits: 0,
        data_offset: 0,
        data_size: 0,
    };
    let mut cursor = 12_usize;
    while cursor + 8 <= bytes.len() {
        let size = u32_at(bytes, cursor + 4)? as usize;
        let body = cursor + 8;
        if tag_is(bytes, cursor, b"fmt ") {
            layout.format_tag = u16_at(bytes, body)?;
            layout.channels = u16_at(bytes, body + 2)?;
            layout.sample_rate = u32_at(bytes, body + 4)?;
            layout.bits = u16_at(bytes, body + 14)?;
            if layout.format_tag == FORMAT_EXTENSIBLE && size >= 40 {
                layout.format_tag = u16_at(bytes, body + 24)?;
            }
        } else if tag_is(bytes, cursor, b"data") {
            layout.data_offset = body;
            layout.data_size = size.min(bytes.len() - body);
        }
        cursor = body + size + (size % 2);
    }
    if layout.channels == 0 || layout.sample_rate == 0 || layout.bits == 0 || layout.data_size == 0
    {
        return Err(Error::new("the WAV stream has no usable fmt/data pair"));
    }
    Ok(layout)
}

/// The shape of a WAV file read from its header.
pub fn probe(bytes: &[u8]) -> Result<ClipInfo, Error> {
    let layout = scan(bytes)?;
    let encoding = Encoding::new(layout.format_tag, layout.bits)?;
    let total = layout.data_size / encoding.stride();
    Ok(ClipInfo {
        format: Format::Wav,
        sample_rate: layout.sample_rate,
        channels: u32::from(layout.channels),
        frames: (total / usize::from(layout.channels)) as i64,
        policy: StreamPolicy::Decompressed,
    })
}

/// Decodes a whole WAV file.
pub fn decode(bytes: &[u8]) -> Result<Clip, Error> {
    let layout = scan(bytes)?;
    let encoding = Encoding::new(layout.format_tag, layout.bits)?;
    let stride = encoding.stride();
    let channels = usize::from(layout.channels);
    let frames = layout.data_size / stride / channels;
    let data = bytes
        .get(layout.data_offset..layout.data_offset + frames * channels * stride)
        .ok_or_else(truncated)?;
    let samples = data
        .chunks_exact(stride)
        .map(|field| encoding.decode(field))
        .collect();
    let info = ClipInfo {
        format: Format::Wav,
        sample_rate: layout.sample_rate,
        channels: u32::from(layout.channels),
        frames: frames as i64,
        policy: StreamPolicy::Decompressed,
    };
    Ok(Clip::new(info, samples))
}

/// A WAV file streamed from disk, or from a byte range of a file.
pub struct WavStream {
    /// The open file or range.
    file: FileSpan,
    /// The shape of the stream.
    info: ClipInfo,
    /// How samples are stored.
    encoding: Encoding,
    /// Where the sample data starts in the file.
    data_offset: u64,
    /// The frame the next read returns.
    cursor: i64,
    /// Bytes read from the file before decoding.
    scratch: Vec<u8>,
}

/// The header fields a [`WavStream`] collects while walking the chunks.
#[derive(Default)]
struct Header {
    /// The format tag.
    format_tag: u16,
    /// Samples per frame.
    channels: u16,
    /// Frames per second.
    sample_rate: u32,
    /// The bits of one sample.
    bits: u16,
    /// Where the sample data starts.
    data_offset: u64,
    /// The size of the data chunk.
    data_size: u32,
}

/// Reads up to `buffer.len()` bytes, stopping early only at the end of the file.
/// Returns how many were read.
fn read_fully(file: &mut FileSpan, buffer: &mut [u8]) -> usize {
    let mut filled = 0;
    while filled < buffer.len() {
        match file.read(&mut buffer[filled..]) {
            Ok(0) | Err(_) => break,
            Ok(count) => filled += count,
        }
    }
    filled
}

/// Reads a four-byte chunk tag, or `None` at the end of the file.
fn read_tag(file: &mut FileSpan) -> Option<[u8; 4]> {
    let mut tag = [0_u8; 4];
    (read_fully(file, &mut tag) == 4).then_some(tag)
}

/// Reads a little-endian chunk size; an incomplete size reads as zero.
fn read_size(file: &mut FileSpan) -> u32 {
    let mut size = [0_u8; 4];
    if read_fully(file, &mut size) == 4 {
        u32::from_le_bytes(size)
    } else {
        0
    }
}

/// Moves the file position forward, reporting whether it could.
fn skip(file: &mut FileSpan, count: u64) -> bool {
    i64::try_from(count)
        .ok()
        .is_some_and(|offset| file.seek(SeekFrom::Current(offset)).is_ok())
}

/// The current file position.
fn position(file: &mut FileSpan) -> u64 {
    file.stream_position().unwrap_or(0)
}

impl WavStream {
    /// Opens a WAV file and reads its header.
    pub fn open(path: &Path) -> Result<Self, Error> {
        let shown = path.display().to_string();
        let file =
            FileSpan::whole(path).map_err(|_| Error::new(format!("could not open {shown}")))?;
        Self::from_span(file, &shown)
    }

    /// Reads the header of a WAV file held in a byte range of a file; `shown`
    /// names it in errors.
    pub fn from_span(mut file: FileSpan, shown: &str) -> Result<Self, Error> {
        if read_tag(&mut file).is_none_or(|tag| &tag != b"RIFF") {
            return Err(Error::new(format!("{shown} is not a RIFF stream")));
        }
        read_size(&mut file);
        if read_tag(&mut file).is_none_or(|tag| &tag != b"WAVE") {
            return Err(Error::new(format!("{shown} is not a WAVE stream")));
        }
        let header = Self::read_chunks(&mut file);
        if header.channels == 0
            || header.sample_rate == 0
            || header.bits == 0
            || header.data_size == 0
        {
            return Err(Error::new(format!("{shown} has no usable fmt/data pair")));
        }
        let encoding = Encoding::new(header.format_tag, header.bits)
            .map_err(|error| Error::new(format!("{shown}: {}", error.message())))?;
        let frames =
            i64::from(header.data_size) / encoding.stride() as i64 / i64::from(header.channels);
        let info = ClipInfo {
            format: Format::Wav,
            sample_rate: header.sample_rate,
            channels: u32::from(header.channels),
            frames,
            policy: StreamPolicy::Automatic,
        };
        let mut stream = Self {
            file,
            info,
            encoding,
            data_offset: header.data_offset,
            cursor: 0,
            scratch: Vec::new(),
        };
        stream.seek(0);
        Ok(stream)
    }

    /// Walks the chunks after the RIFF header, collecting the format and where
    /// the data starts.
    fn read_chunks(file: &mut FileSpan) -> Header {
        let mut header = Header::default();
        while let Some(tag) = read_tag(file) {
            let chunk = read_size(file);
            if &tag == b"fmt " {
                let mut body = vec![0_u8; chunk as usize];
                read_fully(file, &mut body);
                let at = |offset: usize| -> u16 {
                    match (body.get(offset), body.get(offset + 1)) {
                        (Some(&low), Some(&high)) => u16::from_le_bytes([low, high]),
                        _ => 0,
                    }
                };
                header.format_tag = at(0);
                header.channels = at(2);
                header.sample_rate = u32::from(at(4)) | (u32::from(at(6)) << 16);
                header.bits = at(14);
                if header.format_tag == FORMAT_EXTENSIBLE && chunk >= 40 {
                    header.format_tag = at(24);
                }
            } else {
                if &tag == b"data" {
                    header.data_offset = position(file);
                    header.data_size = chunk;
                }
                if !skip(file, u64::from(chunk) + u64::from(chunk % 2)) {
                    break;
                }
            }
        }
        header
    }
}

impl Stream for WavStream {
    /// The shape of the stream.
    fn info(&self) -> &ClipInfo {
        &self.info
    }

    /// Decodes the next frames; zero at the end.
    fn read(&mut self, interleaved: &mut [f32]) -> usize {
        let channels = self.info.channels as usize;
        let wanted = interleaved.len() / channels;
        let remaining = usize::try_from(self.info.frames - self.cursor).unwrap_or(0);
        let count = wanted.min(remaining);
        if count == 0 {
            return 0;
        }
        let stride = self.encoding.stride();
        self.scratch.resize(count * channels * stride, 0);
        let got = read_fully(&mut self.file, &mut self.scratch);
        let samples = got / stride;
        for (target, field) in interleaved
            .iter_mut()
            .zip(self.scratch.chunks_exact(stride))
            .take(samples)
        {
            *target = self.encoding.decode(field);
        }
        self.cursor += (samples / channels) as i64;
        samples / channels
    }

    /// Moves the read position, clamped to the file.
    fn seek(&mut self, frame: i64) {
        let wanted = frame.clamp(0, self.info.frames);
        let offset = self.data_offset
            + wanted as u64 * u64::from(self.info.channels) * self.encoding.stride() as u64;
        let _ = self.file.seek(SeekFrom::Start(offset));
        self.cursor = wanted;
    }
}
