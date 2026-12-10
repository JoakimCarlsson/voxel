//! The joints as the solver sees them: what one substep needs of a joint,
//! and the kernels that warm start and solve it.
//!
//! The mathematics is that of the revolute and weld joints of Box3D. A
//! joint is prepared once a step from the poses of its bodies; the kernels
//! then read the velocities of the bodies and what they have moved by since
//! the step began, and write velocities. A body that is not simulated as a
//! rigid body has no inverse mass, and what is written to it is dropped.

use voxel_math::{Basis, Quat, Vec3, select_clamp, select_max};

use crate::contact::{Softness, SoftnessParams, make_softness};
use crate::joint::{
    CONSTRAINT_DAMPING_RATIO, CONSTRAINT_HERTZ, Hinge, Impulses, Kind, Record, Weld,
    relative_rotation, twist_angle,
};
use crate::solver::{BodyState, BodyStates, NULL_INDEX};

/// The largest part of the substep rate the stiffness of a joint is allowed,
/// which keeps a joint from ringing.
const MAX_HERTZ_FRACTION: f32 = 0.25;

/// The determinant below which the sum of two inverse inertias counts as
/// none: neither body can turn.
const NO_ROTATION: f32 = 1000.0 * f32::MIN_POSITIVE;

/// A body of a joint as the step finds it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Pose {
    /// The centre of mass in the world, or the origin of a static body.
    pub center: Vec3,
    /// The orientation.
    pub rotation: Quat,
    /// The centre of mass in the space of the body.
    pub local_center: Vec3,
    /// The reciprocal of the mass; zero for a static body.
    pub inverse_mass: f32,
    /// The inverse inertia in the world; zero for a static body.
    pub inverse_inertia: Basis,
}

/// What of a hinge is worked out when it is prepared.
#[derive(Clone, Copy, Debug, PartialEq)]
struct HingeSim {
    /// The hinge.
    hinge: Hinge,
    /// The axis in the world.
    axis: Vec3,
    /// The effective mass about the axis.
    axial_mass: f32,
    /// The two axes the perpendicular impulses act about.
    perpendicular: [Vec3; 2],
    /// The softness of the spring.
    spring: Softness,
}

/// What of a weld is worked out when it is prepared.
#[derive(Clone, Copy, Debug, PartialEq)]
struct WeldSim {
    /// The effective mass of the orientation.
    angular_mass: Basis,
    /// The softness that keeps the origins together.
    linear: Softness,
    /// Whether that softness is a spring of the weld and so also applies
    /// when the joint is relaxed.
    linear_sprung: bool,
    /// The softness that keeps the orientations together.
    angular: Softness,
    /// Whether that softness is a spring of the weld.
    angular_sprung: bool,
}

/// What a joint is to the solver.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Part {
    /// A hinge.
    Hinge(HingeSim),
    /// A weld.
    Weld(WeldSim),
}

/// A joint prepared for the substeps of one step: what the solver is
/// handed of it. The world makes these and reads them back.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sim {
    /// The joint in the world.
    pub(crate) joint: crate::joint::Handle,
    /// The index of the first body among the active bodies.
    pub(crate) active_a: u32,
    /// The index of the second body among the active bodies, or the slot
    /// of the static body.
    pub(crate) source_b: u32,
    /// Whether the second body is a static body.
    pub(crate) b_static: bool,
    /// The solver slot of the first body.
    pub(crate) body_a: u32,
    /// The solver slot of the second body.
    pub(crate) body_b: u32,
    /// The reciprocal of the mass of the first body.
    inverse_mass_a: f32,
    /// The reciprocal of the mass of the second body.
    inverse_mass_b: f32,
    /// The inverse inertia of the first body in the world.
    inverse_inertia_a: Basis,
    /// The inverse inertia of the second body in the world.
    inverse_inertia_b: Basis,
    /// Whether neither body can turn.
    fixed_rotation: bool,
    /// The orientation of the frame on the first body in the world.
    rotation_a: Quat,
    /// The origin of that frame from the centre of mass of the body.
    arm_a: Vec3,
    /// The orientation of the frame on the second body in the world.
    rotation_b: Quat,
    /// The origin of that frame from the centre of mass of the body.
    arm_b: Vec3,
    /// From the centre of mass of the first body to that of the second.
    delta_center: Vec3,
    /// The softness of what is not a spring.
    softness: Softness,
    /// The kind of joint and what was worked out for it.
    part: Part,
    /// The impulses applied so far.
    pub(crate) impulses: Impulses,
}

