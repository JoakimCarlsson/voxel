//! Ports of the C++ particle simulation tests that need no scene.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test code asserts through panics"
)]

mod support;

use support::{BoxCollider, advance_for, close, close3, make_sparks, set_range};
use voxel_document::{
    CollisionMode, Color, CurveInterpolation, CurvePoint, EmissionShape, Gradient, GradientStop,
    ParticleColor, ParticleEffect, SubEmitterMode, read_particle_text, write_particle_text,
};
use voxel_math::{Aabb, Basis, Transform, Vec3};
use voxel_particles::{
    EffectHandle, ParameterId, ParticleMover, ParticleSpawn, ParticleWorld, parameter_mut,
    sample_curve, sample_gradient,
};

/// Curves clamp, interpolate linearly and smooth.
#[test]
fn curves_and_gradients_sample() {
    let mut curve = voxel_document::Curve::default();
    assert!(close(sample_curve(&curve, 0.3), 1.0, 1e-5));
    curve.points = vec![
        CurvePoint {
            offset: 0.0,
            value: 0.0,
        },
        CurvePoint {
            offset: 1.0,
            value: 2.0,
        },
    ];
    assert!(close(sample_curve(&curve, 0.25), 0.5, 1e-5));
    curve.interpolation = CurveInterpolation::Smooth;
    assert!(close(sample_curve(&curve, 0.5), 1.0, 1e-5));
    assert!(sample_curve(&curve, 0.25) < 0.5);
    assert!(close(sample_curve(&curve, 5.0), 2.0, 1e-5));

    let mut gradient = Gradient::default();
    let white = sample_gradient(&gradient, 0.5);
    assert_eq!(white.color, Color::default());
    assert!(close(white.alpha, 1.0, 0.0));
    gradient.stops = vec![
        GradientStop {
            offset: 0.0,
            value: ParticleColor {
                color: Color::new(0.0, 0.0, 0.0),
                alpha: 0.0,
            },
        },
        GradientStop {
            offset: 1.0,
            value: ParticleColor {
                color: Color::new(1.0, 1.0, 1.0),
                alpha: 1.0,
            },
        },
    ];
    let middle = sample_gradient(&gradient, 0.5);
    assert!(close(middle.color.g, 0.5, 1e-5) && close(middle.alpha, 0.5, 1e-5));
}

/// An effect survives its file round trip with its parameters.
#[test]
fn effect_file_round_trips() {
    let mut effect = make_sparks();
    effect.one_shot = true;
    effect.explosiveness = 0.5;
    effect.emission.shape = EmissionShape::Ring;
    effect.emission.ring_radius = 2.0;
    effect.collision.mode = CollisionMode::Rigid;
    effect.collision.bounce = 0.5;
    let parsed = read_particle_text(&write_particle_text(&effect)).unwrap();
    assert_eq!(parsed, effect);
}

/// Steady, explosive, one shot and thinned emission produce the expected
/// particle counts.
#[test]
fn emission_timing() {
    let mut world = ParticleWorld::new();
    let steady = world.add_effect(make_sparks(), EffectHandle::default());
    let handle = world.create_emitter();
    world.emitter_mut(handle).unwrap().set_effect(steady);
    let half = advance_for(&mut world, 0.5, None);
    assert!((4..=6).contains(&half));
    assert_eq!(advance_for(&mut world, 2.0, None), 10);

    let burst = ParticleEffect {
        explosiveness: 1.0,
        ..make_sparks()
    };
    let mut explosive = ParticleWorld::new();
    let blast = explosive.create_emitter();
    let effect = explosive.add_effect(burst.clone(), EffectHandle::default());
    explosive.emitter_mut(blast).unwrap().set_effect(effect);
    explosive.advance(1.0 / 60.0, None, &[]);
    assert_eq!(explosive.emitter(blast).unwrap().alive(), 10);

    let once = ParticleEffect {
        one_shot: true,
        ..burst.clone()
    };
    let mut single = ParticleWorld::new();
    let shot = single.create_emitter();
    let effect = single.add_effect(once, EffectHandle::default());
    single.emitter_mut(shot).unwrap().set_effect(effect);
    assert_eq!(advance_for(&mut single, 0.5, None), 10);
    advance_for(&mut single, 1.5, None);
    let emitter = single.emitter(shot).unwrap();
    assert_eq!(emitter.alive(), 0);
    assert!(!emitter.emitting());
    assert!(!emitter.active());
    single.emitter_mut(shot).unwrap().restart();
    single.advance(1.0 / 60.0, None, &[]);
    assert_eq!(single.emitter(shot).unwrap().alive(), 10);

    let mut ratio = ParticleWorld::new();
    let thin = ratio.create_emitter();
    let effect = ratio.add_effect(burst, EffectHandle::default());
    {
        let emitter = ratio.emitter_mut(thin).unwrap();
        emitter.set_effect(effect);
        emitter.set_amount_ratio(0.0);
    }
    ratio.advance(1.0 / 60.0, None, &[]);
    assert_eq!(ratio.emitter(thin).unwrap().alive(), 0);
    ratio.emitter_mut(thin).unwrap().burst(3);
    ratio.advance(1.0 / 60.0, None, &[]);
    assert_eq!(ratio.emitter(thin).unwrap().alive(), 3);
}

