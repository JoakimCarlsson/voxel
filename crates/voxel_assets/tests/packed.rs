//! The asset library and the stream opener reading from a mounted asset pack.
//!
//! A pack is mounted for the whole process, so this is a test binary of its
//! own with a single test.

#![allow(
    clippy::expect_used,
    reason = "a test that cannot continue should fail with a message"
)]

use std::fs;
use std::path::{Path, PathBuf};

use voxel_assets::{AssetLibrary, AssetStreamOpener};
use voxel_audio::StreamOpener;
use voxel_document::{Guid, PackFile, mount_pack, write_pack};

/// The frames of the test sound.
const FRAMES: u32 = 8;

/// A mono 16-bit WAV file whose every sample is half of full scale.
fn wav() -> Vec<u8> {
    let data_size = FRAMES * 2;
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data_size).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16_u32.to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&48000_u32.to_le_bytes());
    bytes.extend_from_slice(&96000_u32.to_le_bytes());
    bytes.extend_from_slice(&2_u16.to_le_bytes());
    bytes.extend_from_slice(&16_u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data_size.to_le_bytes());
    for _ in 0..FRAMES {
        bytes.extend_from_slice(&16384_i16.to_le_bytes());
    }
    bytes
}

/// A file to pack, written with the given bytes.
fn source(directory: &Path, relative: &str, bytes: &[u8]) -> PackFile {
    let path = directory.join(relative.replace('/', "_"));
    fs::write(&path, bytes).expect("a source file can be written");
    PackFile {
        relative: relative.to_owned(),
        source: path,
    }
}

#[test]
fn audio_is_indexed_decoded_and_streamed_from_a_pack() {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("voxel-assets-packed-{}", std::process::id()));
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory).expect("the test directory can be made");
    let id = Guid { high: 5, low: 6 };
    let meta = format!(r#"{{"format_version":1,"id":"{}"}}"#, id.to_text());
    let files = [
        source(&directory, "padding.vox", b"some bytes before the sound"),
        source(&directory, "audio/beep.wav", &wav()),
        source(&directory, "audio/beep.wav.meta", meta.as_bytes()),
    ];
    let pack = directory.join("assets.pak");
    write_pack(&pack, &files).expect("the pack is written");
    mount_pack(&pack).expect("the pack mounts");

    let mut library = AssetLibrary::new(pack.clone());
    assert_eq!(library.index().path_for(id), "audio/beep.wav");
    let info = library
        .audio_clip_info("audio/beep.wav")
        .expect("the sound's shape is read from the pack");
    assert_eq!(info.frames, i64::from(FRAMES));
    assert_eq!(info.sample_rate, 48000);
    assert_eq!(info.channels, 1);
    assert!(library.audio_clip("audio/beep.wav").is_ok());
    assert!(library.audio_clip("audio/absent.wav").is_err());

    let mut stream = AssetStreamOpener
        .open(&pack.join("audio/beep.wav"))
        .expect("the sound streams from the pack");
    let mut samples = [0.0_f32; 16];
    assert_eq!(stream.read(&mut samples), FRAMES as usize);
    assert!((samples[0] - 0.5).abs() < 1.0e-3);
    assert!((samples[7] - 0.5).abs() < 1.0e-3);
    stream.seek(6);
    assert_eq!(stream.read(&mut samples), 2);
    assert!(
        AssetStreamOpener
            .open(&pack.join("audio/absent.wav"))
            .is_err()
    );
    let _ = fs::remove_dir_all(&directory);
}
