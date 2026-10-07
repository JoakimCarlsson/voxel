//! Contacts: the persistent record of a pair of shapes, its manifold, cached
//! friction state, constraint graph slot and island links.

use crate::shape;
use std::f32::consts::PI;

use voxel_math::{Quat, Transform, Vec3};

use crate::collision::{Manifold, NULL_PROXY, ProxyId};

/// Smallest weight a manifold point takes when the friction anchor is
/// averaged.
pub const MIN_FRICTION_WEIGHT: f32 = 1e-10;

/// Most steps a manifold may be recycled in a row.
pub const MAX_RECYCLED_STEPS: u32 = 32;

/// Link value meaning that a contact index, list slot, set or island is not
/// set.
pub const NULL_LINK: u32 = 0xFFFF_FFFF;

/// Set id of the awake solver set.
pub const AWAKE_SET: u32 = 0;

/// Set id of the disabled contact list, for contacts with no awake body.
pub const DISABLED_SET: u32 = 0xFFFF_FFFE;

/// Accumulated tangent, twist and rolling friction impulses carried between
/// steps.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FrictionImpulses {
    /// Impulse along the two friction tangents.
    pub tangent: [f32; 2],
    /// Impulse about the contact normal.
    pub twist: f32,
    /// Rolling resistance impulse.
    pub rolling: Vec3,
}

/// Soft constraint coefficients.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Softness {
    /// Rate at which penetration is turned into velocity.
    pub bias_rate: f32,
    /// Scale applied to the effective mass.
    pub mass_scale: f32,
    /// Scale applied to the accumulated impulse.
    pub impulse_scale: f32,
}

impl Default for Softness {
    /// Returns a rigid constraint: zero bias rate and impulse scale, and a
    /// mass scale of one.
    fn default() -> Self {
        Self {
            bias_rate: 0.0,
            mass_scale: 1.0,
            impulse_scale: 0.0,
        }
    }
}

/// Inputs to [`make_softness`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SoftnessParams {
    /// Stiffness frequency in hertz.
    pub hertz: f32,
    /// Damping ratio.
    pub damping_ratio: f32,
    /// Substep length in seconds.
    pub h: f32,
}

/// Computes soft constraint coefficients from a spring. A frequency of zero or
/// less gives a rigid constraint.
pub fn make_softness(params: &SoftnessParams) -> Softness {
    let h = params.h;
    if params.hertz <= 0.0 {
        return Softness {
            bias_rate: 0.0,
            mass_scale: 1.0,
            impulse_scale: 0.0,
        };
    }
    let omega = 2.0 * PI * params.hertz;
    let a1 = 2.0 * params.damping_ratio + h * omega;
    let a2 = h * omega * a1;
    let a3 = 1.0 / (1.0 + a2);
    Softness {
        bias_rate: omega / a1,
        mass_scale: a2 * a3,
        impulse_scale: a3,
    }
}

/// Poses and manifold geometry cached to recycle a contact while bodies barely
/// move.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cache {
    /// Orientation of shape a when the manifold was built.
    pub rotation_a: Quat,
    /// Orientation of shape b when the manifold was built.
    pub rotation_b: Quat,
    /// Pose of shape b in the space of shape a when the manifold was built.
    pub relative_pose: Transform,
    /// Whether the cache holds a manifold that may be recycled.
    pub valid: bool,
}

/// A potential contact between two shapes with its manifold, friction state,
/// graph slot and island links.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Contact {
    /// First shape; always a rigid shape.
    pub shape_a: shape::Ref,
    /// Second shape.
    pub shape_b: shape::Ref,
    /// Broadphase proxy of the first shape.
    pub proxy_a: ProxyId,
    /// Broadphase proxy of the second shape.
    pub proxy_b: ProxyId,
    /// Current manifold.
    pub manifold: Manifold,
    /// Friction impulses accumulated by the solver.
    pub friction_impulses: FrictionImpulses,
    /// Cache used to recycle the manifold.
    pub cache: Cache,
    /// Combined friction coefficient.
    pub friction: f32,
    /// Combined restitution.
    pub restitution: f32,
    /// Combined rolling resistance.
    pub rolling_resistance: f32,
    /// Whether the manifold has points this step.
    pub touching: bool,
    /// Whether the contact was touching in the previous step.
    pub was_touching: bool,
    /// Whether the contact is linked into an island.
    pub linked: bool,
    /// Whether the slot holds a live contact.
    pub alive: bool,
    /// Set the contact belongs to.
    pub set: u32,
    /// Constraint graph colour, or [`NULL_LINK`].
    pub color: u32,
    /// Position inside its colour or list.
    pub local: u32,
    /// Island the contact is linked into, or [`NULL_LINK`].
    pub island: u32,
    /// Position inside its island contact list.
    pub island_local: u32,
    /// Position of the contact in the edge list of each of its two shapes.
    pub edge_local: [u32; 2],
    /// Contact that owns this one, or [`NULL_LINK`] for a contact that stands
    /// on its own. A pair that involves a voxel shape has one contact per
    /// contact normal: the first is created with the pair and owns the others,
    /// which are created and destroyed with it.
    pub parent: u32,
    /// The contacts this one owns, or [`NULL_LINK`].
    pub siblings: [u32; MAX_SIBLINGS],
}

/// Most contacts a contact owns: one for each contact normal of a pair of
/// shapes beyond the first.
pub const MAX_SIBLINGS: usize = 3;

impl Default for Contact {
    /// Returns an empty slot: null proxies, no links and no points.
    fn default() -> Self {
        Self {
            shape_a: shape::Ref::default(),
            shape_b: shape::Ref::default(),
            proxy_a: NULL_PROXY,
            proxy_b: NULL_PROXY,
            manifold: Manifold::default(),
            friction_impulses: FrictionImpulses::default(),
            cache: Cache::default(),
            friction: 0.0,
            restitution: 0.0,
            rolling_resistance: 0.0,
            touching: false,
            was_touching: false,
            linked: false,
            alive: false,
            set: NULL_LINK,
            color: NULL_LINK,
            local: NULL_LINK,
            island: NULL_LINK,
            island_local: NULL_LINK,
            edge_local: [NULL_LINK, NULL_LINK],
            parent: NULL_LINK,
            siblings: [NULL_LINK; MAX_SIBLINGS],
        }
    }
}
