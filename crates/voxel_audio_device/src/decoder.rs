//! Decoding FLAC, MP3, Ogg Vorbis and WAV with Symphonia.

use std::io::{self, Cursor, Read, Seek, SeekFrom};
use std::path::Path;

use symphonia::core::codecs::CodecParameters;
use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo, TrackType};
use symphonia::core::io::{MediaSource, MediaSourceStream};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::units::Timestamp;
use voxel_audio::{Clip, ClipInfo, Error, FileSpan, Format, Stream, StreamPolicy};

/// A byte range of a file as a Symphonia media source.
struct SpanSource(FileSpan);

impl Read for SpanSource {
    /// Reads up to the end of the range.
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.0.read(buffer)
    }
}

impl Seek for SpanSource {
    /// Moves the read position within the range.
    fn seek(&mut self, target: SeekFrom) -> io::Result<u64> {
        self.0.seek(target)
    }
}

impl MediaSource for SpanSource {
    /// A range of a file can always be repositioned.
    fn is_seekable(&self) -> bool {
        true
    }

    /// The bytes in the range.
    fn byte_len(&self) -> Option<u64> {
        Some(self.0.byte_len())
    }
}

/// An open container and decoder that yields blocks of interleaved samples.
struct Session {
    /// The container reader.
    reader: Box<dyn FormatReader>,
    /// The codec of the chosen track.
    decoder: Box<dyn AudioDecoder>,
    /// The track being decoded.
    track_id: u32,
    /// The decoded block being consumed, interleaved.
    block: Vec<f32>,
    /// Samples of `block` already consumed.
    cursor: usize,
    /// Frames per second.
    sample_rate: u32,
    /// Samples per frame.
    channels: u32,
    /// Frames the container reports, or zero when it does not.
    frames: u64,
    /// Frames to discard from the next blocks, after an accurate seek that
    /// landed before its target.
    skip: u64,
}

/// Wraps a Symphonia error as an audio error.
fn invalid(error: SymphoniaError) -> Error {
    Error::new(error.to_string())
}

impl Session {
    /// Probes a source, opens a decoder for its audio track and decodes the
    /// first block to learn the sample rate and channel count.
    fn open(source: Box<dyn MediaSource>, format: Format) -> Result<Self, Error> {
        let stream = MediaSourceStream::new(source, Default::default());
        let mut hint = Hint::new();
        hint.with_extension(format.key());
        let reader = symphonia::default::get_probe()
            .probe(
                &hint,
                stream,
                FormatOptions::default(),
                MetadataOptions::default(),
            )
            .map_err(invalid)?;
        let track = reader
            .default_track(TrackType::Audio)
            .ok_or_else(|| Error::new("the file has no audio track"))?;
        let Some(CodecParameters::Audio(parameters)) = track.codec_params.as_ref() else {
            return Err(Error::new("the audio track has no codec parameters"));
        };
        let decoder = symphonia::default::get_codecs()
            .make_audio_decoder(parameters, &AudioDecoderOptions::default())
            .map_err(invalid)?;
        let mut session = Self {
            track_id: track.id,
            frames: track.num_frames.unwrap_or(0),
            reader,
            decoder,
            block: Vec::new(),
            cursor: 0,
            sample_rate: 0,
            channels: 0,
            skip: 0,
        };
        if !session.refill()? || session.channels == 0 || session.sample_rate == 0 {
            return Err(Error::new("the audio track holds no samples"));
        }
        Ok(session)
    }

    /// Decodes the next packet of the track into `block`. Returns `false` at
    /// the end of the stream. Packets that fail to decode are skipped.
    fn refill(&mut self) -> Result<bool, Error> {
        loop {
            let packet = match self.reader.next_packet() {
                Ok(Some(packet)) => packet,
                Ok(None) => return Ok(false),
                Err(SymphoniaError::ResetRequired) => return Ok(false),
                Err(SymphoniaError::IoError(error))
                    if error.kind() == std::io::ErrorKind::UnexpectedEof =>
                {
                    return Ok(false);
                }
                Err(error) => return Err(invalid(error)),
            };
            if packet.track_id != self.track_id {
                continue;
            }
            match self.decoder.decode(&packet) {
                Ok(buffer) => {
                    self.sample_rate = buffer.spec().rate();
                    self.channels = buffer.spec().channels().count() as u32;
                    self.block.resize(buffer.samples_interleaved(), 0.0);
                    buffer.copy_to_slice_interleaved(&mut self.block);
                    self.cursor = 0;
                    if self.discard_skipped() {
                        continue;
                    }
                    return Ok(true);
                }
                Err(SymphoniaError::DecodeError(_)) => continue,
                Err(error) => return Err(invalid(error)),
            }
        }
    }

