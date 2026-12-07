//! Building the scalar constraint of one contact: anchors, effective masses,
//! friction frame and the carried-over impulses.

use crate::solver;
use voxel_math::{Basis, Vec3, select_clamp};

use crate::contact::{Contact, MIN_FRICTION_WEIGHT};
use crate::solver::{BodyProps, BodyState, ScalarConstraint, Sym3, V3};

/// Multiple of the linear slop that scales the friction anchor weights.
pub const SPECULATIVE_SCALE: f32 = 4.0;

/// A contact queued for preparation with its resolved body slots.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ConstraintEntry {
    /// Contact index.
    pub contact: u32,
    /// Body slot of shape a.
    pub body_a: u32,
    /// Body slot of shape b; a read-only slot when `b_fixed`.
    pub body_b: u32,
    /// Whether shape b belongs to a static or kinematic body.
    pub b_fixed: bool,
}

/// Scalar view of one body used while preparing constraints.
#[derive(Clone, Copy, Debug)]
struct PrepBody {
    /// Linear velocity.
    velocity: Vec3,
    /// Angular velocity.
    angular_velocity: Vec3,
    /// Reciprocal of the mass.
    inverse_mass: f32,
    /// Inverse inertia tensor in world space.
    inverse_inertia: Basis,
    /// World position of the centre of mass.
    center: Vec3,
}

/// Contact anchors relative to the centres of body a and body b.
#[derive(Clone, Copy, Debug)]
struct PrepAnchors {
    /// Anchor relative to body a.
    a: Vec3,
    /// Anchor relative to body b.
    b: Vec3,
}

/// Tangent basis and tuning needed to prepare the friction of a contact.
#[derive(Clone, Copy, Debug)]
struct FrictionSetup {
    /// First friction tangent.
    tangent1: Vec3,
    /// Second friction tangent.
    tangent2: Vec3,
    /// Rolling resistance of the contact.
    rolling_resistance: f32,
    /// Distance over which friction anchor weights fall off.
    speculative: f32,
}

/// Builds a unit vector perpendicular to a unit vector.
fn perpendicular(n: Vec3) -> Vec3 {
    if n.x.abs() > 0.57735 {
        return Vec3::new(n.y, -n.x, 0.0).normalize();
    }
    Vec3::new(0.0, n.z, -n.y).normalize()
}

/// Reads the preparation view of the body in a slot.
fn prep_body(states: &[BodyState], props: &[BodyProps], slot: u32) -> PrepBody {
    let body = &props[slot as usize];
    PrepBody {
        velocity: states[slot as usize].velocity,
        angular_velocity: states[slot as usize].angular_velocity,
        inverse_mass: body.inverse_mass,
        inverse_inertia: body.inverse_inertia,
        center: body.center,
    }
}

/// Computes the effective mass along a direction at two anchors: the inverse of
/// the combined inverse mass, or zero when both bodies are immovable.
fn effective_mass(a: &PrepBody, b: &PrepBody, ra: Vec3, rb: Vec3, direction: Vec3) -> f32 {
    let rna = ra.cross(direction);
    let rnb = rb.cross(direction);
    let k = a.inverse_mass
        + b.inverse_mass
        + rna.dot(a.inverse_inertia * rna)
        + rnb.dot(b.inverse_inertia * rnb);
    if k > 0.0 { 1.0 / k } else { 0.0 }
}

/// Most times lighter one body of a contact may be than the other as the
/// contact sees them. A body far lighter than the one it is pressed by, as a
/// crumb under a falling wall, cannot push back within the solver's few
/// iterations, and the wall crushes through it; seen as this much lighter at
/// most it holds, and its push is still small beside the wall's weight.
const MAX_CONTACT_MASS_RATIO: f32 = 4.0;

/// Returns the two bodies of a contact with the lighter one's inverse mass
/// and inertia scaled down so that it is at most [`MAX_CONTACT_MASS_RATIO`]
/// times lighter than the other. A fixed body, of zero inverse mass, is
/// left as it is, and so is the body beside it.
fn limit_mass_ratio(mut a: PrepBody, mut b: PrepBody) -> (PrepBody, PrepBody) {
    if a.inverse_mass > 0.0 && b.inverse_mass > 0.0 {
        let (light, heavy) = if a.inverse_mass > b.inverse_mass {
            (&mut a, &b)
        } else {
            (&mut b, &a)
        };
        let most = MAX_CONTACT_MASS_RATIO * heavy.inverse_mass;
        if light.inverse_mass > most {
            let scale = most / light.inverse_mass;
            light.inverse_mass = most;
            light.inverse_inertia = light.inverse_inertia * scale;
        }
    }
    (a, b)
}

/// Computes the relative anchor velocity of body b against body a along a
/// direction.
fn prep_relative_velocity(a: &PrepBody, b: &PrepBody, r: &PrepAnchors, direction: Vec3) -> f32 {
    let va = a.velocity + a.angular_velocity.cross(r.a);
    let vb = b.velocity + b.angular_velocity.cross(r.b);
    (vb - va).dot(direction)
}

/// Reads an anchor of a constraint point back as a vector.
fn anchor_vec(anchor: V3<f32>) -> Vec3 {
    anchor.to_vec3()
}

