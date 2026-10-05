//! Animation clips and the animation player component.

use std::path::Path;

use voxel_animation::{Ease, Interpolation, TrackKind, Transition};
use voxel_cli::output::write_json;
use voxel_document::{ClipAsset, read_clip_text, read_text_file};

use crate::common::{TempProject, address_of, at, contains, count_at, good, number_at, text_at};

/// Reads a clip file.
fn load_clip(path: &Path) -> ClipAsset {
    let text = good(read_text_file(path), "reading a clip");
    good(read_clip_text(&text), "parsing a clip")
}

/// Creates a clip, edits its tracks, keys and markers and rejects bad targets.
#[test]
fn animation_clips() {
    let project = TempProject::new("animation");
    let clip_path = project.root().join("anims").join("swing.anim");

    let made = project.run(&[
        "anim",
        "new",
        "anims/swing.anim",
        "--duration",
        "1.5",
        "--loop",
        "pingpong",
        "--name",
        "swing",
    ]);
    assert!(made.result.ok());
    assert_eq!(text_at(&made.result.value, "name"), "swing");
    assert_eq!(text_at(&made.result.value, "loop"), "pingpong");

    let again = project.run(&["anim", "new", "anims/swing.anim"]);
    assert!(!again.result.ok());
    assert_eq!(again.result.error_key(), "already_exists");

    assert!(
        project
            .run(&[
                "anim",
                "track-add",
                "anims/swing.anim",
                "position",
                "--target",
                "head"
            ])
            .result
            .ok()
    );
    assert!(
        project
            .run(&[
                "anim",
                "key-set",
                "anims/swing.anim",
                "0",
                "0",
                "--value",
                "0,0,0"
            ])
            .result
            .ok()
    );
    assert!(
        project
            .run(&[
                "anim",
                "key-set",
                "anims/swing.anim",
                "0",
                "0.75",
                "--value",
                "0,2,0"
            ])
            .result
            .ok()
    );
    assert!(
        project
            .run(&["anim", "track-add", "anims/swing.anim", "event"])
            .result
            .ok()
    );
    assert!(
        project
            .run(&[
                "anim",
                "key-set",
                "anims/swing.anim",
                "1",
                "0.5",
                "--value",
                "impact"
            ])
            .result
            .ok()
    );

    let shown = project.run(&["anim", "show", "anims/swing.anim"]);
    assert!(shown.result.ok());
    assert_eq!(count_at(&shown.result.value, "tracks"), 2);
    assert_eq!(count_at(&shown.result.value, "problems"), 0);
    let tracks = at(&shown.result.value, "tracks");
    assert_eq!(text_at(&tracks.items()[0], "target"), "head");
    assert_eq!(number_at(&tracks.items()[0], "keys"), 2);
    assert_eq!(text_at(&tracks.items()[1], "kind"), "event");

    let listed = project.run(&["asset", "show", "anims/swing.anim"]);
    assert!(listed.result.ok());
    assert_eq!(text_at(&listed.result.value, "kind"), "animation");
    assert_eq!(text_at(&listed.result.value, "name"), "swing");

    let dry = project.run(&[
        "anim",
        "key-remove",
        "anims/swing.anim",
        "0",
        "0.75",
        "--dry-run",
    ]);
    assert!(dry.result.ok());
    let kept = load_clip(&clip_path);
    assert_eq!(kept.clip.tracks[0].keys.len(), 2);

    assert!(
        project
            .run(&["anim", "key-remove", "anims/swing.anim", "0", "0.75"])
            .result
            .ok()
    );
    let trimmed = load_clip(&clip_path);
    assert_eq!(trimmed.clip.tracks[0].keys.len(), 1);

    let unknown = project.run(&["anim", "key-remove", "anims/swing.anim", "9", "0"]);
    assert!(!unknown.result.ok());
    assert_eq!(unknown.result.error_key(), "unknown_track");

    assert!(
        project
            .run(&["anim", "track-remove", "anims/swing.anim", "1"])
            .result
            .ok()
    );
    let single = load_clip(&clip_path);
    assert_eq!(single.clip.tracks.len(), 1);

    let retimed = project.run(&[
        "anim",
        "set",
        "anims/swing.anim",
        "--duration",
        "2.0",
        "--loop",
        "linear",
    ]);
    assert!(retimed.result.ok());
    assert_eq!(text_at(&retimed.result.value, "loop"), "linear");

    assert!(
        project
            .run(&[
                "anim",
                "track-add",
                "anims/swing.anim",
                "scale",
                "--interpolation",
                "cubic",
            ])
            .result
            .ok()
    );
    assert!(
        project
            .run(&[
                "anim",
                "key-set",
                "anims/swing.anim",
                "1",
                "0.5",
                "--value",
                "2,2,2",
                "--transition",
                "back",
                "--ease",
                "out",
            ])
            .result
            .ok()
    );
    let scaled = load_clip(&clip_path);
    let last = &scaled.clip.tracks[scaled.clip.tracks.len() - 1];
    assert_eq!(last.kind, TrackKind::Scale);
    assert_eq!(last.interpolation, Interpolation::Cubic);
    assert_eq!(last.keys[0].easing.transition, Transition::Back);
    assert_eq!(last.keys[0].easing.ease, Ease::Out);

    assert!(
        project
            .run(&["anim", "marker-set", "anims/swing.anim", "impact", "0.5"])
            .result
            .ok()
    );
    let marked = project.run(&["anim", "show", "anims/swing.anim"]);
    assert!(marked.result.ok());
    assert_eq!(count_at(&marked.result.value, "markers"), 1);
    assert_eq!(
        text_at(&at(&marked.result.value, "markers").items()[0], "name"),
        "impact"
    );
    let missing = project.run(&["anim", "marker-remove", "anims/swing.anim", "other"]);
    assert!(!missing.result.ok());
    assert_eq!(missing.result.error_key(), "unknown_marker");
    assert!(
        project
            .run(&["anim", "marker-remove", "anims/swing.anim", "impact"])
            .result
            .ok()
    );
    assert!(load_clip(&clip_path).clip.markers.is_empty());

    let rejected = project.run(&["anim", "show", "scenes/main.scene"]);
    assert!(!rejected.result.ok());
    assert_eq!(rejected.result.error_key(), "not_an_animation");
}

/// Adds an animation player and reports an autoplay without clips.
#[test]
fn animation_component() {
    let project = TempProject::new("animation-component");
    let address = address_of(project.sample().light);
    assert!(
        project
            .run(&["anim", "new", "anims/swing.anim"])
            .result
            .ok()
    );
    assert!(
        project
            .run(&["anim", "track-add", "anims/swing.anim", "position"])
            .result
            .ok()
    );
    assert!(
        project
            .run(&[
                "anim",
                "key-set",
                "anims/swing.anim",
                "0",
                "0",
                "--value",
                "0,0,0"
            ])
            .result
            .ok()
    );

    assert!(
        project
            .run(&["component", "add", &address, "voxel.animation_player"])
            .result
            .ok()
    );
    let listed = project.run(&["component", "list", &address]);
    assert!(contains(
        &write_json(&listed.result.value, false),
        "voxel.animation_player"
    ));

    assert!(
        project
            .run(&[
                "component",
                "set",
                &address,
                "voxel.animation_player.autoplay=swing",
            ])
            .result
            .ok()
    );
    let checked = project.run(&["scene", "validate", "scenes/main.scene"]);
    assert!(!checked.result.ok());
    assert!(contains(
        &write_json(&checked.result.value, false),
        "autoplays an animation but has no clips"
    ));
}
