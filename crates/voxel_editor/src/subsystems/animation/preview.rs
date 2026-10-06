//! Posing the preview scene from a clip, over a seam the stage implements.

use voxel_animation::{Clip, TrackKind, sample_flag, sample_rotation, sample_vector};
use voxel_document::Guid;
use voxel_math::{Quat, Vec3};

/// An entity of the preview scene that tracks can pose.
pub trait PoseStage {
    /// The handle of a scene entity.
    type Entity: Copy + PartialEq;

    /// Tells whether the entity is alive.
    fn has_entity(&self, entity: Self::Entity) -> bool;
    /// Finds the entity at a path below an owner.
    fn find_entity(&self, owner: Self::Entity, path: &str) -> Option<Self::Entity>;
    /// Returns the local pose of an entity as origin, rotation and scale.
    fn local_pose(&self, entity: Self::Entity) -> (Vec3, Quat, Vec3);
    /// Sets the local pose of an entity.
    fn set_local_pose(&mut self, entity: Self::Entity, origin: Vec3, rotation: Quat, scale: Vec3);
    /// Sets whether an entity is active.
    fn set_active(&mut self, entity: Self::Entity, active: bool);
    /// Finds the document node an entity realizes.
    fn node_for(&self, entity: Self::Entity) -> Option<Guid>;
}

/// A target whose vector and rotation tracks are sampled onto one pose.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PosedTarget<E> {
    /// The posed entity.
    pub entity: E,
    /// The sampled translation.
    pub position: Vec3,
    /// The sampled rotation.
    pub rotation: Quat,
    /// The sampled scale.
    pub scale: Vec3,
}

/// An entity with an animation player and the clips it lists.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayerCandidate {
    /// The entity identifier.
    pub entity: Guid,
    /// The clip assets of the player's `clips` property.
    pub clips: Vec<Guid>,
}

/// Finds the entity whose animation player uses this clip, preferring the
/// selected one; falls back to the selection when none matches, and to an empty
/// identifier without a document or a clip identity.
pub fn player_node(
    has_document: bool,
    clip_id: Guid,
    selected: Guid,
    players: &[PlayerCandidate],
) -> Guid {
    if !has_document || !clip_id.valid() {
        return Guid::NONE;
    }
    let mut fallback = Guid::NONE;
    for player in players {
        for item in &player.clips {
            if *item != clip_id {
                continue;
            }
            if player.entity == selected {
                return player.entity;
            }
            if !fallback.valid() {
                fallback = player.entity;
            }
        }
    }
    if fallback.valid() { fallback } else { selected }
}

/// Poses the stage at a time by sampling the clip's enabled tracks onto their
/// targets; nodes already posed are kept in `posed` and new ones appended. The
/// caller restores `posed` before posing again. Does nothing when the owner is
/// not alive.
pub fn apply_pose<S: PoseStage>(
    stage: &mut S,
    owner: S::Entity,
    clip: &Clip,
    time: f32,
    posed: &mut Vec<Guid>,
) {
    if !stage.has_entity(owner) {
        return;
    }
    let mut targets: Vec<PosedTarget<S::Entity>> = Vec::new();
    for track in &clip.tracks {
        if !track.enabled || track.kind == TrackKind::Event || track.keys.is_empty() {
            continue;
        }
        let target = if track.target.is_empty() {
            Some(owner)
        } else {
            stage.find_entity(owner, &track.target)
        };
        let Some(target) = target.filter(|entity| stage.has_entity(*entity)) else {
            continue;
        };
        if track.kind == TrackKind::Active {
            stage.set_active(target, sample_flag(&track.keys, time, true));
        } else {
            let index = match targets
                .iter()
                .position(|candidate| candidate.entity == target)
            {
                Some(index) => index,
                None => {
                    let (position, rotation, scale) = stage.local_pose(target);
                    targets.push(PosedTarget {
                        entity: target,
                        position,
                        rotation,
                        scale,
                    });
                    targets.len() - 1
                }
            };
            let found = &mut targets[index];
            match track.kind {
                TrackKind::Position => {
                    found.position =
                        sample_vector(&track.keys, track.interpolation, time, found.position);
                }
                TrackKind::Rotation => {
                    found.rotation =
                        sample_rotation(&track.keys, track.interpolation, time, found.rotation);
                }
                TrackKind::Scale => {
                    found.scale =
                        sample_vector(&track.keys, track.interpolation, time, found.scale);
                }
                TrackKind::Active | TrackKind::Event => {}
            }
        }
        if let Some(node) = stage.node_for(target).filter(|node| node.valid())
            && !posed.contains(&node)
        {
            posed.push(node);
        }
    }
    for target in targets {
        stage.set_local_pose(
            target.entity,
            target.position,
            target.rotation,
            target.scale,
        );
    }
}
