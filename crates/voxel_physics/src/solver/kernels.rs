//! The constraint kernels: warm start, biased solve, relax solve and
//! restitution of one contact or of a bundle of contacts, and the write-back of
//! the impulses.
//!
//! The kernels are generic over [`Lane`]: with `f32` they solve one contact,
//! with a vector type they solve one contact per lane. Each kernel gathers the
//! two bodies of the constraint from the body state array, works on those
//! copies and scatters the velocities back, skipping the slots at or above
//! `writable`, which are static, kinematic or dummy bodies. The expressions are
//! the same for every width, so every lane of a bundle produces, bit for bit,
//! what the scalar kernel produces for that contact alone. A lane with fewer
//! points than the bundle runs the extra points on zeroed data; the scalar
//! kernel runs only the points the contact has, so the two can differ only in
//! the sign of a zero.

use crate::solver;
use voxel_math::Vec3;

use crate::contact::{Contact, FrictionImpulses};
use crate::lane::{Lane, MAX_WIDTH};
use crate::solver::{BodyStates, ContactConstraint, PointConstraint, Q4, V3};

/// Velocity, angular velocity and accumulated pose delta of the body in each
/// lane.
#[derive(Clone, Copy, Debug, Default)]
struct BodyRefs<F> {
    /// Linear velocity.
    velocity: V3<F>,
    /// Angular velocity.
    angular_velocity: V3<F>,
    /// Position accumulated over the substeps.
    delta_position: V3<F>,
    /// Rotation accumulated over the substeps.
    delta_rotation: Q4<F>,
}

/// The two bodies touched by a constraint.
#[derive(Clone, Copy, Debug, Default)]
struct BodyPair<F> {
    /// Body a.
    a: BodyRefs<F>,
    /// Body b.
    b: BodyRefs<F>,
}

/// Contact anchors relative to the centres of body a and body b.
#[derive(Clone, Copy, Debug, Default)]
struct AnchorPair<F> {
    /// Anchor relative to body a.
    a: V3<F>,
    /// Anchor relative to body b.
    b: V3<F>,
}

/// Accumulated normal impulse and twist limit that cap the friction of a
/// contact.
#[derive(Clone, Copy, Debug, Default)]
struct FrictionBudget<F> {
    /// Sum of the normal impulses of the points.
    normal_impulse: F,
    /// Sum of the lever arms times the normal impulses of the points.
    twist_limit: F,
}

/// Limits a value to a range as `min(max(x, low), high)` with the lane
/// minimum and maximum.
#[inline(always)]
fn clamp_between<F: Lane>(x: F, low: F, high: F) -> F {
    x.maximum(low).minimum(high)
}

/// Loads the solver state of the body in each lane's slot, transposed to
/// lane-wise form.
#[inline(always)]
fn gather<F: Lane>(states: &BodyStates, slots: &[u32]) -> BodyRefs<F> {
    let mut columns = [[0.0_f32; MAX_WIDTH]; 13];
    for (lane, &slot) in slots.iter().enumerate() {
        let s = states.load(slot);
        let values = [
            s.velocity.x,
            s.velocity.y,
            s.velocity.z,
            s.angular_velocity.x,
            s.angular_velocity.y,
            s.angular_velocity.z,
            s.delta_position.x,
            s.delta_position.y,
            s.delta_position.z,
            s.delta_rotation.x,
            s.delta_rotation.y,
            s.delta_rotation.z,
            s.delta_rotation.w,
        ];
        for (column, value) in columns.iter_mut().zip(values) {
            column[lane] = value;
        }
    }
    let column = |index: usize| F::load(&columns[index]);
    BodyRefs {
        velocity: V3 {
            x: column(0),
            y: column(1),
            z: column(2),
        },
        angular_velocity: V3 {
            x: column(3),
            y: column(4),
            z: column(5),
        },
        delta_position: V3 {
            x: column(6),
            y: column(7),
            z: column(8),
        },
        delta_rotation: Q4 {
            x: column(9),
            y: column(10),
            z: column(11),
            w: column(12),
        },
    }
}

