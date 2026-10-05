//! Ports of the C++ particle field tests that need no scene.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test code asserts through panics"
)]

mod support;

use support::{close, close3};
use voxel_document::{Field, FieldCover, ParticleEffect};
use voxel_math::Vec3;
use voxel_particles::field::{
    FieldFrame, FieldState, IMPACT_LIFT, NO_COVER, SPEED_STEPS, TRAVEL_CYCLES, advance_field,
    field_edge_fade, field_impact, field_near_fade, field_position, field_speed_factor,
    field_velocity,
};
use voxel_particles::{EffectHandle, IMPACT_MAX_COUNT, ParticleWorld, field_count, impact_count};

/// A field of the usual 40 by 32 by 40 metre box.
fn standard_field() -> Field {
    Field {
        enabled: true,
        extents: Vec3::new(40.0, 32.0, 40.0),
        ..Field::default()
    }
}

/// The difference of two values on a ring of `period`, in `[-period / 2, period / 2]`.
fn wrapped_difference(a: f32, b: f32, period: f32) -> f32 {
    let mut difference = (a - b) % period;
    if difference > period * 0.5 {
        difference -= period;
    } else if difference < -period * 0.5 {
        difference += period;
    }
    difference
}

/// The particle and impact counts follow density, ratio and caps.
#[test]
fn counts() {
    let mut field = Field {
        enabled: true,
        extents: Vec3::new(10.0, 10.0, 10.0),
        density: 2.0,
        ..Field::default()
    };
    assert_eq!(field_count(&field, 1.0), 2000);
    assert_eq!(field_count(&field, 0.5), 1000);
    assert_eq!(field_count(&field, 0.0), 0);
    assert_eq!(field_count(&field, 4.0), 2000);
    field.extents = Vec3::new(200.0, 200.0, 200.0);
    field.density = 100.0;
    assert_eq!(field_count(&field, 1.0), voxel_particles::FIELD_MAX_COUNT);
    field.enabled = false;
    assert_eq!(field_count(&field, 1.0), 0);
    field.enabled = true;
    field.cover = FieldCover::Stop;
    field.impact_ratio = 0.1;
    assert_eq!(impact_count(&field, 1000), 100);
    assert_eq!(impact_count(&field, 0), 0);
    assert_eq!(impact_count(&field, 10_000_000), IMPACT_MAX_COUNT);
    field.cover = FieldCover::Ignore;
    assert_eq!(impact_count(&field, 1000), 0);
}

/// Positions wrap into the box around the centre and are stable.
#[test]
fn positions() {
    let field = Field {
        velocity: Vec3::new(0.0, -9.0, 0.0),
        speed_random: 0.15,
        sway: Vec3::new(0.4, 0.2, 0.3),
        ..standard_field()
    };
    let frame = FieldFrame {
        center: Vec3::new(100.0, 5.0, -30.0),
        seed: 7,
        state: FieldState {
            travel: Vec3::new(3.0, -120.0, 1.0),
            drift: Vec3::new(4.0, 0.0, 9.0),
            phase: Vec3::new(1.0, 2.0, 0.0),
            clock: 0.0,
        },
    };
    let mut moved = false;
    for index in 0..512 {
        let position = field_position(&field, &frame, index);
        assert!((position.x - frame.center.x).abs() <= 20.001);
        assert!((position.y - frame.center.y).abs() <= 16.001);
        assert!((position.z - frame.center.z).abs() <= 20.001);
        assert_eq!(field_position(&field, &frame, index), position);
        moved = moved || !close3(position, field_position(&field, &frame, index + 1), 1e-5);
    }
    assert!(moved);

    let shifted = FieldFrame {
        center: frame.center + Vec3::new(field.extents.x, 0.0, 0.0),
        ..frame
    };
    let base = field_position(&field, &frame, 11);
    let moved_box = field_position(&field, &shifted, 11);
    assert!(close3(
        moved_box,
        base + Vec3::new(field.extents.x, 0.0, 0.0),
        2e-3
    ));

    let nudged = FieldFrame {
        center: frame.center + Vec3::new(0.25, 0.1, -0.2),
        ..frame
    };
    let identical = (0..256)
        .filter(|&index| {
            close3(
                field_position(&field, &frame, index),
                field_position(&field, &nudged, index),
                1e-5,
            )
        })
        .count();
    assert!(identical > 240);
}

