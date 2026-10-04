//! Streaming WAV files from disk and the ring that carries them to the mixer.

#![allow(
    clippy::expect_used,
    reason = "a test that cannot continue should fail with a message"
)]

use std::fs;
use std::path::PathBuf;

use voxel_audio::{Stream, StreamPolicy, StreamRing, WavStream, resolved_stream_policy};

/// Writes a 16-bit WAV file of one repeated sample under the build directory.
fn write_wav(name: &str, frames: u32, channels: u16) -> PathBuf {
    let data_size = frames * u32::from(channels) * 2;
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data_size).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16_u32.to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&channels.to_le_bytes());
    bytes.extend_from_slice(&48000_u32.to_le_bytes());
    bytes.extend_from_slice(&(48000 * u32::from(channels) * 2).to_le_bytes());
    bytes.extend_from_slice(&(channels * 2).to_le_bytes());
    bytes.extend_from_slice(&16_u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data_size.to_le_bytes());
    for _ in 0..frames * u32::from(channels) {
        bytes.extend_from_slice(&16384_i16.to_le_bytes());
    }
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("voxel_audio_stream");
    fs::create_dir_all(&directory).expect("the test directory can be made");
    let path = directory.join(name);
    fs::write(&path, bytes).expect("the test file can be written");
    path
}

#[test]
fn reads_seeks_and_reports_a_long_file() {
    let path = write_wav("music.wav", 624_000, 1);
    let mut stream = WavStream::open(&path).expect("the file opens");
    assert_eq!(stream.info().channels, 1);
    assert_eq!(stream.info().sample_rate, 48000);
    assert_eq!(stream.info().frames, 624_000);
    assert_eq!(stream.info().policy, StreamPolicy::Automatic);
    assert_eq!(
        resolved_stream_policy(StreamPolicy::Automatic, stream.info()),
        StreamPolicy::Stream
    );

    let mut block = vec![0.0_f32; 1024];
    assert_eq!(stream.read(&mut block), 1024);
    assert!((block[0] - 0.5).abs() < 1e-3);
    stream.seek(623_000);
    assert_eq!(stream.read(&mut block), 1000);
    assert_eq!(stream.read(&mut block), 0);
    stream.seek(0);
    assert_eq!(stream.read(&mut block), 1024);
}

#[test]
fn a_short_file_decodes_up_front() {
    let path = write_wav("brief.wav", 2400, 2);
    let stream = WavStream::open(&path).expect("the file opens");
    assert_eq!(
        resolved_stream_policy(StreamPolicy::Automatic, stream.info()),
        StreamPolicy::Decompressed
    );
}

#[test]
fn the_ring_carries_frames_in_order() {
    let ring = StreamRing::new(0, 1, 8);
    assert_eq!(ring.channels(), 1);
    assert_eq!(ring.readable_frames(), 0);
    assert_eq!(ring.writable_frames(), 8);
    ring.write(&[0.25, 0.5, 0.75]);
    assert_eq!(ring.readable_frames(), 3);
    assert_eq!(ring.writable_frames(), 5);
    let frame = ring.read_frame().expect("a frame is ready");
    assert!((frame.left - 0.25).abs() < 1e-6);
    assert!((frame.right - 0.25).abs() < 1e-6);
    assert!(ring.read_frame().is_some());
    assert!(ring.read_frame().is_some());
    assert!(ring.read_frame().is_none());
    assert!(!ring.exhausted());
    ring.set_exhausted(true);
    assert!(ring.exhausted());
    ring.reset();
    assert!(!ring.exhausted());
}
