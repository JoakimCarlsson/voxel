//! The asset pack: writing one, the packs that are refused, and reading files
//! through the mount.

#![allow(
    clippy::expect_used,
    reason = "a test that cannot continue should fail with a message"
)]

use std::fs;
use std::path::{Path, PathBuf};

use voxel_document::{
    Guid, PACK_FORMAT_VERSION, PackFile, file_exists, locate_file, mount_pack, read_file,
    read_text_file, scan_assets, write_pack,
};

/// An empty directory for one test.
fn scratch(label: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "voxel-document-pack-{label}-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory).expect("the test directory can be made");
    directory
}

/// A file to pack, written with the given text.
fn source(directory: &Path, relative: &str, text: &str) -> PackFile {
    let path = directory.join(relative.replace('/', "_"));
    fs::write(&path, text).expect("a source file can be written");
    PackFile {
        relative: relative.to_owned(),
        source: path,
    }
}

#[test]
fn bad_packs_are_refused_with_a_reason() {
    let directory = scratch("refused");
    let other = directory.join("other.pak");
    fs::write(&other, "not a pack at all").expect("a file can be written");
    assert!(mount_pack(&other).is_err_and(|reason| reason.contains("not an asset pack")));

    let mut newer = b"VOXELPAK".to_vec();
    newer.extend_from_slice(&(PACK_FORMAT_VERSION + 1).to_le_bytes());
    newer.extend_from_slice(&0_u32.to_le_bytes());
    fs::write(&other, newer).expect("a newer pack can be written");
    let reason = mount_pack(&other).expect_err("a newer pack is refused");
    assert!(reason.contains(&format!("version {}", PACK_FORMAT_VERSION + 1)));
    assert!(reason.contains(&format!("reads version {PACK_FORMAT_VERSION}")));

    let mut cut = b"VOXELPAK".to_vec();
    cut.extend_from_slice(&PACK_FORMAT_VERSION.to_le_bytes());
    cut.extend_from_slice(&3_u32.to_le_bytes());
    fs::write(&other, cut).expect("a cut pack can be written");
    assert!(mount_pack(&other).is_err_and(|reason| reason.contains("damaged")));

    let twice = [
        source(&directory, "a.vox", "one"),
        source(&directory, "a.vox", "two"),
    ];
    assert!(write_pack(&directory.join("twice.pak"), &twice).is_err());
    assert!(mount_pack(&directory.join("absent.pak")).is_err());
    let _ = fs::remove_dir_all(&directory);
}

#[test]
fn a_mounted_pack_answers_for_the_files_below_it() {
    let directory = scratch("mounted");
    let id = Guid { high: 7, low: 9 };
    let meta = format!(r#"{{"format_version":1,"id":"{}"}}"#, id.to_text());
    let files = [
        source(&directory, "vox/tree.vox", "model"),
        source(&directory, "vox/tree.vox.meta", &meta),
        source(&directory, "scenes/main.scene", "scene text"),
        source(&directory, "empty.anim", ""),
    ];
    let pack = directory.join("assets.pak");
    let size = write_pack(&pack, &files).expect("the pack is written");
    assert_eq!(fs::metadata(&pack).map(|meta| meta.len()).ok(), Some(size));

    let outside = directory.join("loose.txt");
    fs::write(&outside, "loose").expect("a loose file can be written");
    mount_pack(&pack).expect("the pack mounts");
    assert!(mount_pack(&pack).is_err());

    assert_eq!(
        read_text_file(&pack.join("scenes/main.scene")).as_deref(),
        Ok("scene text")
    );
    assert_eq!(
        read_file(&pack.join("./vox").join("tree.vox")).as_deref(),
        Ok(&b"model"[..])
    );
    assert_eq!(read_file(&pack.join("empty.anim")).as_deref(), Ok(&b""[..]));
    assert!(read_file(&pack.join("vox")).is_err());
    assert!(read_file(&pack.join("vox/../vox/tree.vox")).is_err());
    assert!(file_exists(&pack.join("vox/tree.vox")));
    assert!(!file_exists(&pack.join("vox/rock.vox")));

    let range = locate_file(&pack.join("vox/tree.vox")).expect("the model is located");
    assert_eq!(range.file, pack);
    assert_eq!(range.length, 5);
    let bytes = fs::read(&pack).expect("the pack reads");
    let start = usize::try_from(range.start).expect("the offset fits");
    assert_eq!(bytes.get(start..start + 5), Some(&b"model"[..]));

    assert_eq!(read_file(&outside).as_deref(), Ok(&b"loose"[..]));
    let loose = locate_file(&outside).expect("the loose file is located");
    assert_eq!((loose.start, loose.length), (0, 5));
    assert!(locate_file(&directory).is_err());

    let scan = scan_assets(&pack, &[".vox".to_owned(), ".scene".to_owned()]);
    assert_eq!(scan.entries.len(), 1);
    assert_eq!(scan.entries[0].id, id);
    assert_eq!(scan.entries[0].relative, "vox/tree.vox");
    let _ = fs::remove_dir_all(&directory);
}