/// Advancing moves particles by velocity, wraps the drift and repeats per cycle.
#[test]
fn motion() {
    let field = Field {
        velocity: Vec3::new(0.0, -8.0, 0.0),
        speed_random: 0.0,
        ..standard_field()
    };
    let mut frame = FieldFrame {
        seed: 3,
        ..FieldFrame::default()
    };
    let start = field_position(&field, &frame, 5);
    advance_field(&field, Vec3::ZERO, 0.5, &mut frame.state);
    let later = field_position(&field, &frame, 5);
    assert!(close(
        wrapped_difference(later.y, start.y, 32.0),
        -4.0,
        5e-3
    ));
    assert!(close(later.x, start.x, 1e-3));

    let mut cycle = FieldFrame {
        seed: 3,
        ..FieldFrame::default()
    };
    advance_field(&field, Vec3::ZERO, 4.0, &mut cycle.state);
    let origin = FieldFrame {
        seed: 3,
        ..FieldFrame::default()
    };
    assert!(close3(
        field_position(&field, &cycle, 5),
        field_position(&field, &origin, 5),
        5e-3
    ));

    let mut state = FieldState::default();
    advance_field(&field, Vec3::new(6.0, 0.0, -3.0), 2.0, &mut state);
    assert!(close(state.drift.x, 12.0, 1e-5));
    assert!(close(
        state.drift.z,
        wrapped_difference(-6.0, 0.0, 40.0),
        1e-5
    ));
    advance_field(&field, Vec3::new(30.0, 0.0, 0.0), 1.0, &mut state);
    assert!(state.drift.x >= 0.0 && state.drift.x < 40.0);
    assert!(close(state.drift.x, 2.0, 1e-3));
}

/// Particles do not jump when the travel wraps.
#[test]
fn travel_seam() {
    let field = Field {
        velocity: Vec3::new(1.5, -9.0, 0.5),
        speed_random: 0.15,
        ..standard_field()
    };
    let frame = FieldFrame {
        seed: 9,
        state: FieldState {
            travel: Vec3::new(
                -40.0 * TRAVEL_CYCLES + 0.04,
                -32.0 * TRAVEL_CYCLES + 0.09,
                -40.0 * TRAVEL_CYCLES + 0.03,
            ),
            ..FieldState::default()
        },
        ..FieldFrame::default()
    };
    let mut after = frame;
    advance_field(&field, Vec3::ZERO, 0.02, &mut after.state);
    assert!(after.state.travel.y > -32.0 * TRAVEL_CYCLES * 0.5);
    for index in 0..64 {
        let speed = field_speed_factor(&field, frame.seed, index);
        let from = field_position(&field, &frame, index);
        let to = field_position(&field, &after, index);
        assert!((wrapped_difference(to.y, from.y, 32.0) - (-9.0 * 0.02 * speed)).abs() < 0.06);
        assert!((wrapped_difference(to.x, from.x, 40.0) - (1.5 * 0.02 * speed)).abs() < 0.06);
    }
}

/// Speed factors stay in range and on the quantisation grid.
#[test]
fn speed_factors() {
    let mut field = Field {
        speed_random: 0.2,
        ..Field::default()
    };
    for index in 0..256 {
        let factor = field_speed_factor(&field, 5, index);
        assert!((0.8 - 1e-3..=1.2 + 1e-3).contains(&factor));
        let steps = factor * SPEED_STEPS;
        assert!(close(steps, steps.round(), 1e-2));
    }
    field.speed_random = 0.0;
    assert!(close(field_speed_factor(&field, 5, 3), 1.0, 1e-5));
    let velocity = field_velocity(&field, Vec3::new(2.0, 0.0, 0.0), 5, 3);
    assert!(close(velocity.x, 2.0, 1e-5));
    assert!(close(velocity.y, field.velocity.y, 1e-5));
}

/// Edge and near fades are zero and one at their limits.
#[test]
fn fades() {
    let mut field = Field {
        extents: Vec3::new(40.0, 32.0, 40.0),
        edge_fade: 0.3,
        ..Field::default()
    };
    assert!(close(field_edge_fade(&field, Vec3::ZERO), 1.0, 1e-5));
    assert!(close(
        field_edge_fade(&field, Vec3::new(13.0, 0.0, 0.0)),
        1.0,
        1e-5
    ));
    assert!(close(
        field_edge_fade(&field, Vec3::new(20.0, 0.0, 0.0)),
        0.0,
        1e-5
    ));
    assert!(close(
        field_edge_fade(&field, Vec3::new(0.0, 16.0, 0.0)),
        0.0,
        1e-5
    ));
    let half = field_edge_fade(&field, Vec3::new(17.0, 0.0, 0.0));
    assert!(half > 0.1 && half < 0.9);
    field.near_fade_start = 0.3;
    field.near_fade_end = 1.2;
    assert!(close(field_near_fade(&field, 0.1), 0.0, 1e-5));
    assert!(close(field_near_fade(&field, 2.0), 1.0, 1e-5));
    assert!(close(field_near_fade(&field, 0.75), 0.5, 1e-3));
}

