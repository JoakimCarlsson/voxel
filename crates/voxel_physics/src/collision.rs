//! The collision layer: the box-box narrowphase and manifolds, the dynamic AABB
//! tree and broadphase, and ray and shape casts against single boxes.
//!
//! The casts and the manifold keep short names inside their own modules, so
//! they are used as `ray_cast::Query`, `ray_cast::Hit`, `shape_cast::Query`
//! and `manifold::Point`; the narrowphase tolerances are [`Tolerances`].

mod aabb_tree;
mod broad_phase;
pub mod manifold;
mod narrow_phase;
pub mod ray_cast;
pub mod shape_cast;
pub mod voxel_cast;
pub mod voxel_narrow;

pub use aabb_tree::{AabbTree, NULL_NODE, NodeId};
pub use broad_phase::{BroadPhase, NULL_PROXY, ProxyId};
pub use manifold::Manifold;
pub use narrow_phase::{
    BoxPose, BoxSeparation, Tolerances, box_aabb, box_separation, boxes_apart, boxes_parted_beyond,
    boxes_swept_apart, collide_boxes, world_pose,
};
