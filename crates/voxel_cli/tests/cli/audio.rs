//! Audio assets and components: clips, selection resources, validation and
//! output formats.

use voxel_audio::{Range, SelectionMode};
use voxel_cli::output::{ExitCode, Format, render, write_json};
use voxel_document::{
    AssetReference, AudioEntry, AudioResource, Guid, ensure_asset_meta, write_audio_text,
};

use crate::common::{
    TempProject, address_of, at, contains, count_at, find_row, flag_at, good, number_at, save_text,
    some, text_at, write_bytes,
};

/// Appends a little-endian 32-bit value.
fn append_u32(bytes: &mut Vec<u8>, value: u32) {
    bytes.extend_from_slice(&value.to_le_bytes());
}

/// Appends a little-endian 16-bit value.
fn append_u16(bytes: &mut Vec<u8>, value: u16) {
    bytes.extend_from_slice(&value.to_le_bytes());
}

/// A mono 16-bit 48 kHz WAV file of the given number of frames.
fn wav_bytes(frames: u32) -> Vec<u8> {
    let data_size = frames * 2;
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"RIFF");
    append_u32(&mut bytes, 36 + data_size);
    bytes.extend_from_slice(b"WAVE");
    bytes.extend_from_slice(b"fmt ");
    append_u32(&mut bytes, 16);
    append_u16(&mut bytes, 1);
    append_u16(&mut bytes, 1);
    append_u32(&mut bytes, 48000);
    append_u32(&mut bytes, 96000);
    append_u16(&mut bytes, 2);
    append_u16(&mut bytes, 16);
    bytes.extend_from_slice(b"data");
    append_u32(&mut bytes, data_size);
    for index in 0..frames {
        append_u16(&mut bytes, (index.wrapping_mul(37) & 0xFFFF) as u16);
    }
    bytes
}

/// Lists, shows and validates clips and a selection resource.
#[test]
fn audio_assets() {
    let project = TempProject::standard();
    let clip = project.root().join("audio").join("step.wav");
    write_bytes(&clip, &wav_bytes(4800));
    let clip_id = good(ensure_asset_meta(&clip, true), "the clip sidecar").id;

    let resource = AudioResource {
        mode: SelectionMode::Shuffle,
        avoid_recent: 1,
        gain: Range {
            minimum: 0.8,
            maximum: 1.0,
        },
        pitch: Range {
            minimum: 0.9,
            maximum: 1.1,
        },
        entries: vec![AudioEntry {
            id: Guid::generate(),
            clip: AssetReference {
                asset: clip_id,
                last_known_path: "audio/step.wav".to_owned(),
            },
            weight: 2.0,
            ..AudioEntry::default()
        }],
        ..AudioResource::default()
    };
    save_text(
        &project.root().join("audio").join("steps.audio"),
        &write_audio_text(&resource),
        false,
    );

    let listed = project.run(&["asset", "list"]);
    assert!(listed.result.ok());
    let clip_row = some(
        find_row(&listed.result.value, "path", "audio/step.wav"),
        "the clip row",
    );
    assert_eq!(text_at(clip_row, "kind"), "audio");
    let resource_row = some(
        find_row(&listed.result.value, "path", "audio/steps.audio"),
        "the resource row",
    );
    assert_eq!(text_at(resource_row, "kind"), "audio_resource");

    let filtered = project.run(&["asset", "list", "--kind", "audio"]);
    assert!(filtered.result.ok());
    assert_eq!(filtered.result.value.items().len(), 1);

    let shown = project.run(&["asset", "show", "audio/step.wav"]);
    assert!(shown.result.ok());
    assert_eq!(text_at(&shown.result.value, "kind"), "audio");
    assert_eq!(text_at(&shown.result.value, "audio_format"), "wav");
    assert_eq!(number_at(&shown.result.value, "channels"), 1);
    assert_eq!(number_at(&shown.result.value, "sample_rate"), 48000);
    assert_eq!(number_at(&shown.result.value, "frames"), 4800);
    assert_eq!(text_at(&shown.result.value, "streaming"), "decompressed");

    let described = project.run(&["asset", "show", "audio/steps.audio"]);
    assert!(described.result.ok());
    assert_eq!(text_at(&described.result.value, "kind"), "audio_resource");
    assert_eq!(text_at(&described.result.value, "mode"), "shuffle");
    assert_eq!(number_at(&described.result.value, "avoid_recent"), 1);
    assert_eq!(count_at(&described.result.value, "entries"), 1);
    assert_eq!(count_at(&described.result.value, "problems"), 0);
    let entries = at(&described.result.value, "entries");
    if entries.items().len() == 1 {
        assert_eq!(text_at(&entries.items()[0], "clip"), "audio/step.wav");
        assert!(!flag_at(&entries.items()[0], "missing"));
        assert!(entries.items()[0].find("missing").is_some());
    }

    let human = project.run_human(&["asset", "show", "audio/steps.audio"]);
    assert!(human.result.ok());
    assert_eq!(text_at(&human.result.value, "mode"), "shuffle");

    let valid = project.run(&["validate"]);
    assert!(valid.result.ok());

    let mut broken = resource.clone();
    broken.entries[0].clip = AssetReference {
        asset: Guid::generate(),
        last_known_path: "audio/gone.wav".to_owned(),
    };
    save_text(
        &project.root().join("audio").join("broken.audio"),
        &write_audio_text(&broken),
        false,
    );
    let invalid = project.run(&["validate"]);
    assert!(!invalid.result.ok());
    assert_eq!(invalid.result.code(), ExitCode::Validation);
    assert!(contains(
        &write_json(&invalid.result.value, false),
        "missing"
    ));

    let unreadable = project.run(&["asset", "show", "audio/nothing.wav"]);
    assert!(!unreadable.result.ok());
    assert_eq!(unreadable.result.error_key(), "unknown_asset");
}

