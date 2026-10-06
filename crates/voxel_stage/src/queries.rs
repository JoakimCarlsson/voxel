//! Spatial queries against the stage's bodies, with the entity that owns each
//! hit, and the contact and destruction events a step leaves for behaviours.

use voxel_math::Vec3;
use voxel_physics::body::{RigidHandle, StaticHandle};
use voxel_physics::collision::{ray_cast, shape_cast};
use voxel_physics::contact::Phase;
use voxel_scene::ComponentKind;
use voxel_slot::Handle;

use crate::physics::{plain_rigid, plain_static};
use crate::stage::Stage;

/// A ray cast hit with the entity that owns the hit body.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SceneRayCastHit {
    /// The entity of the body that was hit; invalid when it has none.
    pub entity: Handle,
    /// What the world reports about the hit.
    pub physics: ray_cast::Hit,
}

/// A shape cast hit with the entity that owns the hit body.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SceneShapeCastHit {
    /// The entity of the body that was hit; invalid when it has none.
    pub entity: Handle,
    /// What the world reports about the hit.
    pub physics: shape_cast::Hit,
}

/// A penetrating contact of an overlap query with the entity that owns the
/// body.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SceneOverlapContact {
    /// The entity of the body that overlaps; invalid when it has none.
    pub entity: Handle,
    /// What the world reports about the contact.
    pub physics: shape_cast::OverlapContact,
}

/// How far two bodies' contact has come.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ContactPhase {
    /// The contact started touching during the step.
    #[default]
    Began,
    /// The contact kept touching.
    Persisted,
    /// The contact stopped touching.
    Ended,
}

/// A contact between the bodies of two entities during the latest step.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ContactEvent {
    /// How far the contact has come.
    pub phase: ContactPhase,
    /// The entity of the first body; invalid when it has none.
    pub first: Handle,
    /// The entity of the second body; invalid when it has none.
    pub second: Handle,
    /// Where they touch.
    pub point: Vec3,
    /// The contact normal, from the first body to the second.
    pub normal: Vec3,
    /// The impulse of the first contact point.
    pub impulse: f32,
    /// How fast the bodies approach.
    pub closing_speed: f32,
}

/// A voxel body that split during the latest step.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VoxelDestructionEvent {
    /// The entity of the body that split.
    pub source: Handle,
    /// The entity of the piece, which is the source itself for the part that
    /// stayed.
    pub fragment: Handle,
    /// The voxel body of the piece.
    pub body: Handle,
    /// Whether the piece is the source that kept its place.
    pub retained_source: bool,
}

impl Stage {
    /// The entity that owns a hit body.
    fn hit_owner(&self, rigid: RigidHandle, fixed: StaticHandle) -> Handle {
        let owner = if fixed.valid() {
            self.components
                .owner(ComponentKind::StaticBody, plain_static(fixed))
        } else {
            self.components
                .owner(ComponentKind::RigidBody, plain_rigid(rigid))
        };
        self.live_owner(owner)
    }

    /// The nearest shape a ray hits, with the entity that owns it.
    pub fn ray_cast(&mut self, query: &ray_cast::Query) -> Option<SceneRayCastHit> {
        self.sync_transforms();
        let hit = self.sim.world.ray_cast(query)?;
        Some(SceneRayCastHit {
            entity: self.hit_owner(hit.rigid_body, hit.static_body),
            physics: hit,
        })
    }

    /// The first shape a swept box hits, with the entity that owns it.
    pub fn shape_cast(&mut self, query: &shape_cast::Query) -> Option<SceneShapeCastHit> {
        self.sync_transforms();
        let hit = self.sim.world.shape_cast(query)?;
        Some(SceneShapeCastHit {
            entity: self.hit_owner(hit.rigid_body, hit.static_body),
            physics: hit,
        })
    }

    /// The penetrating contacts of a box with the world, at most `limit` of
    /// them, with the entities that own them.
    pub fn shape_overlap(
        &mut self,
        query: &shape_cast::OverlapQuery,
        limit: usize,
    ) -> Vec<SceneOverlapContact> {
        self.sync_transforms();
        let mut found = vec![shape_cast::OverlapContact::default(); limit];
        let count = self.sim.world.shape_overlap(query, &mut found);
        found.truncate(count);
        found
            .into_iter()
            .map(|contact| SceneOverlapContact {
                entity: self.hit_owner(contact.rigid_body, contact.static_body),
                physics: contact,
            })
            .collect()
    }

    /// The contacts of the latest step as events between entities.
    pub fn contact_events(&self) -> Vec<ContactEvent> {
        self.sim
            .world
            .contact_events()
            .iter()
            .map(|source| ContactEvent {
                phase: match source.phase {
                    Phase::Began => ContactPhase::Began,
                    Phase::Persisted => ContactPhase::Persisted,
                    Phase::Ended => ContactPhase::Ended,
                },
                first: self.hit_owner(source.rigid_a, source.static_a),
                second: self.hit_owner(source.rigid_b, source.static_b),
                point: source.point,
                normal: source.normal,
                impulse: source.impulse,
                closing_speed: source.closing_speed,
            })
            .collect()
    }

    /// The splits of the latest step as events between entities.
    pub fn voxel_destruction_events(&self) -> Vec<VoxelDestructionEvent> {
        self.sim
            .splits
            .iter()
            .map(|split| VoxelDestructionEvent {
                source: split.source,
                fragment: split.piece,
                body: split.body,
                retained_source: split.retained_source != 0,
            })
            .collect()
    }
}