/// The mass of a constraint along an axis whose stiffness is `k`.
fn inverse_or_zero(k: f32) -> f32 {
    if k > 0.0 { 1.0 / k } else { 0.0 }
}

/// The two axes about which the axes of a hinge are kept together: half of
/// the x and y axes of the first frame turned as the relative rotation
/// asks.
fn perpendicular_axes(rotation_a: Quat, relative: Quat) -> [Vec3; 2] {
    let vector = Vec3::new(relative.x, relative.y, relative.z);
    [Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0)]
        .map(|axis| rotation_a.rotate(axis * relative.w + vector.cross(axis)) * 0.5)
}

/// Solves the three by three system of a point held between two bodies for
/// the impulse that answers `wanted`, or nothing when the system has no
/// answer.
fn solve_point(sim: &Sim, arm_a: Vec3, arm_b: Vec3, wanted: Vec3) -> Vec3 {
    let (ia, ib) = (sim.inverse_inertia_a, sim.inverse_inertia_b);
    let (ra, rb) = (arm_a, arm_b);
    let axy = ra.z * ia.y.y - ra.y * ia.z.y;
    let axz = ra.z * ia.y.z - ra.y * ia.z.z;
    let ay = ia.z * ra.x - ia.x * ra.z;
    let az = ia.x * ra.y - ia.y * ra.x;
    let bxy = rb.z * ib.y.y - rb.y * ib.z.y;
    let bxz = rb.z * ib.y.z - rb.y * ib.z.z;
    let by = ib.z * rb.x - ib.x * rb.z;
    let bz = ib.x * rb.y - ib.y * rb.x;
    let m = sim.inverse_mass_a + sim.inverse_mass_b;
    let kxx = (axy * ra.z - axz * ra.y) + (bxy * rb.z - bxz * rb.y) + m;
    let kyy = (ay.z * ra.x - ay.x * ra.z) + (by.z * rb.x - by.x * rb.z) + m;
    let kzz = (az.x * ra.y - az.y * ra.x) + (bz.x * rb.y - bz.y * rb.x) + m;
    let kxy = (ay.y * ra.z - ay.z * ra.y) + (by.y * rb.z - by.z * rb.y);
    let kxz = (az.y * ra.z - az.z * ra.y) + (bz.y * rb.z - bz.z * rb.y);
    let kyz = (az.z * ra.x - az.x * ra.z) + (bz.z * rb.x - bz.x * rb.z);
    let cxx = kyy * kzz - kyz * kyz;
    let cyy = kxx * kzz - kxz * kxz;
    let czz = kxx * kyy - kxy * kxy;
    let cxy = kxz * kyz - kxy * kzz;
    let cxz = kxy * kyz - kyy * kxz;
    let cyz = kxy * kxz - kxx * kyz;
    let determinant = kxx * cxx + kxy * cxy + kxz * cxz;
    if determinant.abs() <= NO_ROTATION {
        return Vec3::ZERO;
    }
    let scale = 1.0 / determinant;
    Vec3::new(
        scale * (cxx * wanted.x + cxy * wanted.y + cxz * wanted.z),
        scale * (cxy * wanted.x + cyy * wanted.y + cyz * wanted.z),
        scale * (cxz * wanted.x + cyz * wanted.y + czz * wanted.z),
    )
}

