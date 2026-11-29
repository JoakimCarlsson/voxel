//! Reading a byte range of a file as a file of its own.

#![allow(
    clippy::expect_used,
    reason = "a test that cannot continue should fail with a message"
)]

use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;

use voxel_audio::FileSpan;

/// A file of the bytes 0 through 9.
fn digits(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("voxel_audio_span");
    fs::create_dir_all(&directory).expect("the test directory can be made");
    let path = directory.join(name);
    fs::write(&path, [0, 1, 2, 3, 4, 5, 6, 7, 8, 9]).expect("the test file can be written");
    path
}

#[test]
fn reads_and_seeks_stay_inside_the_range() {
    let path = digits("range.bin");
    let mut span = FileSpan::open(&path, 3, 4).expect("the range opens");
    assert_eq!(span.byte_len(), 4);
    let mut all = Vec::new();
    span.read_to_end(&mut all).expect("the range reads");
    assert_eq!(all, [3, 4, 5, 6]);

    assert_eq!(span.seek(SeekFrom::Start(1)).ok(), Some(1));
    let mut two = [0_u8; 2];
    span.read_exact(&mut two).expect("two bytes read");
    assert_eq!(two, [4, 5]);
    assert_eq!(span.seek(SeekFrom::End(-1)).ok(), Some(3));
    assert_eq!(span.seek(SeekFrom::Current(-2)).ok(), Some(1));
    assert!(span.seek(SeekFrom::Current(-5)).is_err());
    assert_eq!(span.seek(SeekFrom::Start(9)).ok(), Some(9));
    assert_eq!(span.read(&mut two).ok(), Some(0));
}

#[test]
fn a_whole_file_is_one_range() {
    let path = digits("whole.bin");
    let mut whole = FileSpan::whole(&path).expect("the file opens");
    assert_eq!(whole.byte_len(), 10);
    let mut all = Vec::new();
    whole.read_to_end(&mut all).expect("the file reads");
    assert_eq!(all, [0, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
}
