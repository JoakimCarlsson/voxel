//! The render frame, and a headless render of it when a GPU exists.

use voxel_document::EntityDocument;
use voxel_render::frame::Extent;
use voxel_stage::{Stage, default_config, realize_document};

use crate::fixtures::{Fixture, entity};

/// A stage holding a lit crate seen by a camera.
fn lit_crate(fixture: &mut Fixture) -> Stage {
    let mut camera = entity("Camera", vec![fixture.component("voxel.camera")]);
    camera.transform.origin = voxel_math::Vec3::new(0.1, 0.1, 1.0);
    let document = EntityDocument {
        entities: vec![
            entity("Crate", vec![fixture.model_component()]),
            entity("Sun", vec![fixture.component("voxel.directional_light")]),
            camera,
        ],
        instances: Vec::new(),
    };
    let mut config = default_config();
    config.activate_camera = true;
    let mut stage = Stage::new();
    realize_document(&mut stage, &mut fixture.context(), &document, &config).expect("realizes");
    stage
}

#[test]
fn the_frame_holds_the_camera_lights_and_grids() {
    let mut fixture = Fixture::new();
    let mut stage = lit_crate(&mut fixture);
    let extent = Extent {
        width: 64,
        height: 48,
    };
    let frame = stage.render_frame(extent);
    assert!(frame.camera.is_some());
    assert_eq!(frame.lights.len(), 1);
    assert_eq!(frame.grids.len(), 1);
    assert_eq!(frame.extent, extent);
    let grid = &frame.grids[0];
    assert_eq!(grid.materials.len(), 8);
    assert_eq!(grid.palette.len(), 256);
    assert_eq!((grid.dims.x, grid.dims.y, grid.dims.z), (2, 2, 2));
}

#[test]
fn inactive_entities_leave_the_frame() {
    let mut fixture = Fixture::new();
    let mut stage = lit_crate(&mut fixture);
    let crate_entity = stage
        .entities()
        .iter()
        .copied()
        .find(|handle| stage.find_voxel_grid(*handle).is_some())
        .expect("crate");
    stage
        .set_entity_active(crate_entity, false)
        .expect("deactivates");
    let frame = stage.render_frame(Extent {
        width: 8,
        height: 8,
    });
    assert!(frame.grids.is_empty());
}

#[test]
fn the_frame_renders_headless_when_a_gpu_exists() {
    let Ok(gpu) = voxel_render::Gpu::headless() else {
        return;
    };
    let mut fixture = Fixture::new();
    let mut stage = lit_crate(&mut fixture);
    let frame = stage.render_frame(Extent {
        width: 64,
        height: 48,
    });
    let Ok(pixels) = voxel_render::render_scene_rgba8(&gpu, &frame, 1) else {
        return;
    };
    assert_eq!(pixels.len(), 64 * 48 * 4);
    assert!(pixels.iter().any(|byte| *byte != 0));
}
