//! The voxel narrowphase: contact normals, points and the open face rules.

use voxel_math::{Basis, Quat, Vec3};
use voxel_physics::collision::voxel_narrow::{Collider, collide_box_voxels, collide_voxels};
use voxel_physics::collision::{BoxPose, Tolerances};
use voxel_physics::material::Material;

use crate::support::{SOLID_ID, collision};

/// A pose for a grid with its middle at `center`.
fn pose(half: Vec3, center: Vec3, basis: Basis) -> BoxPose {
    BoxPose {
        half_extents: half,
        center,
        basis,
    }
}

/// Two flat blocks resting on each other give one manifold with the normal
/// through the touching faces and points on the shared patch.
#[test]
fn flat_faces_make_one_manifold() {
    let upper = collision([6, 6, 6], vec![SOLID_ID; 216]);
    let lower = collision([20, 4, 20], vec![SOLID_ID; 1600]);
    let top = pose(
        upper.half_extents(),
        Vec3::new(0.0, 0.2 + 0.3, 0.0),
        Basis::IDENTITY,
    );
    let floor = pose(lower.half_extents(), Vec3::ZERO, Basis::IDENTITY);
    let clusters = collide_voxels(
        (&top, &upper),
        &Collider::Voxels(&floor, &lower),
        &Tolerances::default(),
        &[],
    );
    assert_eq!(clusters.count, 1);
    let manifold = &clusters.manifolds[0];
    assert!(
        (manifold.normal.y + 1.0).abs() < 1e-4,
        "the normal runs from the cube down"
    );
    assert_eq!(manifold.point_count, 4);
    for point in &manifold.points[..4] {
        assert!(point.separation.abs() < 1e-3);
        assert!((point.point.y - 0.2).abs() < 1e-3);
        assert!(point.point.x.abs() <= 0.3 + 1e-3 && point.point.z.abs() <= 0.3 + 1e-3);
    }
}

/// The four points of a flat contact lie at the corners of the patch, not at
/// the middle of its cells.
#[test]
fn the_points_span_the_patch() {
    let upper = collision([6, 6, 6], vec![SOLID_ID; 216]);
    let lower = collision([20, 4, 20], vec![SOLID_ID; 1600]);
    let top = pose(
        upper.half_extents(),
        Vec3::new(0.0, 0.5, 0.0),
        Basis::IDENTITY,
    );
    let floor = pose(lower.half_extents(), Vec3::ZERO, Basis::IDENTITY);
    let clusters = collide_voxels(
        (&top, &upper),
        &Collider::Voxels(&floor, &lower),
        &Tolerances::default(),
        &[],
    );
    let points = &clusters.manifolds[0].points[..4];
    let reach = points
        .iter()
        .fold(0.0_f32, |reach, point| reach.max(point.point.x.abs()));
    assert!(
        (reach - 0.3).abs() < 0.01,
        "the patch reaches {reach} where the face reaches 0.3"
    );
}

/// Bodies that are apart by more than the speculative distance make no
/// contact.
#[test]
fn separated_shapes_make_nothing() {
    let upper = collision([4, 4, 4], vec![SOLID_ID; 64]);
    let lower = collision([20, 4, 20], vec![SOLID_ID; 1600]);
    let top = pose(
        upper.half_extents(),
        Vec3::new(0.0, 0.2 + 0.2 + 0.05, 0.0),
        Basis::IDENTITY,
    );
    let floor = pose(lower.half_extents(), Vec3::ZERO, Basis::IDENTITY);
    let clusters = collide_voxels(
        (&top, &upper),
        &Collider::Voxels(&floor, &lower),
        &Tolerances::default(),
        &[],
    );
    assert_eq!(clusters.count, 0);
}

/// A speculative contact, a little apart, reports its positive separation.
#[test]
fn a_near_miss_is_speculative() {
    let upper = collision([4, 4, 4], vec![SOLID_ID; 64]);
    let lower = collision([20, 4, 20], vec![SOLID_ID; 1600]);
    let top = pose(
        upper.half_extents(),
        Vec3::new(0.0, 0.2 + 0.2 + 0.01, 0.0),
        Basis::IDENTITY,
    );
    let floor = pose(lower.half_extents(), Vec3::ZERO, Basis::IDENTITY);
    let clusters = collide_voxels(
        (&top, &upper),
        &Collider::Voxels(&floor, &lower),
        &Tolerances::default(),
        &[],
    );
    assert_eq!(clusters.count, 1);
    let separation = clusters.manifolds[0].points[0].separation;
    assert!((separation - 0.01).abs() < 1e-3, "separation {separation}");
}

/// Cells side by side on a flat face have hidden faces against each other, so
/// a body sliding across them meets no contact along the seam.
#[test]
fn seams_make_no_sideways_contact() {
    let upper = collision([4, 4, 4], vec![SOLID_ID; 64]);
    let lower = collision([20, 4, 20], vec![SOLID_ID; 1600]);
    let top = pose(
        upper.half_extents(),
        Vec3::new(0.0, 0.4, 0.0),
        Basis::IDENTITY,
    );
    let floor = pose(lower.half_extents(), Vec3::ZERO, Basis::IDENTITY);
    let clusters = collide_voxels(
        (&top, &upper),
        &Collider::Voxels(&floor, &lower),
        &Tolerances::default(),
        &[],
    );
    for manifold in &clusters.manifolds[..clusters.count] {
        assert!(manifold.normal.x.abs() < 1e-3 && manifold.normal.z.abs() < 1e-3);
    }
}

