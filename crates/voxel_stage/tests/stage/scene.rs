//! Entities, cameras, lights, grids, environment and particles.

use voxel_document::{AssetReference, EnvironmentSettings, Guid, ParticleEffect};
use voxel_grid::{Coord, Dims};
use voxel_math::projection::ClipRange;
use voxel_math::{Transform, Vec3};
use voxel_render::frame::{BackgroundMode, Extent, GridFade, LightKind};
use voxel_scene::Config;
use voxel_slot::Handle;
use voxel_stage::{Stage, apply_preview_environment, editor_environment};

use crate::fixtures::Fixture;

/// A config for a named root entity.
fn named(name: &str) -> Config {
    Config {
        name: name.to_owned(),
        transform: Transform::IDENTITY,
        parent: Handle::default(),
        active: true,
    }
}

#[test]
fn entities_follow_their_parents() {
    let mut stage = Stage::new();
    let root = stage.create_entity(named("root")).expect("root");
    let mut config = named("child");
    config.parent = root;
    config.transform.origin = Vec3::new(1.0, 2.0, 3.0);
    let child = stage.create_entity(config).expect("child");
    assert_eq!(stage.find_entity(root, "child").expect("found"), child);
    assert!((stage.entity_global_transform(child).origin.x - 1.0).abs() < 1e-6);

    let mut pose = Transform::IDENTITY;
    pose.origin = Vec3::new(5.0, 0.0, 0.0);
    stage.set_entity_transform(root, pose).expect("moves");
    assert!((stage.entity_global_transform(child).origin.x - 6.0).abs() < 1e-6);

    stage
        .reparent_entity(child, Handle::default(), true)
        .expect("reparents");
    assert!((stage.entity(child).expect("child").transform.origin.x - 6.0).abs() < 1e-6);
    stage.destroy_entity(root).expect("destroys");
    assert!(!stage.has_entity(root));
    assert!(stage.has_entity(child));
    assert!(stage.set_entity_name(child, "").is_err());
}

#[test]
fn cameras_become_current_and_project_rays() {
    let mut stage = Stage::new();
    assert!(stage.current_camera().is_none());
    assert!(stage.current_camera_source().is_none());
    let camera = stage.create_camera().expect("camera");
    stage.camera_mut(camera).expect("camera").set_perspective(
        60.0,
        ClipRange {
            z_near: 0.1,
            z_far: 50.0,
        },
    );
    assert!((stage.camera(camera).expect("camera").fov_degrees() - 60.0).abs() < 1e-6);
    assert!(stage.current_camera().is_none());

    stage.set_current_camera(camera).expect("current");
    let other = stage.create_camera().expect("other");
    assert_ne!(other, camera);
    stage.destroy_component(voxel_scene::ComponentKind::Camera, other);
    assert!(stage.camera(other).is_none());
    assert!(stage.set_current_camera(other).is_err());
    assert_eq!(stage.current_camera(), Some(camera));

    let source = stage.current_camera_source().expect("source");
    let ray = source.ray_normal([0.0, 0.0], 1.0);
    assert!((ray.z + 1.0).abs() < 1e-5);
    let owner = stage.component_entity(voxel_scene::ComponentKind::Camera, camera);
    stage.set_entity_active(owner, false).expect("deactivates");
    assert!(stage.current_camera_source().is_none());

    stage.destroy_component(voxel_scene::ComponentKind::Camera, camera);
    assert!(stage.current_camera().is_none());
}

#[test]
fn light_setters_apply_the_limits() {
    let mut stage = Stage::new();
    let entity = stage.create_entity(named("lamp")).expect("entity");
    let light = stage.create_light(LightKind::Spot, entity).expect("light");
    let value = stage.light_mut(LightKind::Spot, light).expect("light");
    value.set_energy(-3.0);
    value.set_angle(200.0);
    value.set_range(100_000.0);
    assert!(value.energy().abs() < 1e-6);
    assert!((value.angle() - 89.9).abs() < 1e-4);
    assert!((value.range() - 4096.0).abs() < 1e-3);
    assert!(stage.create_light(LightKind::Spot, entity).is_err());
}