/// Particles fly straight from the emitter and damping stops them.
#[test]
fn motion_and_damping() {
    let mut world = ParticleWorld::new();
    let handle = world.create_emitter();
    let effect = ParticleEffect {
        explosiveness: 1.0,
        ..make_sparks()
    };
    let id = world.add_effect(effect.clone(), EffectHandle::default());
    {
        let emitter = world.emitter_mut(handle).unwrap();
        emitter.set_effect(id);
        emitter.teleport(Transform::new(Basis::IDENTITY, Vec3::new(5.0, 0.0, 0.0)));
    }
    advance_for(&mut world, 0.5, None);
    for particle in world.emitter(handle).unwrap().particles() {
        assert!(close3(
            particle.position,
            Vec3::new(5.0, particle.age * 2.0, 0.0),
            1e-3
        ));
    }

    let mut falling = effect;
    falling.gravity = Vec3::new(0.0, -10.0, 0.0);
    set_range(&mut falling, ParameterId::InitialVelocity, 0.0, 0.0);
    set_range(&mut falling, ParameterId::Damping, 100.0, 100.0);
    let mut damped = ParticleWorld::new();
    let still = damped.create_emitter();
    let id = damped.add_effect(falling, EffectHandle::default());
    damped.emitter_mut(still).unwrap().set_effect(id);
    advance_for(&mut damped, 0.5, None);
    for particle in damped.emitter(still).unwrap().particles() {
        assert!(close(particle.position.y, 0.0, 1e-3));
    }
}

/// Two runs with the same seed produce identical particles.
#[test]
fn determinism() {
    let mut effect = ParticleEffect {
        spread_degrees: 90.0,
        randomness: 1.0,
        ..make_sparks()
    };
    effect.emission.shape = EmissionShape::Sphere;
    effect.turbulence.enabled = true;
    set_range(&mut effect, ParameterId::TurbulenceInfluence, 0.2, 0.4);
    let run = || {
        let mut world = ParticleWorld::new();
        let handle = world.create_emitter();
        let id = world.add_effect(effect.clone(), EffectHandle::default());
        let emitter = world.emitter_mut(handle).unwrap();
        emitter.set_effect(id);
        emitter.set_seed(1234);
        advance_for(&mut world, 1.5, None);
        world
            .emitter(handle)
            .unwrap()
            .particles()
            .iter()
            .map(|particle| particle.position)
            .collect::<Vec<_>>()
    };
    assert_eq!(run(), run());
}

/// A local particle keeps its local position when the emitter moves.
#[test]
fn local_coordinates() {
    let effect = ParticleEffect {
        explosiveness: 1.0,
        local_coords: true,
        ..make_sparks()
    };
    let mut world = ParticleWorld::new();
    let handle = world.create_emitter();
    let id = world.add_effect(effect, EffectHandle::default());
    world.emitter_mut(handle).unwrap().set_effect(id);
    advance_for(&mut world, 0.25, None);
    let before = world.emitter(handle).unwrap().particles()[0].position;
    world
        .emitter_mut(handle)
        .unwrap()
        .set_transform(Transform::new(Basis::IDENTITY, Vec3::new(0.0, 0.0, 3.0)));
    world.advance(0.0, None, &[]);
    assert!(close3(
        world.emitter(handle).unwrap().particles()[0].position,
        before,
        1e-5
    ));
}

/// A floor of boxes the collision tests drop particles on.
fn floor() -> BoxCollider {
    BoxCollider {
        boxes: vec![Aabb::new(
            Vec3::new(-1.0, -0.2, -1.0),
            Vec3::new(1.0, 0.0, 1.0),
        )],
    }
}