/// The rotation that takes a rotation to the identity, as a vector, for a
/// rotation that is close to it.
fn rotation_to_identity(rotation: Quat) -> Vec3 {
    let near = if rotation.w < 0.0 {
        rotation.negated()
    } else {
        rotation
    };
    let difference = Quat::new(-near.x, -near.y, -near.z, 1.0 - near.w);
    let product = difference * near.conjugate();
    Vec3::new(product.x, product.y, product.z) * 2.0
}

impl Sim {
    /// Prepares a joint for a step from the poses of its bodies and the
    /// length of a substep.
    pub(crate) fn new(
        joint: crate::joint::Handle,
        record: &Record,
        a: &Pose,
        b: &Pose,
        h: f32,
    ) -> Self {
        let definition = &record.definition;
        let inverse_sum = a.inverse_inertia + b.inverse_inertia;
        let fixed_rotation = inverse_sum.determinant() < NO_ROTATION;
        let rotation_a = a.rotation * definition.frame_a.rotation;
        let rotation_b = b.rotation * definition.frame_b.rotation;
        let softness = make_softness(&SoftnessParams {
            hertz: voxel_math::select_min(CONSTRAINT_HERTZ, MAX_HERTZ_FRACTION / h),
            damping_ratio: CONSTRAINT_DAMPING_RATIO,
            h,
        });
        let mut impulses = record.impulses;
        let part = match definition.kind {
            Kind::Hinge(hinge) => {
                let axis = rotation_a.rotate(Vec3::new(0.0, 0.0, 1.0));
                let relative = relative_rotation(rotation_a, rotation_b);
                let spring = hinge.spring.unwrap_or_default();
                if hinge.limit.is_none() {
                    impulses.lower = 0.0;
                    impulses.upper = 0.0;
                }
                if hinge.motor.is_none() {
                    impulses.motor = 0.0;
                }
                if hinge.spring.is_none() {
                    impulses.spring = 0.0;
                }
                Part::Hinge(HingeSim {
                    hinge,
                    axis,
                    axial_mass: inverse_or_zero(axis.dot(inverse_sum * axis)),
                    perpendicular: perpendicular_axes(rotation_a, relative),
                    spring: make_softness(&SoftnessParams {
                        hertz: spring.hertz,
                        damping_ratio: spring.damping_ratio,
                        h,
                    }),
                })
            }
            Kind::Weld(weld) => Part::Weld(Self::weld_part(&weld, &inverse_sum, softness, h)),
        };
        if fixed_rotation {
            impulses = Impulses {
                linear: impulses.linear,
                ..Impulses::default()
            };
        }
        Self {
            joint,
            active_a: NULL_INDEX,
            source_b: NULL_INDEX,
            b_static: false,
            body_a: NULL_INDEX,
            body_b: NULL_INDEX,
            inverse_mass_a: a.inverse_mass,
            inverse_mass_b: b.inverse_mass,
            inverse_inertia_a: a.inverse_inertia,
            inverse_inertia_b: b.inverse_inertia,
            fixed_rotation,
            rotation_a,
            arm_a: a
                .rotation
                .rotate(definition.frame_a.position - a.local_center),
            rotation_b,
            arm_b: b
                .rotation
                .rotate(definition.frame_b.position - b.local_center),
            delta_center: b.center - a.center,
            softness,
            part,
            impulses,
        }
    }

    /// Works out what a weld needs for a step.
    fn weld_part(weld: &Weld, inverse_sum: &Basis, softness: Softness, h: f32) -> WeldSim {
        let spring = |hertz: f32, damping_ratio: f32| {
            if hertz > 0.0 {
                make_softness(&SoftnessParams {
                    hertz,
                    damping_ratio,
                    h,
                })
            } else {
                softness
            }
        };
        WeldSim {
            angular_mass: inverse_sum.inverse(),
            linear: spring(weld.linear_hertz, weld.linear_damping_ratio),
            linear_sprung: weld.linear_hertz > 0.0,
            angular: spring(weld.angular_hertz, weld.angular_damping_ratio),
            angular_sprung: weld.angular_hertz > 0.0,
        }
    }