#[test]
fn grids_are_created_and_destroyed() {
    let mut stage = Stage::new();
    let grid = stage
        .create_voxel_grid_at(Dims { x: 2, y: 2, z: 2 }, Vec3::new(1.0, 0.0, 0.0))
        .expect("grid");
    assert_eq!(stage.voxel_grids(), [grid]);
    stage
        .voxel_grid_mut(grid)
        .expect("grid")
        .set(Coord { x: 1, y: 1, z: 1 }, 3)
        .expect("set");
    assert_eq!(
        stage
            .voxel_grid(grid)
            .expect("grid")
            .get(Coord { x: 1, y: 1, z: 1 }),
        Ok(3)
    );
    assert!((stage.voxel_grid(grid).expect("grid").transform().origin.x - 1.0).abs() < 1e-6);
    let owner = stage.component_entity(voxel_scene::ComponentKind::VoxelGrid, grid);
    stage.destroy_entity(owner).expect("destroys");
    assert!(stage.voxel_grids().is_empty());
}

#[test]
fn a_grid_fade_is_clamped_reaches_the_frame_and_leaves_the_grid_alone() {
    let mut stage = Stage::new();
    let grid = stage
        .create_voxel_grid_at(Dims { x: 2, y: 2, z: 2 }, Vec3::ZERO)
        .expect("grid");
    let fade = stage.voxel_grid_fade(grid).expect("fade");
    assert_eq!(fade, GridFade::OPAQUE);
    assert!((fade.amount() - 1.0).abs() < 1e-6 && !fade.complement());
    let versions = {
        let grid = stage.voxel_grid(grid).expect("grid");
        (grid.version(), grid.transform_version())
    };

    stage.set_voxel_grid_fade(grid, 0.3, true);
    let fade = stage.voxel_grid_fade(grid).expect("fade");
    assert!((fade.amount() - 0.3).abs() < 1e-6 && fade.complement());
    assert!(fade.is_drawn() && !fade.casts());
    let frame = stage.render_frame(Extent {
        width: 8,
        height: 8,
    });
    assert_eq!(frame.grids[0].fade, fade);
    drop(frame);

    stage.set_voxel_grid_fade(grid, 4.0, false);
    assert_eq!(stage.voxel_grid_fade(grid), Some(GridFade::OPAQUE));
    stage.set_voxel_grid_fade(grid, -1.0, false);
    let gone = stage.voxel_grid_fade(grid).expect("fade");
    assert!(gone.amount().abs() < 1e-6 && !gone.is_drawn() && !gone.casts());
    stage.set_voxel_grid_fade(grid, 0.5, false);
    assert!(stage.voxel_grid_fade(grid).expect("fade").casts());

    let after = stage.voxel_grid(grid).expect("grid");
    assert_eq!((after.version(), after.transform_version()), versions);
    stage.set_voxel_grid_fade(Handle::default(), 0.5, false);
    assert!(stage.voxel_grid_fade(Handle::default()).is_none());
}

#[test]
fn environment_applies_limits_and_the_preview_environment() {
    let mut stage = Stage::new();
    stage.environment_mut().set_sky_energy(-1.0);
    assert!(stage.environment().values().sky_energy.abs() < 1e-6);
    stage.environment_mut().set_exposure(0.0);
    assert!(stage.environment().values().exposure > 0.0);
    stage
        .environment_mut()
        .set_ambient_occlusion_distance(1000.0);
    assert!((stage.environment().values().ao_distance - 50.0).abs() < 1e-6);
    stage.environment_mut().set_ambient_occlusion_intensity(3.0);
    assert!((stage.environment().values().ao_intensity - 1.0).abs() < 1e-6);

    apply_preview_environment(&mut stage, None);
    assert_eq!(
        stage.environment().values().background_mode,
        BackgroundMode::Color
    );
    assert_eq!(
        stage.environment().settings(),
        clamped(editor_environment())
    );
}

/// The settings as the environment returns them after applying the limits.
fn clamped(settings: EnvironmentSettings) -> EnvironmentSettings {
    let mut environment = voxel_stage::SceneEnvironment::default();
    environment.apply_settings(&settings);
    environment.settings()
}