/// A turned block still gives a normal through the open faces and a point set.
#[test]
fn a_turned_block_keeps_a_vertical_normal() {
    let upper = collision([6, 6, 6], vec![SOLID_ID; 216]);
    let lower = collision([20, 4, 20], vec![SOLID_ID; 1600]);
    let turn = Quat::from_axis_angle(Vec3::new(0.0, 1.0, 0.0), 0.6).to_basis();
    let top = pose(upper.half_extents(), Vec3::new(0.0, 0.5, 0.0), turn);
    let floor = pose(lower.half_extents(), Vec3::ZERO, Basis::IDENTITY);
    let clusters = collide_voxels(
        (&top, &upper),
        &Collider::Voxels(&floor, &lower),
        &Tolerances::default(),
        &[],
    );
    assert!(clusters.count >= 1);
    assert!(clusters.manifolds[0].normal.y < -0.99);
    assert!(clusters.manifolds[0].point_count >= 2);
}

/// Cells that sank into each other by more than half a cell are parted along
/// the shallowest axis of the bounding boxes instead of cancelling out.
#[test]
fn deep_overlap_is_parted_along_one_axis() {
    let a = collision([8, 8, 8], vec![SOLID_ID; 512]);
    let b = collision([8, 8, 8], vec![SOLID_ID; 512]);
    let first = pose(a.half_extents(), Vec3::ZERO, Basis::IDENTITY);
    let second = pose(b.half_extents(), Vec3::new(0.4, 0.0, 0.0), Basis::IDENTITY);
    let clusters = collide_voxels(
        (&first, &a),
        &Collider::Voxels(&second, &b),
        &Tolerances::default(),
        &[],
    );
    assert_eq!(clusters.count, 1);
    let normal = clusters.manifolds[0].normal;
    assert!(normal.x > 0.99, "pushed apart along x, got {normal:?}");
    assert!(clusters.manifolds[0].points[0].separation < -0.3);
}

/// A plain box against voxels gives a contact from the box into the voxels, and
/// the same pair the other way round gives the opposite normal.
#[test]
fn a_box_and_voxels_agree_in_both_orders() {
    let floor_data = collision([20, 4, 20], vec![SOLID_ID; 1600]);
    let floor = pose(floor_data.half_extents(), Vec3::ZERO, Basis::IDENTITY);
    let boxed = pose(
        Vec3::new(0.2, 0.2, 0.2),
        Vec3::new(0.0, 0.4, 0.0),
        Basis::IDENTITY,
    );
    let material = Material::default();
    let down = collide_box_voxels(
        (&boxed, &material),
        (&floor, &floor_data),
        &Tolerances::default(),
        &[],
    );
    assert_eq!(down.count, 1);
    assert!(
        down.manifolds[0].normal.y < -0.99,
        "from the box into the floor"
    );

    let cube = collision([4, 4, 4], vec![SOLID_ID; 64]);
    let cube_pose = pose(
        cube.half_extents(),
        Vec3::new(0.0, 0.4, 0.0),
        Basis::IDENTITY,
    );
    let up = collide_voxels(
        (&floor, &floor_data),
        &Collider::Box(&cube_pose, &material),
        &Tolerances::default(),
        &[],
    );
    assert_eq!(up.count, 1);
    assert!(
        up.manifolds[0].normal.y > 0.99,
        "from the floor into the box"
    );
}

/// A contact with a previous manifold of the same normal keeps its
/// accumulated impulses through the carry.
#[test]
fn impulses_follow_a_contact() {
    let upper = collision([6, 6, 6], vec![SOLID_ID; 216]);
    let lower = collision([20, 4, 20], vec![SOLID_ID; 1600]);
    let top = pose(
        upper.half_extents(),
        Vec3::new(0.0, 0.5, 0.0),
        Basis::IDENTITY,
    );
    let floor = pose(lower.half_extents(), Vec3::ZERO, Basis::IDENTITY);
    let mut first = collide_voxels(
        (&top, &upper),
        &Collider::Voxels(&floor, &lower),
        &Tolerances::default(),
        &[],
    )
    .manifolds[0];
    for point in &mut first.points[..4] {
        point.normal_impulse = 2.5;
    }
    let mut next = collide_voxels(
        (&top, &upper),
        &Collider::Voxels(&floor, &lower),
        &Tolerances::default(),
        &[],
    )
    .manifolds[0];
    voxel_physics::collision::voxel_narrow::carry_impulses(&first, &mut next);
    for point in &next.points[..4] {
        assert!((point.normal_impulse - 2.5).abs() < 1e-6);
        assert!(point.persisted);
    }
}