    /// The impulse about the axes of the joint that it has applied so far.
    pub(crate) fn angular_impulse(&self) -> Vec3 {
        match &self.part {
            Part::Hinge(hinge) => {
                let held = &self.impulses;
                let axial = held.spring + held.motor + held.lower - held.upper;
                hinge.perpendicular[0] * held.perpendicular[0]
                    + hinge.perpendicular[1] * held.perpendicular[1]
                    + hinge.axis * axial
            }
            Part::Weld(_) => self.impulses.angular,
        }
    }

    /// Applies an impulse at the origins of the frames and one about them
    /// to the velocities of the two bodies: taken from the first and given
    /// to the second.
    fn apply(&self, pair: &mut Pair, arms: (Vec3, Vec3), linear: Vec3, angular: Vec3) {
        pair.a.velocity -= linear * self.inverse_mass_a;
        pair.a.angular_velocity -= self.inverse_inertia_a * (arms.0.cross(linear) + angular);
        pair.b.velocity += linear * self.inverse_mass_b;
        pair.b.angular_velocity += self.inverse_inertia_b * (arms.1.cross(linear) + angular);
    }

    /// The origins of the frames from the centres of mass of the bodies, as
    /// the bodies are turned now.
    fn arms(&self, pair: &Pair) -> (Vec3, Vec3) {
        (
            pair.a.delta_rotation.rotate(self.arm_a),
            pair.b.delta_rotation.rotate(self.arm_b),
        )
    }

    /// Keeps the origins of the frames together.
    fn solve_point(&mut self, pair: &mut Pair, bias: Option<Softness>) {
        let arms = self.arms(pair);
        let closing = pair.b.velocity + pair.b.angular_velocity.cross(arms.1)
            - pair.a.velocity
            - pair.a.angular_velocity.cross(arms.0);
        let (push, mass_scale, impulse_scale) = match bias {
            Some(soft) => {
                let apart = (pair.b.delta_position - pair.a.delta_position)
                    + (arms.1 - arms.0)
                    + self.delta_center;
                (apart * soft.bias_rate, soft.mass_scale, soft.impulse_scale)
            }
            None => (Vec3::ZERO, 1.0, 0.0),
        };
        let answer = solve_point(self, arms.0, arms.1, closing + push);
        let impulse = answer * -mass_scale - self.impulses.linear * impulse_scale;
        self.impulses.linear += impulse;
        self.apply(pair, arms, impulse, Vec3::ZERO);
    }

    /// Solves the spring, the motor and the limits of a hinge about its
    /// axis.
    fn solve_axis(&mut self, pair: &mut Pair, hinge: &HingeSim, relative: Quat, step: &Step) {
        let HingeSim {
            hinge: parts,
            axis,
            axial_mass,
            ..
        } = *hinge;
        let ga = self.inverse_inertia_a * axis;
        let gb = self.inverse_inertia_b * axis;
        let k = axis.dot(ga + gb);
        let mut closing = (pair.b.angular_velocity - pair.a.angular_velocity).dot(axis);
        let mut total = 0.0;
        if let Some(spring) = parts.spring.filter(|spring| spring.hertz > 0.0) {
            let error = unwind(twist_angle(relative) - spring.target);
            let most = step.h * spring.max_torque;
            let old = self.impulses.spring;
            let delta =
                -hinge.spring.mass_scale * axial_mass * (closing + hinge.spring.bias_rate * error)
                    - hinge.spring.impulse_scale * old;
            let new = select_clamp(old + delta, -most, most);
            self.impulses.spring = new;
            closing += k * (new - old);
            total += new - old;
        }
        if let Some(motor) = parts.motor {
            let most = motor.max_torque * step.h;
            let old = self.impulses.motor;
            let delta = select_clamp(
                -axial_mass * (closing - motor.speed),
                -most - old,
                most - old,
            );
            self.impulses.motor = old + delta;
            closing += k * delta;
            total += delta;
        }
        if let Some((low, high)) = parts.limit {
            let angle = twist_angle(relative);
            let old = self.impulses.lower;
            let delta = self.limit_delta(axial_mass, angle - low, closing, old, step);
            self.impulses.lower = old + delta;
            closing += k * delta;
            total += delta;
            let old = self.impulses.upper;
            let delta = self.limit_delta(axial_mass, high - angle, -closing, old, step);
            self.impulses.upper = old + delta;
            total -= delta;
        }
        pair.a.angular_velocity -= ga * total;
        pair.b.angular_velocity += gb * total;
    }