#[test]
fn particles_run_and_restart_by_effect() {
    let mut fixture = Fixture::new();
    let effect_id = Guid::generate();
    let effect = ParticleEffect {
        id: effect_id,
        ..ParticleEffect::default()
    };
    fixture
        .assets
        .add_particle_effect("fx/spark.particles", effect)
        .expect("effect added");
    fixture
        .assets
        .index_mut()
        .add(effect_id, "fx/spark.particles".to_owned());

    let mut record = fixture.component("voxel.particle_emitter");
    voxel_document::components::set_property(
        &mut record,
        "effect",
        voxel_document::components::asset_value(&AssetReference {
            asset: effect_id,
            last_known_path: "fx/spark.particles".to_owned(),
        }),
    );
    let document = voxel_document::EntityDocument {
        entities: vec![crate::fixtures::entity("Sparks", vec![record])],
        instances: Vec::new(),
    };
    let mut stage = Stage::new();
    let realized = voxel_stage::realize_document(
        &mut stage,
        &mut fixture.context(),
        &document,
        &voxel_stage::default_config(),
    )
    .expect("realizes");
    let sparks = realized
        .entity_for(document.entities[0].id)
        .expect("sparks");
    assert!(stage.find_particle_emitter(sparks).is_some());
    assert!(stage.particles().find_asset_effect(effect_id).valid());

    assert_eq!(stage.alive_particles(effect_id), 0);
    for _ in 0..10 {
        stage.advance_particles(0.1);
    }
    assert!(stage.alive_particles(effect_id) > 0);
    stage.restart_particle_previews(effect_id);
    stage.advance_particles(0.0);

    stage.set_entity_active(sparks, false).expect("deactivates");
    let emitter = stage.find_particle_emitter(sparks).expect("emitter");
    assert!(
        stage
            .particles()
            .emitter(emitter)
            .expect("emitter")
            .suspended()
    );
}

#[test]
fn particles_collide_with_voxel_grids() {
    use voxel_particles::ParticleCollider;
    let mut stage = Stage::new();
    let grid = stage
        .create_voxel_grid_at(Dims { x: 8, y: 2, z: 8 }, Vec3::ZERO)
        .expect("grid");
    let cells = vec![60_u8; 8 * 2 * 8];
    stage
        .voxel_grid_mut(grid)
        .expect("grid")
        .set_cells(&cells)
        .expect("cells");
    let mut collider = voxel_stage::particles::GridCollider::default();
    collider.add(stage.voxel_grid(grid).expect("grid"));
    assert!(!collider.is_empty());
    let contact = collider
        .sweep(Vec3::new(0.4, 1.0, 0.4), Vec3::new(0.4, -0.5, 0.4))
        .expect("contact");
    assert!((contact.normal.y - 1.0).abs() < 1e-5);
    assert!(
        collider
            .sweep(Vec3::new(0.4, 1.0, 0.4), Vec3::new(0.4, 0.5, 0.4))
            .is_none()
    );
}

/// A sweep against many grids scattered about the world, which looks only
/// at the grids near the segment, finds the contact that sweeping every grid
/// on its own finds: for short segments and for long ones, on both sides of
/// the origin.
#[test]
fn a_sweep_among_many_grids_finds_the_nearest_contact() {
    use voxel_grid::{Grid, default_material};
    use voxel_particles::ParticleCollider;
    use voxel_stage::particles::GridCollider;
    let palette: Vec<_> = (0..=255u8).map(default_material).collect();
    let mut seed = 0x1234_5678_9ABC_DEF1_u64;
    let mut next = |limit: u32| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % u64::from(limit)) as f32
    };
    let grids: Vec<Grid> = (0..300)
        .map(|_| {
            let dims = Dims {
                x: 2 + next(9) as u32,
                y: 2 + next(9) as u32,
                z: 2 + next(9) as u32,
            };
            let origin = Vec3::new(
                next(160) * 0.1 - 8.0,
                next(80) * 0.1 - 4.0,
                next(160) * 0.1 - 8.0,
            );
            let cells = vec![60_u8; dims.volume()];
            Grid::from_cells(dims, origin, &palette, cells).expect("grid")
        })
        .collect();
    let mut all = GridCollider::default();
    for grid in &grids {
        all.add(grid);
    }
    let mut hits = 0;
    for round in 0..600 {
        let from = Vec3::new(
            next(160) * 0.1 - 8.0,
            next(80) * 0.1 - 4.0,
            next(160) * 0.1 - 8.0,
        );
        let reach = if round % 3 == 0 { 300.0 } else { 20.0 };
        let to = from
            + Vec3::new(
                (next(reach as u32) - reach * 0.5) * 0.1,
                (next(reach as u32) - reach * 0.5) * 0.1,
                (next(reach as u32) - reach * 0.5) * 0.1,
            );
        let nearest = grids
            .iter()
            .filter_map(|grid| {
                let mut one = GridCollider::default();
                one.add(grid);
                one.sweep(from, to)
            })
            .map(|contact| (contact.position - from).length())
            .fold(f32::INFINITY, f32::min);
        let found = all.sweep(from, to);
        match found {
            Some(contact) => {
                hits += 1;
                assert!(
                    ((contact.position - from).length() - nearest).abs() < 1e-4,
                    "round {round}"
                );
            }
            None => assert!(nearest.is_infinite(), "round {round}"),
        }
    }
    assert!(hits > 100, "only {hits} sweeps hit");
}