/// Stores the velocities of each lane back to its slot, skipping read-only
/// slots.
#[inline(always)]
fn scatter<F: Lane>(states: &BodyStates, slots: &[u32], body: &BodyRefs<F>) {
    let mut columns = [[0.0_f32; MAX_WIDTH]; 6];
    let sources = [
        body.velocity.x,
        body.velocity.y,
        body.velocity.z,
        body.angular_velocity.x,
        body.angular_velocity.y,
        body.angular_velocity.z,
    ];
    for (column, source) in columns.iter_mut().zip(sources) {
        source.store(column);
    }
    for (lane, &slot) in slots.iter().enumerate() {
        states.store_velocities(
            slot,
            Vec3::new(columns[0][lane], columns[1][lane], columns[2][lane]),
            Vec3::new(columns[3][lane], columns[4][lane], columns[5][lane]),
        );
    }
}

/// Gathers both bodies of a constraint.
#[inline(always)]
fn gather_pair<F: Lane, const N: usize>(
    states: &BodyStates,
    c: &ContactConstraint<F, N>,
) -> BodyPair<F> {
    BodyPair {
        a: gather(states, &c.body_a),
        b: gather(states, &c.body_b),
    }
}

/// Scatters both bodies of a constraint back to the body states.
#[inline(always)]
fn scatter_pair<F: Lane, const N: usize>(
    states: &BodyStates,
    c: &ContactConstraint<F, N>,
    bodies: &BodyPair<F>,
) {
    scatter(states, &c.body_a, &bodies.a);
    scatter(states, &c.body_b, &bodies.b);
}

/// Extracts the two anchors of a constraint point.
#[inline(always)]
fn point_anchors<F: Lane>(p: &PointConstraint<F>) -> AnchorPair<F> {
    AnchorPair {
        a: p.anchor_a,
        b: p.anchor_b,
    }
}

/// Applies an equal and opposite impulse at a contact anchor: `impulse` goes to
/// body b and its negative to body a.
#[inline(always)]
fn apply_impulse<F: Lane, const N: usize>(
    c: &ContactConstraint<F, N>,
    bodies: &mut BodyPair<F>,
    r: &AnchorPair<F>,
    impulse: V3<F>,
) {
    let a = &mut bodies.a;
    let b = &mut bodies.b;
    a.velocity = a.velocity - impulse * c.inverse_mass_a;
    a.angular_velocity = a.angular_velocity - c.inverse_inertia_a.multiply(r.a.cross(impulse));
    b.velocity = b.velocity + impulse * c.inverse_mass_b;
    b.angular_velocity = b.angular_velocity + c.inverse_inertia_b.multiply(r.b.cross(impulse));
}

/// Applies an equal and opposite angular impulse: `impulse` goes to body b and
/// its negative to body a.
#[inline(always)]
fn apply_angular<F: Lane, const N: usize>(
    c: &ContactConstraint<F, N>,
    bodies: &mut BodyPair<F>,
    impulse: V3<F>,
) {
    bodies.a.angular_velocity = bodies.a.angular_velocity - c.inverse_inertia_a.multiply(impulse);
    bodies.b.angular_velocity = bodies.b.angular_velocity + c.inverse_inertia_b.multiply(impulse);
}

/// Measures the relative anchor velocity of body b against body a along a
/// direction.
#[inline(always)]
fn relative_velocity_along<F: Lane>(
    bodies: &BodyPair<F>,
    r: &AnchorPair<F>,
    direction: V3<F>,
) -> F {
    let va = bodies.a.velocity + bodies.a.angular_velocity.cross(r.a);
    let vb = bodies.b.velocity + bodies.b.angular_velocity.cross(r.b);
    (vb - va).dot(direction)
}

/// Applies the impulses accumulated in the previous step to the bodies of a
/// constraint.
#[inline(always)]
pub fn warm_start_constraint<F: Lane, const N: usize>(
    c: &ContactConstraint<F, N>,
    states: &BodyStates,
) {
    let mut bodies = gather_pair(states, c);
    for p in &c.points[..c.point_count as usize] {
        apply_impulse(
            c,
            &mut bodies,
            &point_anchors(p),
            c.normal * p.normal_impulse,
        );
    }
    let tangential = c.tangent1 * c.tangent_impulse_x + c.tangent2 * c.tangent_impulse_y;
    let friction_anchors = AnchorPair {
        a: c.friction_anchor_a,
        b: c.friction_anchor_b,
    };
    apply_impulse(c, &mut bodies, &friction_anchors, tangential);
    apply_angular(
        c,
        &mut bodies,
        c.normal * c.twist_impulse + c.rolling_impulse,
    );
    scatter_pair(states, c, &bodies);
}