/// Rigid particles rest on the floor and hide on contact particles vanish.
#[test]
fn collision() {
    let collider = floor();
    let hit = voxel_particles::ParticleCollider::sweep(
        &collider,
        Vec3::new(0.0, 1.0, 0.0),
        Vec3::new(0.0, -1.0, 0.0),
    )
    .unwrap();
    assert!(close(hit.position.y, 0.0, 1e-3));
    assert!(close3(hit.normal, Vec3::new(0.0, 1.0, 0.0), 1e-5));
    assert!(
        voxel_particles::ParticleCollider::sweep(
            &collider,
            Vec3::new(0.0, 1.0, 0.0),
            Vec3::new(0.0, 0.5, 0.0)
        )
        .is_none()
    );

    let mut effect = ParticleEffect {
        explosiveness: 1.0,
        lifetime: 3.0,
        gravity: Vec3::new(0.0, -9.8, 0.0),
        ..make_sparks()
    };
    set_range(&mut effect, ParameterId::InitialVelocity, 0.0, 0.0);
    effect.collision.mode = CollisionMode::Rigid;
    effect.collision.bounce = 0.3;
    let mut world = ParticleWorld::new();
    let handle = world.create_emitter();
    let id = world.add_effect(effect.clone(), EffectHandle::default());
    {
        let emitter = world.emitter_mut(handle).unwrap();
        emitter.set_effect(id);
        emitter.teleport(Transform::new(Basis::IDENTITY, Vec3::new(0.0, 1.0, 0.0)));
    }
    advance_for(&mut world, 2.0, Some(&collider));
    assert!(world.stats().collisions > 0 || world.emitter(handle).unwrap().alive() > 0);
    for particle in world.emitter(handle).unwrap().particles() {
        assert!(particle.position.y >= -1e-3);
    }

    effect.collision.mode = CollisionMode::HideOnContact;
    let mut hiding = ParticleWorld::new();
    let gone = hiding.create_emitter();
    let id = hiding.add_effect(effect, EffectHandle::default());
    {
        let emitter = hiding.emitter_mut(gone).unwrap();
        emitter.set_effect(id);
        emitter.teleport(Transform::new(Basis::IDENTITY, Vec3::new(0.0, 1.0, 0.0)));
    }
    assert_eq!(advance_for(&mut hiding, 1.0, Some(&collider)), 0);
}

/// Dying parents spawn their sub emitter particles.
#[test]
fn sub_emitter_at_end() {
    let child = ParticleEffect {
        amount: 64,
        lifetime: 5.0,
        ..make_sparks()
    };
    let mut parent = ParticleEffect {
        explosiveness: 1.0,
        one_shot: true,
        lifetime: 0.2,
        ..make_sparks()
    };
    parent.sub_emitter.mode = SubEmitterMode::AtEnd;
    parent.sub_emitter.amount = 4;
    let mut world = ParticleWorld::new();
    let sub = world.add_effect(child, EffectHandle::default());
    let top = world.add_effect(parent, sub);
    let handle = world.create_emitter();
    world.emitter_mut(handle).unwrap().set_effect(top);
    advance_for(&mut world, 0.5, None);
    let spawned = world
        .emitter(handle)
        .unwrap()
        .sub_particles()
        .iter()
        .filter(|particle| particle.active)
        .count();
    assert_eq!(spawned, 40);
}

/// Manually emitted particles take the request's position, velocity and tint.
#[test]
fn emit_takes_explicit_state() {
    let mut effect = ParticleEffect {
        amount: 8,
        lifetime: 2.0,
        ..make_sparks()
    };
    set_range(&mut effect, ParameterId::InitialVelocity, 0.0, 0.0);
    effect.color = Color::new(0.5, 1.0, 1.0);
    let mut world = ParticleWorld::new();
    let handle = world.create_emitter();
    let id = world.add_effect(effect, EffectHandle::default());
    {
        let emitter = world.emitter_mut(handle).unwrap();
        emitter.set_effect(id);
        emitter.set_emitting(false);
        emitter.emit(ParticleSpawn {
            position: Vec3::new(3.0, 0.0, 0.0),
            velocity: Vec3::new(0.0, 1.0, 0.0),
            tint: Color::new(1.0, 0.0, 0.5),
        });
    }
    world.advance(1.0 / 60.0, None, &[]);
    let emitter = world.emitter(handle).unwrap();
    assert_eq!(emitter.alive(), 1);
    for particle in emitter.live_particles() {
        assert!(close(particle.position.x, 3.0, 1e-3));
        assert!(particle.velocity.y > 0.5);
        assert!(close(particle.color.color.r, 0.5, 1e-5));
        assert!(close(particle.color.color.g, 0.0, 1e-5));
        assert!(close(particle.color.color.b, 0.5, 1e-5));
    }
    assert!(emitter.bounds().is_some());
}