    /// The change of the impulse of a limit that is `room` radians from
    /// being reached, against a closing speed: a limit with room left only
    /// stops what would pass it within the substep, one that is passed is
    /// pushed back softly when `step` solves with a bias, and a limit never
    /// pulls.
    fn limit_delta(&self, axial_mass: f32, room: f32, closing: f32, old: f32, step: &Step) -> f32 {
        let (bias, mass_scale, impulse_scale) = if room > 0.0 {
            (room * step.inv_h, 1.0, 0.0)
        } else if step.use_bias {
            (
                self.softness.bias_rate * room,
                self.softness.mass_scale,
                self.softness.impulse_scale,
            )
        } else {
            (0.0, 1.0, 0.0)
        };
        select_max(
            -mass_scale * axial_mass * (closing + bias) - impulse_scale * old,
            -old,
        )
    }
}

/// An angle brought back within half a turn either way.
fn unwind(angle: f32) -> f32 {
    use std::f32::consts::PI;
    if angle < -PI {
        angle + 2.0 * PI
    } else if angle > PI {
        angle - 2.0 * PI
    } else {
        angle
    }
}

/// The states of the two bodies of a joint.
struct Pair {
    /// The first body.
    a: BodyState,
    /// The second body.
    b: BodyState,
}

/// What a kernel needs of the substep.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Step {
    /// The length of a substep.
    pub h: f32,
    /// Its reciprocal.
    pub inv_h: f32,
    /// Whether the error of the joint is removed as well as its speed.
    pub use_bias: bool,
}

/// Applies the impulses a joint kept from the substep before to the
/// velocities of its bodies.
pub(crate) fn warm_start(sim: &Sim, states: &BodyStates) {
    let mut pair = Pair {
        a: states.load(sim.body_a),
        b: states.load(sim.body_b),
    };
    let arms = sim.arms(&pair);
    sim.apply(&mut pair, arms, sim.impulses.linear, sim.angular_impulse());
    states.store_velocities(sim.body_a, pair.a.velocity, pair.a.angular_velocity);
    states.store_velocities(sim.body_b, pair.b.velocity, pair.b.angular_velocity);
}

/// Solves a joint once: its axis or its orientation first, then the point
/// its frames share.
pub(crate) fn solve(sim: &mut Sim, states: &BodyStates, h: f32, use_bias: bool) {
    let mut pair = Pair {
        a: states.load(sim.body_a),
        b: states.load(sim.body_b),
    };
    let turned_a = pair.a.delta_rotation * sim.rotation_a;
    let turned_b = pair.b.delta_rotation * sim.rotation_b;
    let relative = relative_rotation(turned_a, turned_b);
    let mut part = sim.part;
    match &mut part {
        Part::Hinge(hinge) => {
            if !sim.fixed_rotation {
                let step = Step {
                    h,
                    inv_h: 1.0 / h,
                    use_bias,
                };
                sim.solve_axis(&mut pair, hinge, relative, &step);
                sim.solve_hinge_axes(&mut pair, hinge, (turned_a, relative), use_bias);
            }
            sim.solve_point(&mut pair, use_bias.then_some(sim.softness));
        }
        Part::Weld(weld) => {
            if !sim.fixed_rotation {
                sim.solve_orientation(&mut pair, weld, (turned_a, relative), use_bias);
            }
            let soft = (use_bias || weld.linear_sprung).then_some(weld.linear);
            sim.solve_point(&mut pair, soft);
        }
    }
    sim.part = part;
    states.store_velocities(sim.body_a, pair.a.velocity, pair.a.angular_velocity);
    states.store_velocities(sim.body_b, pair.b.velocity, pair.b.angular_velocity);
}