/// Solves tangential, twist and rolling friction for one constraint, updating
/// its accumulated friction impulses.
#[inline(always)]
fn solve_friction<F: Lane, const N: usize>(
    c: &mut ContactConstraint<F, N>,
    bodies: &mut BodyPair<F>,
    budget: &FrictionBudget<F>,
) {
    let zero = F::splat(0.0);
    let one = F::splat(1.0);
    let total_normal_impulse = budget.normal_impulse;
    let anchors = AnchorPair {
        a: c.friction_anchor_a,
        b: c.friction_anchor_b,
    };
    let max_friction = c.friction * total_normal_impulse;
    let vt1 = relative_velocity_along(bodies, &anchors, c.tangent1);
    let vt2 = relative_velocity_along(bodies, &anchors, c.tangent2);
    let delta_x = -(c.tangent_mass_xx * vt1 + c.tangent_mass_xy * vt2);
    let delta_y = -(c.tangent_mass_xy * vt1 + c.tangent_mass_yy * vt2);
    let mut total_x = c.tangent_impulse_x + delta_x;
    let mut total_y = c.tangent_impulse_y + delta_y;
    let magnitude = (total_x * total_x + total_y * total_y).square_root();
    let clamped = F::both(magnitude.greater(max_friction), magnitude.greater(zero));
    let scale = F::select(clamped, max_friction / magnitude, one);
    total_x = total_x * scale;
    total_y = total_y * scale;
    let impulse =
        c.tangent1 * (total_x - c.tangent_impulse_x) + c.tangent2 * (total_y - c.tangent_impulse_y);
    c.tangent_impulse_x = total_x;
    c.tangent_impulse_y = total_y;
    apply_impulse(c, bodies, &anchors, impulse);

    let max_twist = c.friction * budget.twist_limit;
    let twist_velocity = (bodies.b.angular_velocity - bodies.a.angular_velocity).dot(c.normal);
    let mut twist = c.twist_impulse - c.twist_mass * twist_velocity;
    twist = clamp_between(twist, -max_twist, max_twist);
    let twist_delta = twist - c.twist_impulse;
    c.twist_impulse = twist;
    apply_angular(c, bodies, c.normal * twist_delta);

    let max_rolling = c.rolling_resistance * total_normal_impulse;
    let relative = bodies.b.angular_velocity - bodies.a.angular_velocity;
    let mut rolling = c.rolling_impulse - c.rolling_mass.multiply(relative);
    let rolling_magnitude = rolling.dot(rolling).square_root();
    let rolling_clamped = F::both(
        rolling_magnitude.greater(max_rolling),
        rolling_magnitude.greater(zero),
    );
    let rolling_scale = F::select(rolling_clamped, max_rolling / rolling_magnitude, one);
    rolling = rolling * rolling_scale;
    let rolling_delta = rolling - c.rolling_impulse;
    c.rolling_impulse = rolling;
    apply_angular(c, bodies, rolling_delta);
}