/// Computes the friction anchors, lever arms and tangent, twist and rolling
/// masses of a constraint whose points already hold their anchors.
fn prepare_friction(
    c: &mut ScalarConstraint,
    contact: &Contact,
    a: &PrepBody,
    b: &PrepBody,
    setup: &FrictionSetup,
) {
    let manifold = &contact.manifold;
    let tangent1 = setup.tangent1;
    let tangent2 = setup.tangent2;
    let rolling_resistance = setup.rolling_resistance;
    let speculative = setup.speculative;
    let mut center_a = Vec3::ZERO;
    let mut center_b = Vec3::ZERO;
    let mut total_weight = 0.0_f32;
    let inv_tau = 1.0 / speculative;
    for index in 0..manifold.point_count as usize {
        let point = &manifold.points[index];
        let weight = select_clamp(2.0 - point.separation * inv_tau, MIN_FRICTION_WEIGHT, 1.0);
        let pc = &c.points[index];
        center_a += anchor_vec(pc.anchor_a) * weight;
        center_b += anchor_vec(pc.anchor_b) * weight;
        total_weight += weight;
    }
    let inv_weight = if total_weight > 0.0 {
        1.0 / total_weight
    } else {
        0.0
    };
    let anchor_a = center_a * inv_weight;
    let anchor_b = center_b * inv_weight;
    c.friction_anchor_a = V3::from_vec3(anchor_a);
    c.friction_anchor_b = V3::from_vec3(anchor_b);

    for pc in c.points.iter_mut().take(manifold.point_count as usize) {
        let point_anchor = anchor_vec(pc.anchor_a);
        pc.lever_arm = (point_anchor - anchor_a).length();
    }

    let rta1 = anchor_a.cross(tangent1);
    let rta2 = anchor_a.cross(tangent2);
    let rtb1 = anchor_b.cross(tangent1);
    let rtb2 = anchor_b.cross(tangent2);
    let inv_mass = a.inverse_mass + b.inverse_mass;
    let kxx = inv_mass + rta1.dot(a.inverse_inertia * rta1) + rtb1.dot(b.inverse_inertia * rtb1);
    let kyy = inv_mass + rta2.dot(a.inverse_inertia * rta2) + rtb2.dot(b.inverse_inertia * rtb2);
    let kxy = rta1.dot(a.inverse_inertia * rta2) + rtb1.dot(b.inverse_inertia * rtb2);
    let tangent_det = kxx * kyy - kxy * kxy;
    if tangent_det != 0.0 {
        let inv = 1.0 / tangent_det;
        c.tangent_mass_xx = kyy * inv;
        c.tangent_mass_xy = -kxy * inv;
        c.tangent_mass_yy = kxx * inv;
    }

    let normal = manifold.normal;
    let angular = a.inverse_inertia + b.inverse_inertia;
    let twist = normal.dot(angular * normal);
    c.twist_mass = if twist > 0.0 { 1.0 / twist } else { 0.0 };
    if rolling_resistance > 0.0 && angular.determinant() > 0.0 {
        c.rolling_mass = Sym3::from_basis(&angular.inverse());
    }
}

/// Builds the scalar constraint of one contact and stores the relative
/// velocities of its points in the manifold.
///
/// `states` and `props` are the body arrays of the step, indexed by the slots
/// in the entry; they are only read. The contact's accumulated normal and
/// friction impulses become the constraint's initial impulses.
pub fn prepare_constraint(
    entry: &ConstraintEntry,
    contact: &mut Contact,
    states: &[BodyState],
    props: &[BodyProps],
    context: &solver::Context,
) -> ScalarConstraint {
    let (a, b) = limit_mass_ratio(
        prep_body(states, props, entry.body_a),
        prep_body(states, props, entry.body_b),
    );

    let mut c = ScalarConstraint {
        body_a: [entry.body_a],
        body_b: [entry.body_b],
        contact: [entry.contact],
        point_count: contact.manifold.point_count,
        ..ScalarConstraint::default()
    };
    let n = contact.manifold.normal;
    let tangent1 = perpendicular(n);
    let tangent2 = tangent1.cross(n);
    c.normal = V3::from_vec3(n);
    c.tangent1 = V3::from_vec3(tangent1);
    c.tangent2 = V3::from_vec3(tangent2);
    let softness = if entry.b_fixed {
        &context.static_softness
    } else {
        &context.contact_softness
    };
    c.bias_rate = softness.bias_rate;
    c.mass_scale = softness.mass_scale;
    c.impulse_scale = softness.impulse_scale;
    c.friction = contact.friction;
    c.restitution = contact.restitution;
    c.rolling_resistance = contact.rolling_resistance;
    c.inverse_mass_a = a.inverse_mass;
    c.inverse_mass_b = b.inverse_mass;
    c.inverse_inertia_a = Sym3::from_basis(&a.inverse_inertia);
    c.inverse_inertia_b = Sym3::from_basis(&b.inverse_inertia);

    for index in 0..contact.manifold.point_count as usize {
        let point = &mut contact.manifold.points[index];
        let pc = &mut c.points[index];
        let anchor_a = point.point - a.center;
        let anchor_b = point.point - b.center;
        pc.anchor_a = V3::from_vec3(anchor_a);
        pc.anchor_b = V3::from_vec3(anchor_b);
        pc.base_separation = point.separation - (anchor_b - anchor_a).dot(n);
        pc.normal_mass = effective_mass(&a, &b, anchor_a, anchor_b, n);
        pc.relative_velocity = prep_relative_velocity(
            &a,
            &b,
            &PrepAnchors {
                a: anchor_a,
                b: anchor_b,
            },
            n,
        );
        pc.normal_impulse = point.normal_impulse;
        point.relative_velocity = pc.relative_velocity;
    }
    prepare_friction(
        &mut c,
        contact,
        &a,
        &b,
        &FrictionSetup {
            tangent1,
            tangent2,
            rolling_resistance: contact.rolling_resistance,
            speculative: SPECULATIVE_SCALE * context.linear_slop,
        },
    );
    let impulses = &contact.friction_impulses;
    c.tangent_impulse_x = impulses.tangent[0];
    c.tangent_impulse_y = impulses.tangent[1];
    c.twist_impulse = impulses.twist;
    c.rolling_impulse = V3::from_vec3(impulses.rolling);
    c
}