impl Sim {
    /// Keeps the axes of the two frames of a hinge together: the two parts
    /// of the relative rotation across the axis are brought to nothing, as
    /// one system of two unknowns.
    fn solve_hinge_axes(
        &mut self,
        pair: &mut Pair,
        hinge: &mut HingeSim,
        (turned_a, relative): (Quat, Quat),
        use_bias: bool,
    ) {
        let (bias, mass_scale, impulse_scale) = if use_bias {
            (
                [
                    self.softness.bias_rate * relative.x,
                    self.softness.bias_rate * relative.y,
                ],
                self.softness.mass_scale,
                self.softness.impulse_scale,
            )
        } else {
            ([0.0, 0.0], 1.0, 0.0)
        };
        let [px, py] = perpendicular_axes(turned_a, relative);
        hinge.perpendicular = [px, py];
        let inverse_sum = self.inverse_inertia_a + self.inverse_inertia_b;
        let kxx = px.dot(inverse_sum * px);
        let kyy = py.dot(inverse_sum * py);
        let kxy = px.dot(inverse_sum * py);
        let turning = pair.b.angular_velocity - pair.a.angular_velocity;
        let wanted = [turning.dot(px) + bias[0], turning.dot(py) + bias[1]];
        let determinant = kxx * kyy - kxy * kxy;
        let scale = if determinant != 0.0 {
            1.0 / determinant
        } else {
            0.0
        };
        let answer = [
            scale * (kyy * wanted[0] - kxy * wanted[1]),
            scale * (kxx * wanted[1] - kxy * wanted[0]),
        ];
        let old = self.impulses.perpendicular;
        let delta = [
            -mass_scale * answer[0] - impulse_scale * old[0],
            -mass_scale * answer[1] - impulse_scale * old[1],
        ];
        self.impulses.perpendicular = [old[0] + delta[0], old[1] + delta[1]];
        let impulse = px * delta[0] + py * delta[1];
        pair.a.angular_velocity -= self.inverse_inertia_a * impulse;
        pair.b.angular_velocity += self.inverse_inertia_b * impulse;
    }

    /// Keeps the orientations of the two frames of a weld together.
    fn solve_orientation(
        &mut self,
        pair: &mut Pair,
        weld: &WeldSim,
        (turned_a, relative): (Quat, Quat),
        use_bias: bool,
    ) {
        let (bias, mass_scale, impulse_scale) = if use_bias || weld.angular_sprung {
            let error = turned_a.rotate(rotation_to_identity(relative)) * -1.0;
            (
                error * weld.angular.bias_rate,
                weld.angular.mass_scale,
                weld.angular.impulse_scale,
            )
        } else {
            (Vec3::ZERO, 1.0, 0.0)
        };
        let turning = pair.b.angular_velocity - pair.a.angular_velocity;
        let impulse = (weld.angular_mass * (turning + bias)) * -mass_scale
            - self.impulses.angular * impulse_scale;
        self.impulses.angular += impulse;
        pair.a.angular_velocity -= self.inverse_inertia_a * impulse;
        pair.b.angular_velocity += self.inverse_inertia_b * impulse;
    }
}