/// Solves the normal constraint of every point of a constraint, and friction
/// as well when `USE_BIAS` is false. The biased pass (`true`) uses the soft
/// spring bias; the relax pass (`false`) uses no bias for penetrating points
/// and then solves friction.
#[inline(always)]
pub fn solve_constraint<F: Lane, const N: usize, const USE_BIAS: bool>(
    c: &mut ContactConstraint<F, N>,
    states: &BodyStates,
    context: &solver::Context,
) {
    let mut bodies = gather_pair(states, c);
    let a = bodies.a;
    let b = bodies.b;
    let zero = F::splat(0.0);
    let one = F::splat(1.0);
    let inv_h = F::splat(context.inv_h);
    let push_out = F::splat(-context.push_out_speed);
    let dp = b.delta_position - a.delta_position;

    let mut total_normal_impulse = zero;
    let mut total_twist_limit = zero;
    for index in 0..c.point_count as usize {
        let mut p = c.points[index];
        let ds = dp + b.delta_rotation.rotate(p.anchor_b) - a.delta_rotation.rotate(p.anchor_a);
        let s = ds.dot(c.normal) + p.base_separation;
        let separated = s.greater(zero);
        let mut bias = s * inv_h;
        let mut mass_scale = one;
        let mut impulse_scale = zero;
        if USE_BIAS {
            let soft_bias = (c.mass_scale * c.bias_rate * s).maximum(push_out);
            bias = F::select(separated, bias, soft_bias);
            mass_scale = F::select(separated, one, c.mass_scale);
            impulse_scale = F::select(separated, zero, c.impulse_scale);
        } else {
            bias = F::select(separated, bias, zero);
        }
        let vn = relative_velocity_along(&bodies, &point_anchors(&p), c.normal);
        let mut delta_impulse =
            -p.normal_mass * (mass_scale * vn + bias) - impulse_scale * p.normal_impulse;
        let new_impulse = (p.normal_impulse + delta_impulse).maximum(zero);
        delta_impulse = new_impulse - p.normal_impulse;
        p.normal_impulse = new_impulse;
        p.total_normal_impulse = p.total_normal_impulse + new_impulse;
        p.peak_normal_impulse = p.peak_normal_impulse.maximum(new_impulse);
        total_normal_impulse = total_normal_impulse + new_impulse;
        total_twist_limit = total_twist_limit + p.lever_arm * new_impulse;
        c.points[index] = p;
        apply_impulse(c, &mut bodies, &point_anchors(&p), c.normal * delta_impulse);
    }

    if !USE_BIAS {
        let budget = FrictionBudget {
            normal_impulse: total_normal_impulse,
            twist_limit: total_twist_limit,
        };
        solve_friction(c, &mut bodies, &budget);
    }

    scatter_pair(states, c, &bodies);
}

/// Applies restitution to the points that approached faster than the
/// threshold and pushed. Lanes with no restitution are left untouched, and so
/// is a constraint where no lane has any.
#[inline(always)]
pub fn restitution_constraint<F: Lane, const N: usize>(
    c: &mut ContactConstraint<F, N>,
    states: &BodyStates,
    context: &solver::Context,
) {
    let zero = F::splat(0.0);
    let threshold = F::splat(-context.restitution_threshold);
    let bouncy = c.restitution.greater(zero);
    if !F::any(bouncy) {
        return;
    }
    let mut bodies = gather_pair(states, c);
    for index in 0..c.point_count as usize {
        let mut p = c.points[index];
        let active = F::both(
            F::both(bouncy, p.relative_velocity.less_equal(threshold)),
            p.total_normal_impulse.not_equal(zero),
        );
        let vn = relative_velocity_along(&bodies, &point_anchors(&p), c.normal);
        let mut impulse = -p.normal_mass * (vn + c.restitution * p.relative_velocity);
        let new_impulse = (p.normal_impulse + impulse).maximum(zero);
        impulse = F::select(active, new_impulse - p.normal_impulse, zero);
        p.normal_impulse = F::select(active, new_impulse, p.normal_impulse);
        p.total_normal_impulse = p.total_normal_impulse + F::select(active, new_impulse, zero);
        p.peak_normal_impulse = F::select(
            active,
            p.peak_normal_impulse.maximum(new_impulse),
            p.peak_normal_impulse,
        );
        c.points[index] = p;
        apply_impulse(c, &mut bodies, &point_anchors(&p), c.normal * impulse);
    }
    scatter_pair(states, c, &bodies);
}

/// Writes the solved impulses of one lane of a constraint back to its contact.
pub fn store_constraint<F: Lane, const N: usize>(
    c: &ContactConstraint<F, N>,
    lane: usize,
    contact: &mut Contact,
) {
    let manifold = &mut contact.manifold;
    for index in 0..manifold.point_count as usize {
        let point = &mut manifold.points[index];
        let solved = &c.points[index];
        point.normal_impulse = solved.normal_impulse.lane(lane);
        point.total_normal_impulse = solved.total_normal_impulse.lane(lane);
        point.peak_normal_impulse = solved.peak_normal_impulse.lane(lane);
    }
    contact.friction_impulses = FrictionImpulses {
        tangent: [
            c.tangent_impulse_x.lane(lane),
            c.tangent_impulse_y.lane(lane),
        ],
        twist: c.twist_impulse.lane(lane),
        rolling: Vec3::new(
            c.rolling_impulse.x.lane(lane),
            c.rolling_impulse.y.lane(lane),
            c.rolling_impulse.z.lane(lane),
        ),
    };
}