/// Impacts land on the cover, respect its absence and its height.
#[test]
fn impacts() {
    let field = standard_field();
    let mut frame = FieldFrame {
        center: Vec3::new(10.0, 2.0, -5.0),
        seed: 4,
        ..FieldFrame::default()
    };
    let flat = |_: f32, _: f32| 0.0;
    let roofs = |x: f32, _: f32| if x > 10.0 { 6.0 } else { 0.0 };
    let nothing = |_: f32, _: f32| NO_COVER;
    let too_high = |_: f32, _: f32| 200.0;
    let mut active = 0;
    let mut roof_hits = 0;
    let candidates = 2000;
    for step in 0..9 {
        frame.state.clock = 100.0 + (0.37 * step as f32);
        for candidate in 0..candidates {
            let impact = field_impact(&field, &frame, 0.3, candidate, flat);
            if !impact.active {
                continue;
            }
            active += 1;
            assert!(close(impact.position.y, IMPACT_LIFT, 1e-4));
            assert!((impact.position.x - frame.center.x).abs() <= 20.001);
            assert!((impact.position.z - frame.center.z).abs() <= 20.001);
            assert!(impact.progress >= 0.0 && impact.progress < 1.0);
            let roofed = field_impact(&field, &frame, 0.3, candidate, roofs);
            if roofed.active {
                assert!(close(roofed.position.x, impact.position.x, 1e-5));
                let expected = if roofed.position.x > 10.0 { 6.0 } else { 0.0 };
                assert!(close(roofed.position.y, expected + IMPACT_LIFT, 1e-4));
                roof_hits += i32::from(expected > 0.0);
            }
            assert!(!field_impact(&field, &frame, 0.3, candidate, nothing).active);
            assert!(!field_impact(&field, &frame, 0.3, candidate, too_high).active);
        }
    }
    let share = active as f32 / (9 * candidates) as f32;
    assert!(share > 0.15 && share < 0.35);
    assert!(roof_hits > 100);
}

/// An impact does not jump when the field clock wraps.
#[test]
fn impact_clock_wrap() {
    let field = standard_field();
    let before = FieldFrame {
        seed: 12,
        state: FieldState {
            clock: voxel_particles::field::CLOCK_WRAP - 0.002,
            ..FieldState::default()
        },
        ..FieldFrame::default()
    };
    let after = FieldFrame {
        state: FieldState {
            clock: 0.0,
            ..before.state
        },
        ..before
    };
    let flat = |_: f32, _: f32| 0.0;
    let mut compared = 0;
    for candidate in 0..4000 {
        let a = field_impact(&field, &before, 0.3, candidate, flat);
        let b = field_impact(&field, &after, 0.3, candidate, flat);
        if a.active && b.active {
            compared += 1;
            assert!(close3(a.position, b.position, 1e-3));
            assert!((a.progress - b.progress).abs() < 0.05);
        }
    }
    assert!(compared > 100);
}

/// A field emitter holds no particles and carries its motion with the wind.
#[test]
fn field_emitter_carries_state() {
    let mut effect = ParticleEffect::default();
    effect.field.enabled = true;
    effect.field.extents = Vec3::new(10.0, 10.0, 10.0);
    effect.field.density = 2.0;
    effect.field.velocity = Vec3::new(0.0, -9.0, 0.0);
    effect.field.speed_random = 0.0;
    effect.wind_influence = 0.5;
    let mut world = ParticleWorld::new();
    let id = world.add_effect(effect, EffectHandle::default());
    let handle = world.create_emitter();
    world.emitter_mut(handle).unwrap().set_effect(id);
    world.set_wind(Vec3::new(4.0, 0.0, 0.0));
    world.advance(0.5, None, &[]);
    let emitter = world.emitter(handle).unwrap();
    assert_eq!(emitter.alive(), 0);
    assert!(emitter.particles().is_empty());
    assert!(close(emitter.field_state().drift.x, 1.0, 1e-3));
    assert!(close(emitter.field_state().travel.y, -4.5, 1e-3));
    assert!(close(emitter.field_state().clock, 0.5, 1e-4));
}