/// Builds the solid boxes of the 3 by 2 by 3 metre room, optionally with a hole
/// in the ceiling.
fn room(hole: bool) -> BoxCollider {
    let mut boxes = vec![
        Aabb::new(Vec3::new(-1.5, 0.0, -1.5), Vec3::new(1.5, 0.1, 1.5)),
        Aabb::new(Vec3::new(-1.5, 0.0, -1.5), Vec3::new(-1.4, 2.0, 1.5)),
        Aabb::new(Vec3::new(1.4, 0.0, -1.5), Vec3::new(1.5, 2.0, 1.5)),
        Aabb::new(Vec3::new(-1.5, 0.0, -1.5), Vec3::new(1.5, 2.0, -1.4)),
        Aabb::new(Vec3::new(-1.5, 0.0, 1.4), Vec3::new(1.5, 2.0, 1.5)),
    ];
    if hole {
        boxes.extend([
            Aabb::new(Vec3::new(-1.5, 1.9, -1.5), Vec3::new(0.7, 2.0, 1.5)),
            Aabb::new(Vec3::new(1.3, 1.9, -1.5), Vec3::new(1.5, 2.0, 1.5)),
            Aabb::new(Vec3::new(0.7, 1.9, -1.5), Vec3::new(1.3, 2.0, 0.7)),
            Aabb::new(Vec3::new(0.7, 1.9, 1.3), Vec3::new(1.3, 2.0, 1.5)),
        ]);
    } else {
        boxes.push(Aabb::new(
            Vec3::new(-1.5, 1.9, -1.5),
            Vec3::new(1.5, 2.0, 1.5),
        ));
    }
    BoxCollider { boxes }
}

/// Smoke rising in a room, with or without gas.
fn room_smoke(gas: bool) -> ParticleEffect {
    let mut smoke = ParticleEffect {
        amount: 240,
        lifetime: 60.0,
        explosiveness: 1.0,
        spread_degrees: 60.0,
        gravity: Vec3::new(0.0, 1.5, 0.0),
        ..ParticleEffect::default()
    };
    set_range(&mut smoke, ParameterId::InitialVelocity, 0.2, 0.6);
    set_range(&mut smoke, ParameterId::Damping, 0.4, 0.4);
    smoke.draw.size = 0.35;
    smoke.collision.mode = CollisionMode::Rigid;
    smoke.collision.use_scale = true;
    smoke.gas.enabled = gas;
    smoke
}

/// Counts the smoke particles that left the room through the ceiling.
fn escaped_smoke(gas: bool, hole: bool) -> usize {
    let collider = room(hole);
    let mut world = ParticleWorld::new();
    let handle = world.create_emitter();
    let id = world.add_effect(room_smoke(gas), EffectHandle::default());
    {
        let emitter = world.emitter_mut(handle).unwrap();
        emitter.set_effect(id);
        emitter.set_seed(7);
        emitter.teleport(Transform::new(Basis::IDENTITY, Vec3::new(-0.5, 0.3, -0.5)));
    }
    advance_for(&mut world, 12.0, Some(&collider));
    world
        .emitter(handle)
        .unwrap()
        .particles()
        .iter()
        .filter(|particle| particle.active && particle.position.y > 2.0)
        .count()
}

/// Gas keeps smoke in a closed room and lets it out through a hole, which plain
/// smoke does not find.
#[test]
fn gas_fills_a_room() {
    let smoke = room_smoke(true);
    assert_eq!(
        read_particle_text(&write_particle_text(&smoke)).unwrap(),
        smoke
    );
    assert_eq!(escaped_smoke(true, false), 0);
    assert_eq!(escaped_smoke(false, true), 0);
    assert!(escaped_smoke(true, true) > 20);
}