    /// Drops frames from the current block that an accurate seek asked to
    /// skip. Returns `true` when the whole block was dropped.
    fn discard_skipped(&mut self) -> bool {
        if self.skip == 0 || self.channels == 0 {
            return false;
        }
        let frames = (self.block.len() / self.channels as usize) as u64;
        let dropped = self.skip.min(frames);
        self.skip -= dropped;
        self.cursor = (dropped * u64::from(self.channels)) as usize;
        self.cursor >= self.block.len()
    }

    /// Returns the stream information for a format.
    fn info(&self, format: Format, policy: StreamPolicy) -> ClipInfo {
        ClipInfo {
            format,
            sample_rate: self.sample_rate,
            channels: self.channels,
            frames: i64::try_from(self.frames).unwrap_or(0),
            policy,
        }
    }

    /// Moves to a frame, to the nearest packet before it and then by skipping.
    fn seek(&mut self, frame: i64) {
        let target = Timestamp::new(frame.max(0));
        let seek = SeekTo::Timestamp {
            ts: target,
            track_id: self.track_id,
        };
        let Ok(seeked) = self.reader.seek(SeekMode::Accurate, seek) else {
            return;
        };
        self.decoder.reset();
        self.block.clear();
        self.cursor = 0;
        self.skip = (seeked.required_ts.get() - seeked.actual_ts.get()).max(0) as u64;
    }
}

/// A stream that decodes a file packet by packet as the mixer's ring drains.
struct SymphoniaStream {
    /// The decoding session.
    session: Session,
    /// Format, rate and length of the stream.
    info: ClipInfo,
}

impl Stream for SymphoniaStream {
    /// Returns the format of the file.
    fn info(&self) -> &ClipInfo {
        &self.info
    }

    /// Decodes the next frames into `interleaved`.
    fn read(&mut self, interleaved: &mut [f32]) -> usize {
        let channels = self.session.channels as usize;
        let wanted = interleaved.len() / channels * channels;
        let mut written = 0;
        while written < wanted {
            if self.session.cursor >= self.session.block.len()
                && !self.session.refill().unwrap_or(false)
            {
                break;
            }
            let available = &self.session.block[self.session.cursor..];
            let count = available.len().min(wanted - written);
            interleaved[written..written + count].copy_from_slice(&available[..count]);
            self.session.cursor += count;
            written += count;
        }
        written / channels
    }

    /// Moves the read position to a frame.
    fn seek(&mut self, frame: i64) {
        self.session.seek(frame);
    }
}

/// Decodes a whole buffer into a clip.
pub fn decode(bytes: &[u8], format: Format) -> Result<Clip, Error> {
    let source = Box::new(Cursor::new(bytes.to_vec()));
    let mut session = Session::open(source, format)?;
    let mut samples = Vec::new();
    loop {
        samples.extend_from_slice(&session.block[session.cursor..]);
        if !session.refill()? {
            break;
        }
    }
    let info = ClipInfo {
        frames: 0,
        ..session.info(format, StreamPolicy::Decompressed)
    };
    Ok(Clip::new(info, samples))
}

/// Opens a file for streaming decode.
pub fn open_stream(path: &Path, format: Format) -> Result<Box<dyn Stream>, Error> {
    let span = FileSpan::whole(path)
        .map_err(|source| Error::new(format!("{}: {source}", path.display())))?;
    open_stream_span(span, format)
}

/// Opens a byte range of a file for streaming decode.
pub fn open_stream_span(span: FileSpan, format: Format) -> Result<Box<dyn Stream>, Error> {
    let session = Session::open(Box::new(SpanSource(span)), format)?;
    let info = session.info(format, StreamPolicy::Automatic);
    Ok(Box::new(SymphoniaStream { session, info }))
}
