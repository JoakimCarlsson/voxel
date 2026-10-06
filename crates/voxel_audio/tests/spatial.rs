//! Distance attenuation, cones, panning and Doppler.

use voxel_audio::{
    Attenuation, Cone, Rolloff, SpatialInput, cone_attenuation, distance_attenuation, spatialize,
};
use voxel_math::Vec3;

/// Whether two floats differ by less than a tolerance.
fn near(a: f32, b: f32, tolerance: f32) -> bool {
    (a - b).abs() <= tolerance
}

/// A listener at the origin facing negative z, and a source there too.
fn input() -> SpatialInput {
    SpatialInput {
        listener_position: Vec3::default(),
        listener_forward: Vec3::new(0.0, 0.0, -1.0),
        listener_right: Vec3::new(1.0, 0.0, 0.0),
        listener_velocity: Vec3::default(),
        source_position: Vec3::default(),
        source_forward: Vec3::new(0.0, 0.0, -1.0),
        source_velocity: Vec3::default(),
        attenuation: Attenuation {
            rolloff: Rolloff::InverseDistance,
            minimum_distance: 1.0,
            maximum_distance: 100.0,
        },
        cone: Cone {
            inner_degrees: 360.0,
            outer_degrees: 360.0,
            outer_gain: 0.0,
        },
        doppler: false,
        doppler_scale: 1.0,
    }
}

#[test]
fn attenuation_follows_the_rolloff() {
    let mut attenuation = Attenuation {
        rolloff: Rolloff::InverseDistance,
        minimum_distance: 1.0,
        maximum_distance: 11.0,
    };
    assert!(near(distance_attenuation(&attenuation, 0.5), 1.0, 1e-5));
    assert!(near(distance_attenuation(&attenuation, 1.0), 1.0, 1e-5));
    assert!(near(distance_attenuation(&attenuation, 20.0), 0.0, 1e-5));
    let near_gain = distance_attenuation(&attenuation, 2.0);
    let far_gain = distance_attenuation(&attenuation, 6.0);
    assert!(near_gain > far_gain);
    assert!(far_gain > 0.0);

    attenuation.rolloff = Rolloff::Linear;
    assert!(near(distance_attenuation(&attenuation, 6.0), 0.5, 1e-5));
    attenuation.rolloff = Rolloff::None;
    assert!(near(distance_attenuation(&attenuation, 500.0), 1.0, 1e-5));
}

#[test]
fn a_cone_narrows_the_sound() {
    let forward = Vec3::new(0.0, 0.0, -1.0);
    let mut cone = Cone {
        inner_degrees: 360.0,
        outer_degrees: 360.0,
        outer_gain: 0.0,
    };
    let behind = Vec3::new(0.0, 0.0, 1.0);
    assert!(near(cone_attenuation(&cone, forward, behind), 1.0, 1e-5));
    cone.inner_degrees = 60.0;
    cone.outer_degrees = 120.0;
    cone.outer_gain = 0.25;
    assert!(near(cone_attenuation(&cone, forward, forward), 1.0, 1e-5));
    assert!(near(cone_attenuation(&cone, forward, behind), 0.25, 1e-5));
    let edge = cone_attenuation(&cone, forward, Vec3::new(1.0, 0.0, -1.0));
    assert!(near(edge, 0.625, 1e-3));
    let beside = cone_attenuation(&cone, forward, Vec3::new(1.0, 0.0, 0.0));
    assert!(near(beside, 0.25, 1e-5));
}

#[test]
fn panning_follows_the_side_and_the_back_is_quieter() {
    let mut heard = input();
    heard.attenuation = Attenuation {
        rolloff: Rolloff::None,
        minimum_distance: 1.0,
        maximum_distance: 100.0,
    };
    heard.source_position = Vec3::new(5.0, 0.0, 0.0);
    let right = spatialize(&heard);
    assert!(right.gain_right > right.gain_left);
    assert!(near(right.distance, 5.0, 1e-5));

    heard.source_position = Vec3::new(-5.0, 0.0, 0.0);
    let left = spatialize(&heard);
    assert!(left.gain_left > left.gain_right);
    assert!(near(left.gain_left, right.gain_right, 1e-4));

    heard.source_position = Vec3::new(0.0, 0.0, -5.0);
    let front = spatialize(&heard);
    assert!(near(front.gain_left, front.gain_right, 1e-4));

    heard.source_position = Vec3::new(0.0, 0.0, 5.0);
    let back = spatialize(&heard);
    assert!(near(back.gain_left, back.gain_right, 1e-4));
    assert!(back.gain_left < front.gain_left);
}

#[test]
fn doppler_shifts_the_rate_with_motion() {
    let mut heard = input();
    heard.attenuation = Attenuation {
        rolloff: Rolloff::None,
        minimum_distance: 1.0,
        maximum_distance: 100.0,
    };
    heard.source_position = Vec3::new(0.0, 0.0, -5.0);
    heard.doppler = false;
    assert!(near(spatialize(&heard).rate, 1.0, 1e-5));
    heard.doppler = true;
    heard.source_velocity = Vec3::new(0.0, 0.0, 20.0);
    assert!(spatialize(&heard).rate > 1.0);
    heard.source_velocity = Vec3::new(0.0, 0.0, -20.0);
    assert!(spatialize(&heard).rate < 1.0);
    heard.doppler_scale = 0.0;
    assert!(near(spatialize(&heard).rate, 1.0, 1e-5));

    heard.source_position = Vec3::default();
    heard.doppler = true;
    heard.doppler_scale = 1.0;
    assert!(near(spatialize(&heard).rate, 1.0, 1e-5));
}
