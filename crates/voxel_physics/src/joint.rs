//! Joints: constraints that hold two bodies together at a point, about an
//! axis or altogether.
//!
//! A joint joins a rigid body to another rigid body or to a static or
//! kinematic one. Each body carries a [`Frame`] of the joint in its own
//! space, relative to its origin, and the joint pulls the two frames
//! together: a [`Hinge`] keeps their origins and their z axes together and
//! leaves the turn about that axis free, limited, driven by a motor or held
//! by a spring; a [`Weld`] keeps the frames together altogether, rigidly or
//! as a spring.
//!
//! Joints are solved with the contacts, in the same substeps, as soft
//! constraints after Box3D: prepared once a step, warm started, solved with
//! a bias that removes the error, and solved again without it after the
//! positions are integrated. They run in the order of their slots on one
//! thread, so the result does not depend on the thread count.
//!
//! The world keeps the joints: [`crate::World::create_joint`] and its
//! neighbours. A joint dies with either of its bodies.

mod solve;

use voxel_math::{Basis, Quat, Vec3};
use voxel_slot::tagged;

use crate::body::{RigidHandle, StaticHandle};

pub use solve::Sim;
pub(crate) use solve::{Pose, solve, warm_start};

/// Marker type that distinguishes joint handles from other handles.
#[derive(Debug)]
pub enum Tag {}

/// Generational handle of a joint in a world.
pub type Handle = tagged::Handle<Tag>;

/// Stiffness of the constraints of a joint that are not springs, in hertz,
/// before it is lowered to a quarter of the substep rate.
pub const CONSTRAINT_HERTZ: f32 = 60.0;

/// Damping ratio of the constraints of a joint that are not springs.
pub const CONSTRAINT_DAMPING_RATIO: f32 = 2.0;

/// The largest angle a limit of a hinge may be set to either way, in
/// radians: a little short of half a turn, where the angle wraps.
pub const LIMIT_REACH: f32 = 0.99 * std::f32::consts::PI;

/// One of the two bodies of a joint.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Body {
    /// A rigid body.
    Rigid(RigidHandle),
    /// A static or kinematic body.
    Static(StaticHandle),
}

/// Where a joint sits on a body and how it is turned there, in the space of
/// the body and relative to its origin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    /// The origin of the joint.
    pub position: Vec3,
    /// The orientation of the joint. A hinge turns about its z axis.
    pub rotation: Quat,
}

impl Default for Frame {
    /// The frame of the body itself.
    fn default() -> Self {
        Self {
            position: Vec3::ZERO,
            rotation: Quat::IDENTITY,
        }
    }
}

impl Frame {
    /// A frame at a point whose z axis runs along `axis`, which need not be
    /// of unit length. The other two axes are picked across it.
    pub fn along(position: Vec3, axis: Vec3) -> Self {
        let z = axis.normalize();
        let aside = if z.x.abs() < 0.57 {
            Vec3::new(1.0, 0.0, 0.0)
        } else {
            Vec3::new(0.0, 1.0, 0.0)
        };
        let x = aside.cross(z).normalize();
        let y = z.cross(x);
        Self {
            position,
            rotation: Quat::from_basis(Basis::new(x, y, z)),
        }
    }

    /// This frame of the world as a body at `origin` turned by `rotation`
    /// sees it.
    pub fn seen_from(&self, origin: Vec3, rotation: Quat) -> Self {
        let back = rotation.conjugate();
        Self {
            position: back.rotate(self.position - origin),
            rotation: back * self.rotation,
        }
    }
}

/// A motor that drives a hinge towards a speed with no more than a torque.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Motor {
    /// The speed the second body is driven to turn at about the axis,
    /// relative to the first, in radians a second.
    pub speed: f32,
    /// The most torque the motor applies, in newton metres.
    pub max_torque: f32,
}

/// A spring that pulls a hinge towards an angle.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spring {
    /// The angle the spring rests at, in radians.
    pub target: f32,
    /// The stiffness as a frequency in hertz.
    pub hertz: f32,
    /// The damping ratio; one is critical.
    pub damping_ratio: f32,
    /// The most torque the spring applies, in newton metres.
    pub max_torque: f32,
}

/// A joint that leaves the turn about one axis free: a door hinge, an axle,
/// a wheel. The axis is the z axis of the frames, and the angle is that of
/// the second frame about it relative to the first.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Hinge {
    /// The lowest and the highest angle the hinge may take, in radians,
    /// each within [`LIMIT_REACH`]; none for a hinge that turns freely.
    pub limit: Option<(f32, f32)>,
    /// The motor, when the hinge is driven.
    pub motor: Option<Motor>,
    /// The spring, when the hinge is sprung.
    pub spring: Option<Spring>,
}

/// A joint that leaves nothing free. With a frequency of zero a part of it
/// is as stiff as the solver makes it; otherwise it gives like a spring.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Weld {
    /// The stiffness that keeps the origins together, in hertz, or zero.
    pub linear_hertz: f32,
    /// The damping ratio of that spring.
    pub linear_damping_ratio: f32,
    /// The stiffness that keeps the orientations together, in hertz, or
    /// zero.
    pub angular_hertz: f32,
    /// The damping ratio of that spring.
    pub angular_damping_ratio: f32,
}

/// What a joint leaves free and how.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// A turn about one axis.
    Hinge(Hinge),
    /// Nothing.
    Weld(Weld),
}