/// Renders audio asset results in every output format.
#[test]
fn audio_asset_formats() {
    let project = TempProject::new("audio-formats");
    let clip = project.root().join("audio").join("step.wav");
    write_bytes(&clip, &wav_bytes(4800));
    let _ = ensure_asset_meta(&clip, true);

    let listed = project.run(&["asset", "list", "--kind", "audio"]);
    assert!(listed.result.ok());
    assert_eq!(listed.result.value.items().len(), 1);
    for format in [Format::Human, Format::Json, Format::Ndjson, Format::Tsv] {
        let text = render(&listed.result, format, false);
        assert!(contains(&text, "audio/step.wav"));
        assert!(contains(&text, "audio"));
    }

    let shown = project.run(&["asset", "show", "audio/step.wav"]);
    assert!(shown.result.ok());
    for format in [Format::Human, Format::Json, Format::Ndjson, Format::Tsv] {
        let text = render(&shown.result, format, false);
        assert!(contains(&text, "48000"));
        assert!(contains(&text, "wav"));
    }
}

/// Adds audio components, honours --dry-run and rejects a missing resource.
#[test]
fn audio_component_dry_run() {
    let project = TempProject::new("audio-dry-run");
    let address = address_of(project.sample().light);

    let attempted = project.run(&[
        "component",
        "add",
        &address,
        "voxel.audio_source",
        "--dry-run",
    ]);
    assert!(attempted.result.ok());
    let listed = project.run(&["component", "list", &address]);
    assert!(listed.result.ok());
    assert!(!contains(
        &write_json(&listed.result.value, false),
        "voxel.audio_source"
    ));

    assert!(
        project
            .run(&["component", "add", &address, "voxel.audio_source"])
            .result
            .ok()
    );
    let missing = project.run(&[
        "component",
        "set",
        &address,
        "voxel.audio_source.resource=audio/gone.wav",
    ]);
    assert!(!missing.result.ok());

    let zoned = project.run(&["component", "add", &address, "voxel.audio_zone"]);
    assert!(zoned.result.ok());
    let sized = project.run(&[
        "component",
        "set",
        &address,
        "voxel.audio_zone.half_extents=3,2,3",
    ]);
    assert!(sized.result.ok());
    let shown = project.run(&["component", "list", &address]);
    assert!(contains(
        &write_json(&shown.result.value, false),
        "voxel.audio_zone"
    ));
}

/// Reports a second audio listener and an inverted distance range.
#[test]
fn audio_scene_validation() {
    let project = TempProject::standard();
    let address = address_of(project.sample().parent);
    assert!(
        project
            .run(&["component", "add", &address, "voxel.audio_listener"])
            .result
            .ok()
    );
    let second = address_of(project.sample().child);
    assert!(
        project
            .run(&["component", "add", &second, "voxel.audio_listener"])
            .result
            .ok()
    );

    let checked = project.run(&["scene", "validate", "scenes/main.scene"]);
    assert!(!checked.result.ok());
    assert_eq!(checked.result.code(), ExitCode::Validation);
    assert!(contains(
        &write_json(&checked.result.value, false),
        "more than one audio listener"
    ));

    let source_address = address_of(project.sample().light);
    assert!(
        project
            .run(&["component", "add", &source_address, "voxel.audio_source"])
            .result
            .ok()
    );
    assert!(
        project
            .run(&[
                "component",
                "set",
                &source_address,
                "voxel.audio_source.maximum_distance=0.5",
            ])
            .result
            .ok()
    );
    let ranged = project.run(&["scene", "validate", "scenes/main.scene"]);
    assert!(contains(
        &write_json(&ranged.result.value, false),
        "distance range"
    ));
}