/// A still gas effect of `amount` particles in a flat box.
fn still_gas(amount: u32) -> ParticleEffect {
    let mut gas = ParticleEffect {
        amount,
        lifetime: 60.0,
        explosiveness: 1.0,
        gravity: Vec3::ZERO,
        ..ParticleEffect::default()
    };
    set_range(&mut gas, ParameterId::InitialVelocity, 0.0, 0.0);
    set_range(&mut gas, ParameterId::Damping, 0.5, 0.5);
    gas.emission.shape = EmissionShape::Box;
    gas.emission.box_extents = Vec3::new(1.0, 0.2, 1.0);
    gas.draw.size = 0.3;
    gas.gas.enabled = true;
    gas.gas.pressure = 0.0;
    gas.gas.viscosity = 0.0;
    gas
}

/// Gas particles of two emitters push each other apart.
#[test]
fn gas_between_emitters() {
    let mut single = still_gas(1);
    single.emission.shape = EmissionShape::Point;
    single.gas.pressure = 2.0;
    let mut world = ParticleWorld::new();
    let effect = world.add_effect(single, EffectHandle::default());
    let first = world.create_emitter();
    let second = world.create_emitter();
    for (handle, seed) in [(first, 1), (second, 2)] {
        let emitter = world.emitter_mut(handle).unwrap();
        emitter.set_effect(effect);
        emitter.set_seed(seed);
    }
    advance_for(&mut world, 2.0, None);
    let a = world.emitter(first).unwrap().particles()[0].position;
    let b = world.emitter(second).unwrap().particles()[0].position;
    assert!((a - b).length() > 0.1);
}

/// A moving box drags gas along and never ends inside it.
#[test]
fn movers_stir_gas() {
    let mut world = ParticleWorld::new();
    let handle = world.create_emitter();
    let id = world.add_effect(still_gas(200), EffectHandle::default());
    {
        let emitter = world.emitter_mut(handle).unwrap();
        emitter.set_effect(id);
        emitter.set_seed(3);
    }
    world.advance(1.0 / 60.0, None, &[]);
    let extent = Vec3::new(0.25, 0.25, 0.25);
    let mut mover = ParticleMover {
        transform: Transform::new(Basis::IDENTITY, Vec3::new(-2.0, 0.0, 0.0)),
        half_extents: extent,
        velocity: Vec3::new(6.0, 0.0, 0.0),
        angular_velocity: Vec3::ZERO,
    };
    for _ in 0..40 {
        mover.transform.origin += mover.velocity * (1.0 / 60.0);
        world.advance(1.0 / 60.0, None, std::slice::from_ref(&mover));
        for particle in world.emitter(handle).unwrap().particles() {
            if !particle.active {
                continue;
            }
            let local = particle.position - mover.transform.origin;
            assert!(
                local.x.abs() >= extent.x - 1e-3
                    || local.y.abs() >= extent.y - 1e-3
                    || local.z.abs() >= extent.z - 1e-3
            );
        }
    }
    let pushed = world
        .emitter(handle)
        .unwrap()
        .particles()
        .iter()
        .fold(0.0_f32, |most, particle| most.max(particle.velocity.x));
    assert!(pushed > 1.0);
}

/// Replacing an effect restarts the emitters on the new data, and asset
/// bindings find and drop effects.
#[test]
fn effects_replace_and_bind() {
    let mut world = ParticleWorld::new();
    let handle = world.add_effect(make_sparks(), EffectHandle::default());
    let asset = voxel_document::Guid { high: 1, low: 2 };
    world.bind_asset_effect(asset, handle);
    assert_eq!(world.find_asset_effect(asset), handle);
    let emitter = world.create_emitter();
    world.emitter_mut(emitter).unwrap().set_effect(handle);
    advance_for(&mut world, 0.5, None);
    let mut bigger = make_sparks();
    bigger.amount = 20;
    parameter_mut(&mut bigger, ParameterId::Scale).minimum = 2.0;
    assert!(world.reload_effect(asset, bigger, EffectHandle::default()));
    advance_for(&mut world, 2.0, None);
    assert_eq!(world.emitter(emitter).unwrap().particles().len(), 20);
    assert_eq!(world.emitter(emitter).unwrap().alive(), 20);
    world.destroy_effect(handle);
    assert!(!world.find_asset_effect(asset).valid());
    assert!(!world.has_effect(handle));
    world.advance(1.0 / 60.0, None, &[]);
    assert_eq!(world.emitter(emitter).unwrap().alive(), 0);
}