/// Everything that describes a joint.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Definition {
    /// The first body, which has to be a rigid body.
    pub body_a: Body,
    /// The second body.
    pub body_b: Body,
    /// The frame of the joint on the first body.
    pub frame_a: Frame,
    /// The frame of the joint on the second body.
    pub frame_b: Frame,
    /// What the joint leaves free.
    pub kind: Kind,
    /// Whether the two bodies still collide with each other.
    pub collide: bool,
}

/// Why a joint could not be made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// A body of the joint does not exist.
    StaleBody,
    /// The first body is not a rigid body.
    FirstNotRigid,
    /// Both bodies are the same body.
    SameBody,
    /// A number of the definition is not finite.
    NotFinite,
}

impl std::fmt::Display for Error {
    /// Writes what is wrong with the definition.
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::StaleBody => "a body of the joint does not exist",
            Self::FirstNotRigid => "the first body of a joint has to be a rigid body",
            Self::SameBody => "a joint needs two different bodies",
            Self::NotFinite => "a number of the joint is not finite",
        })
    }
}

impl std::error::Error for Error {}

/// The impulses a joint applied in the last substep, kept to start the next
/// solve from.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Impulses {
    /// The impulse that keeps the origins together.
    pub linear: Vec3,
    /// The impulse that keeps the orientations together, for a weld.
    pub angular: Vec3,
    /// The two impulses that keep the axes of a hinge together.
    pub perpendicular: [f32; 2],
    /// The impulse of the motor of a hinge.
    pub motor: f32,
    /// The impulse of the spring of a hinge.
    pub spring: f32,
    /// The impulse of the lower limit of a hinge.
    pub lower: f32,
    /// The impulse of the upper limit of a hinge.
    pub upper: f32,
}

/// A joint as the world keeps it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Record {
    /// What describes the joint.
    pub definition: Definition,
    /// The impulses of the last substep it was solved in.
    pub impulses: Impulses,
    /// The impulse about its axes it had applied when it was last solved,
    /// in the world.
    pub turning: Vec3,
}

impl Record {
    /// A record of a joint that has applied nothing yet.
    pub fn new(definition: Definition) -> Self {
        Self {
            definition,
            impulses: Impulses::default(),
            turning: Vec3::ZERO,
        }
    }
}

/// Whether every number of a frame is finite.
fn frame_finite(frame: &Frame) -> bool {
    let Frame { position, rotation } = frame;
    [position.x, position.y, position.z]
        .into_iter()
        .chain(rotation.to_array())
        .all(f32::is_finite)
}

/// Whether every number of a kind is finite and none that has to be is
/// negative.
fn kind_valid(kind: &Kind) -> bool {
    let sound = |value: f32| value.is_finite() && value >= 0.0;
    match kind {
        Kind::Hinge(hinge) => {
            hinge
                .limit
                .is_none_or(|(low, high)| low.is_finite() && high.is_finite())
                && hinge
                    .motor
                    .is_none_or(|motor| motor.speed.is_finite() && sound(motor.max_torque))
                && hinge.spring.is_none_or(|spring| {
                    spring.target.is_finite()
                        && sound(spring.hertz)
                        && sound(spring.damping_ratio)
                        && sound(spring.max_torque)
                })
        }
        Kind::Weld(weld) => {
            sound(weld.linear_hertz)
                && sound(weld.linear_damping_ratio)
                && sound(weld.angular_hertz)
                && sound(weld.angular_damping_ratio)
        }
    }
}

/// Checks the numbers of a kind and brings the limits of a hinge into
/// order and within [`LIMIT_REACH`].
///
/// # Errors
///
/// [`Error::NotFinite`] when a number is not finite or is negative where it
/// may not be.
pub(crate) fn checked_kind(kind: Kind) -> Result<Kind, Error> {
    if !kind_valid(&kind) {
        return Err(Error::NotFinite);
    }
    Ok(match kind {
        Kind::Hinge(mut hinge) => {
            hinge.limit = hinge.limit.map(|(first, second)| {
                let low = voxel_math::select_min(first, second);
                let high = voxel_math::select_max(first, second);
                (
                    voxel_math::select_clamp(low, -LIMIT_REACH, LIMIT_REACH),
                    voxel_math::select_clamp(high, -LIMIT_REACH, LIMIT_REACH),
                )
            });
            Kind::Hinge(hinge)
        }
        weld @ Kind::Weld(_) => weld,
    })
}

/// Checks the numbers of a definition, as [`checked_kind`] does those of
/// its kind, and makes the rotations of its frames of unit length.
///
/// # Errors
///
/// [`Error::NotFinite`] when a number is not finite.
pub(crate) fn checked(definition: &Definition) -> Result<Definition, Error> {
    if !frame_finite(&definition.frame_a) || !frame_finite(&definition.frame_b) {
        return Err(Error::NotFinite);
    }
    let mut checked = *definition;
    checked.kind = checked_kind(definition.kind)?;
    checked.frame_a.rotation = definition.frame_a.rotation.normalized();
    checked.frame_b.rotation = definition.frame_b.rotation.normalized();
    Ok(checked)
}

/// The angle of a rotation about the z axis, in radians between minus and
/// plus half a turn.
pub(crate) fn twist_angle(rotation: Quat) -> f32 {
    let half = if rotation.w < 0.0 {
        (-rotation.z).atan2(-rotation.w)
    } else {
        rotation.z.atan2(rotation.w)
    };
    half * 2.0
}

/// The rotation of the second frame as the first sees it, on the side of
/// the two that keeps its angle within half a turn.
pub(crate) fn relative_rotation(first: Quat, second: Quat) -> Quat {
    let near = if first.dot(second) < 0.0 {
        second.negated()
    } else {
        second
    };
    first.conjugate() * near
}
