//! Resizing and rescaling the editor's target through many sizes, meant to be
//! run with `WGPU_VALIDATION=1 WGPU_BACKEND=vulkan` so that any wgpu error
//! panics.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "tests fail by panicking"
)]

mod common;

use common::*;
use voxel_render::DrawOutcome;
use voxel_window::{Event, EventKind};

/// The sizes and scales the target is driven through, including a target
/// without area, odd sizes and sizes smaller than the interface.
const STEPS: [((u32, u32), f32); 24] = [
    ((1600, 900), 1.0),
    ((1280, 720), 1.5),
    ((0, 0), 1.0),
    ((1, 1), 1.0),
    ((1, 1), 2.0),
    ((3, 3), 1.5),
    ((97, 53), 1.0),
    ((641, 479), 1.0),
    ((641, 479), 2.0),
    ((1023, 767), 1.5),
    ((333, 777), 1.0),
    ((777, 333), 2.0),
    ((2561, 1441), 1.0),
    ((2560, 1440), 2.0),
    ((0, 600), 1.0),
    ((800, 0), 1.5),
    ((800, 600), 1.5),
    ((799, 601), 1.5),
    ((1920, 1080), 1.0),
    ((1920, 1080), 2.0),
    ((511, 257), 1.5),
    ((64, 1200), 1.0),
    ((1200, 64), 1.0),
    ((1600, 900), 1.0),
];

/// The world is always drawn exactly into the hole the interface leaves, and
/// every size draws without a validation error.
#[test]
fn resizing_keeps_the_viewport_aligned() {
    let scratch = Scratch::new("resize");
    let project = project_copy(&scratch);
    let config = scratch.0.join("config");
    let mut rig = Rig::open(&project, &config, false, (1600, 900));
    rig.click_text("Tile 1-2");
    let mut drawn = 0;
    for (pixels, scale) in STEPS {
        rig.size = pixels;
        rig.front.resize(pixels, scale);
        rig.front.handle_event(
            &mut rig.app,
            &Event {
                kind: EventKind::Resized,
                width: pixels.0,
                height: pixels.1,
                ..Event::default()
            },
        );
        rig.app.tick(voxel_editor::app::state::HostFacts::default());
        let outcome = rig.front.draw(&mut rig.app, pixels, true);
        if pixels.0 == 0 || pixels.1 == 0 {
            assert_eq!(
                outcome,
                DrawOutcome::Skipped,
                "{pixels:?} has nothing to draw into"
            );
            assert!(rig.front.hidden());
            continue;
        }
        assert_eq!(outcome, DrawOutcome::Drawn, "{pixels:?} at {scale}");
        assert!(!rig.front.hidden());
        drawn += 1;
        assert_eq!(rig.front.renderer().target_size(), pixels);
        let capture = rig.front.renderer().capture().expect("captured");
        assert_eq!((capture.width, capture.height), pixels);
        assert_eq!(capture.pixels.len(), (pixels.0 * pixels.1 * 4) as usize);

        let view = *rig.app.state.viewport.view();
        let scale = rig.front.scale();
        assert!((scale - rig.front.scale()).abs() < f32::EPSILON);
        let logical = (pixels.0 as f32 / scale, pixels.1 as f32 / scale);
        assert!(view.area.left() >= -0.01 && view.area.top() >= -0.01);
        let roomy = logical.0 >= 480.0 && logical.1 >= 360.0;
        if roomy {
            assert!(
                view.area.right() <= logical.0 + 0.01,
                "{pixels:?}: {:?}",
                view.area
            );
            assert!(
                view.area.bottom() <= logical.1 + 0.01,
                "{pixels:?}: {:?}",
                view.area
            );
        }
        match rig.front.world_rect(view.area, pixels) {
            None => assert!(!roomy, "{pixels:?} has room for a viewport"),
            Some(placed) if !roomy => {
                assert!(
                    placed.x + placed.width <= pixels.0 && placed.y + placed.height <= pixels.1
                );
            }
            Some(placed) => {
                assert!(
                    placed.x + placed.width <= pixels.0 && placed.y + placed.height <= pixels.1
                );
                let left = (view.area.left() * scale).round().max(0.0) as u32;
                let top = (view.area.top() * scale).round().max(0.0) as u32;
                assert_eq!((placed.x, placed.y), (left, top), "{pixels:?} at {scale}");
                let width = view.area.width() * scale;
                let height = view.area.height() * scale;
                assert!(
                    (placed.width as f32 - width).abs() <= 1.5,
                    "{pixels:?}: {} vs {width}",
                    placed.width
                );
                assert!(
                    (placed.height as f32 - height).abs() <= 1.5,
                    "{pixels:?}: {} vs {height}",
                    placed.height
                );
                assert!((view.aspect - view.area.width() / view.area.height()).abs() < 0.01);
            }
        }
        if let Some(path) = rig_picture(&format!("resize_{}x{}_{}", pixels.0, pixels.1, scale)) {
            let png = voxel_image::encode_png(capture.width, capture.height, &capture.pixels)
                .expect("png");
            std::fs::create_dir_all(path.parent().expect("parent")).expect("directory");
            std::fs::write(path, png).expect("write picture");
        }
        rig.app.state.input.end_frame();
    }
    assert!(drawn >= 18);
    rig.front
        .handle_event(&mut rig.app, &Event::of(EventKind::Minimized));
    assert!(rig.front.hidden());
    rig.front
        .handle_event(&mut rig.app, &Event::of(EventKind::Restored));
    assert!(!rig.front.hidden());
}
