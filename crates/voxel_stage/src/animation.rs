//! Animation on the stage: a world of players whose poses are written to the
//! entities they address, the clips the asset library supplies, and the events
//! a frame's playback raises.
//!
//! A game calls [`Stage::advance_animations`] once a frame, before behaviours
//! update and before [`Stage::resolve_transforms`]. The editor never does: its
//! players exist but stand still, and its timeline poses entities directly.

use std::collections::HashMap;

use voxel_animation::{
    Clip, Handle as ClipHandle, PlayOptions, Player, Sample, Status, StatusChange, TrackKind,
    Trigger, World,
};
use voxel_assets::AssetLibrary;
use voxel_document::{AssetReference, ComponentRecord, Guid};
use voxel_math::{Basis, Quat, Transform, Vec3};
use voxel_scene::ComponentKind;
use voxel_slot::Handle;

use crate::error::StageError;
use crate::props::{property_float, property_of, property_string};
use crate::stage::Stage;

/// An event key an animation player passed over.
#[derive(Clone, Debug, PartialEq)]
pub struct AnimationEvent {
    /// The entity that owns the player.
    pub player: Handle,
    /// The entity the event track addresses; invalid when it is not live.
    pub target: Handle,
    /// The name of the clip that was playing.
    pub clip: String,
    /// The event name.
    pub name: String,
    /// The time of the key in the clip.
    pub time: f32,
}

/// Whether an animation started or finished.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnimationStatusKind {
    /// The clip began playing.
    Started,
    /// The clip reached its end.
    Finished,
}

/// A start or finish notification from an animation player.
#[derive(Clone, Debug, PartialEq)]
pub struct AnimationStatusEvent {
    /// The entity that owns the player.
    pub player: Handle,
    /// The name of the clip.
    pub clip: String,
    /// What happened.
    pub status: AnimationStatusKind,
}

/// The animation world of a stage, the bindings of the clips it loaded and the
/// events of the latest advance.
#[derive(Default)]
pub(crate) struct StageAnimation {
    /// The clips and players.
    world: World,
    /// The clip registered for each animation asset.
    clips: HashMap<Guid, ClipHandle>,
    /// The name each loaded clip is known by.
    names: HashMap<ClipHandle, String>,
    /// The event keys of the latest advance.
    events: Vec<AnimationEvent>,
    /// The starts and finishes of the latest advance.
    status_events: Vec<AnimationStatusEvent>,
}

/// The lengths of a basis's axes, the first negated when it mirrors.
pub fn basis_scale(basis: &Basis) -> Vec3 {
    let scale = Vec3::new(basis.x.length(), basis.y.length(), basis.z.length());
    if basis.determinant() < 0.0 {
        Vec3::new(-scale.x, scale.y, scale.z)
    } else {
        scale
    }
}

/// The rotation of a basis once its scale is taken out.
pub fn basis_rotation(basis: &Basis) -> Quat {
    let scale = basis_scale(basis);
    let axis = |column: Vec3, length: f32, fallback: Vec3| {
        if length == 0.0 {
            fallback
        } else {
            column / length
        }
    };
    Quat::from_basis(Basis::new(
        axis(basis.x, scale.x, Vec3::new(1.0, 0.0, 0.0)),
        axis(basis.y, scale.y, Vec3::new(0.0, 1.0, 0.0)),
        axis(basis.z, scale.z, Vec3::new(0.0, 0.0, 1.0)),
    ))
}

/// The basis of a rotation and a scale.
pub fn basis_from_rotation_scale(rotation: Quat, scale: Vec3) -> Basis {
    let basis = rotation.to_basis();
    Basis::new(basis.x * scale.x, basis.y * scale.y, basis.z * scale.z)
}

/// The local pose an animation accumulates for one entity during an advance.
struct Posed {
    /// The entity.
    entity: Handle,
    /// The local translation.
    position: Vec3,
    /// The local rotation.
    rotation: Quat,
    /// The local scale.
    scale: Vec3,
}

impl Stage {
    /// The animation world: clips, players and their playback.
    pub const fn animation(&self) -> &World {
        &self.animation.world
    }

    /// The animation world, mutably.
    pub const fn animation_mut(&mut self) -> &mut World {
        &mut self.animation.world
    }

    /// The clip the animation world holds for an animation asset, loading and
    /// registering it on first use. The invalid handle for a reference with no
    /// asset.
    ///
    /// # Errors
    ///
    /// When the reference does not resolve or the clip cannot be loaded.
    pub fn animation_clip_handle(
        &mut self,
        assets: &mut AssetLibrary,
        reference: &AssetReference,
    ) -> Result<ClipHandle, StageError> {
        if !reference.asset.valid() {
            return Ok(ClipHandle::default());
        }
        if let Some(&known) = self.animation.clips.get(&reference.asset)
            && self.animation.world.has_clip(known)
        {
            return Ok(known);
        }
        let asset = assets.animation_clip_of(reference)?;
        let created = self.animation.world.add_clip(asset.clip.clone());
        self.animation.clips.insert(reference.asset, created);
        self.animation.names.insert(created, asset.name.clone());
        Ok(created)
    }

    /// Registers a clip that did not come from an asset, under the name its
    /// players will know it by.
    pub fn add_animation_clip(&mut self, name: &str, clip: Clip) -> ClipHandle {
        let handle = self.animation.world.add_clip(clip);
        self.animation.names.insert(handle, name.to_owned());
        handle
    }

    /// The name a loaded clip is known by.
    pub fn animation_clip_name(&self, clip: ClipHandle) -> Option<&str> {
        self.animation.names.get(&clip).map(String::as_str)
    }

    /// Creates an animation player on an entity.
    ///
    /// # Errors
    ///
    /// When the entity is not live or has one.
    pub fn create_animation_player(&mut self, entity: Handle) -> Result<Handle, StageError> {
        self.require_free(
            entity,
            ComponentKind::AnimationPlayer,
            "an animation player",
        )?;
        let handle = self.animation.world.create_player();
        self.register(entity, ComponentKind::AnimationPlayer, handle);
        Ok(handle)
    }

    /// The handle of the animation player of an entity, in the animation world.
    pub fn find_animation_player(&self, entity: Handle) -> Option<Handle> {
        self.find(entity, ComponentKind::AnimationPlayer)
    }

    /// The animation player of an entity.
    pub fn animation_player(&self, entity: Handle) -> Option<&Player> {
        self.find_animation_player(entity)
            .and_then(|handle| self.animation.world.player(handle))
    }

    /// The animation player of an entity, to play, stop, blend and seek.
    pub fn animation_player_mut(&mut self, entity: Handle) -> Option<&mut Player> {
        let handle = self.find_animation_player(entity)?;
        self.animation.world.player_mut(handle)
    }

    /// Destroys the player a component handle names.
    pub(crate) fn destroy_animation_object(&mut self, handle: Handle) {
        self.animation.world.destroy_player(handle);
    }

    /// The event keys the latest [`Stage::advance_animations`] passed over.
    pub fn animation_events(&self) -> &[AnimationEvent] {
        &self.animation.events
    }

    /// The starts and finishes the latest [`Stage::advance_animations`]
    /// reported.
    pub fn animation_status_events(&self) -> &[AnimationStatusEvent] {
        &self.animation.status_events
    }

    /// The entity a track path addresses below an owner; the owner for an empty
    /// path, and none for a path that names no live entity.
    fn animation_target(&self, owner: Handle, path: &str) -> Option<Handle> {
        let target = if path.is_empty() {
            owner
        } else {
            self.find_entity(owner, path).ok()?
        };
        self.has_entity(target).then_some(target)
    }

    /// The entity that owns a player, when it is live.
    fn animation_owner(&self, player: Handle) -> Option<Handle> {
        let owner = self
            .components
            .owner(ComponentKind::AnimationPlayer, player);
        self.has_entity(owner).then_some(owner)
    }

    /// Advances every player by `delta_seconds`, writes the sampled poses to
    /// the entities they address and collects the frame's events. A player
    /// whose capture is pending first reads the pose its entities are in.
    ///
    /// Run it before behaviours update and before [`Stage::resolve_transforms`].
    pub fn advance_animations(&mut self, delta_seconds: f32) {
        self.animation.events.clear();
        self.animation.status_events.clear();
        let players: Vec<Handle> = self.animation.world.players().to_vec();
        for &player in &players {
            self.capture_animation_pose(player);
        }
        self.animation.world.advance_all(delta_seconds);
        for player in players {
            self.apply_animation_output(player);
        }
    }

    /// Reads the pose the entities a player's current clip drives are in and
    /// hands it to the player, when it is waiting for one.
    pub fn capture_animation_pose(&mut self, player: Handle) {
        let Some(state) = self.animation.world.player(player) else {
            return;
        };
        if !state.capture_pending() {
            return;
        }
        let clip_handle = state.current_clip_handle();
        let Some(owner) = self.animation_owner(player) else {
            return;
        };
        let Some(clip) = self.animation.world.clip(clip_handle) else {
            return;
        };
        let mut pose = Vec::new();
        for track in &clip.tracks {
            if track.kind == TrackKind::Event {
                continue;
            }
            let Some(target) = self.animation_target(owner, &track.target) else {
                continue;
            };
            let Some(entity) = self.entity(target) else {
                continue;
            };
            let current = entity.transform;
            let mut sample = Sample {
                target: track.target.clone(),
                kind: track.kind,
                ..Sample::default()
            };
            match track.kind {
                TrackKind::Position => sample.vector = current.origin,
                TrackKind::Scale => sample.vector = basis_scale(&current.basis),
                TrackKind::Rotation => sample.rotation = basis_rotation(&current.basis),
                TrackKind::Active => sample.flag = entity.active,
                TrackKind::Event => {}
            }
            pose.push(sample);
        }
        self.animation.world.apply_capture(player, pose);
    }

    /// Writes what the latest advance produced for a player to the entities and
    /// the event lists.
    fn apply_animation_output(&mut self, player: Handle) {
        let Some(owner) = self.animation_owner(player) else {
            return;
        };
        let Some(output) = self.animation.world.output(player) else {
            return;
        };
        let samples = output.samples.clone();
        let triggers = output.triggers.clone();
        let changes = output.status.clone();
        self.apply_samples(owner, &samples);
        for trigger in triggers {
            self.push_animation_event(owner, trigger);
        }
        for change in changes {
            self.animation
                .status_events
                .push(status_event(owner, change));
        }
    }

    /// Writes sampled values to the entities they address: activity at once,
    /// and each entity's transform composed from all its samples.
    fn apply_samples(&mut self, owner: Handle, samples: &[Sample]) {
        let mut posed: Vec<Posed> = Vec::new();
        for sample in samples {
            let Some(target) = self.animation_target(owner, &sample.target) else {
                continue;
            };
            if sample.kind == TrackKind::Active {
                let _ = self.set_entity_active(target, sample.flag);
                continue;
            }
            let index = match posed.iter().position(|entry| entry.entity == target) {
                Some(index) => index,
                None => {
                    let pose = self
                        .entity(target)
                        .map_or(Transform::IDENTITY, |entity| entity.transform);
                    posed.push(Posed {
                        entity: target,
                        position: pose.origin,
                        rotation: basis_rotation(&pose.basis),
                        scale: basis_scale(&pose.basis),
                    });
                    posed.len() - 1
                }
            };
            let Some(entry) = posed.get_mut(index) else {
                continue;
            };
            match sample.kind {
                TrackKind::Position => entry.position = sample.vector,
                TrackKind::Rotation => entry.rotation = sample.rotation,
                TrackKind::Scale => entry.scale = sample.vector,
                TrackKind::Active | TrackKind::Event => {}
            }
        }
        for entry in posed {
            let _ = self.set_entity_transform(
                entry.entity,
                Transform {
                    basis: basis_from_rotation_scale(entry.rotation, entry.scale),
                    origin: entry.position,
                },
            );
        }
    }

    /// Adds the event a trigger raised, addressed to the entity its track names.
    fn push_animation_event(&mut self, owner: Handle, trigger: Trigger) {
        let target = self
            .animation_target(owner, &trigger.target)
            .unwrap_or_default();
        self.animation.events.push(AnimationEvent {
            player: owner,
            target,
            clip: trigger.clip,
            name: trigger.event,
            time: trigger.time,
        });
    }

    /// Applies an animation player record: loads its clips into the player,
    /// sets its playback settings and starts the autoplay clip.
    pub(crate) fn apply_animation_player(
        &mut self,
        assets: &mut AssetLibrary,
        entity: Handle,
        record: &ComponentRecord,
    ) -> Result<(), StageError> {
        let Some(handle) = self.find_animation_player(entity) else {
            return Ok(());
        };
        let mut clips = Vec::new();
        if let Some(list) = property_of(record, "clips") {
            for item in &list.items {
                let clip = self.animation_clip_handle(assets, &item.asset)?;
                if !clip.is_valid() {
                    continue;
                }
                let name = self
                    .animation_clip_name(clip)
                    .map(str::to_owned)
                    .unwrap_or_default();
                clips.push((name, clip));
            }
        }
        let Some(player) = self.animation.world.player_mut(handle) else {
            return Ok(());
        };
        player.stop(false);
        player.clear_clips();
        for (name, clip) in &clips {
            player.add_clip(name, *clip);
        }
        player.set_enabled(record.enabled);
        player.set_speed_scale(property_float(record, "speed", 1.0));
        player.set_default_blend_seconds(property_float(record, "blend", 0.0));
        let capture = property_float(record, "capture", 0.0);
        player.set_auto_capture_duration(capture);
        player.set_auto_capture(capture > 0.0);
        player.set_root_motion_target(&property_string(record, "root_motion", ""));
        player.set_autoplay(&property_string(record, "autoplay", ""));
        let autoplay = player.autoplay().to_owned();
        if !autoplay.is_empty() && record.enabled && player.has_clip(&autoplay) {
            player.play(
                &autoplay,
                PlayOptions {
                    blend_seconds: 0.0,
                    ..PlayOptions::default()
                },
            );
        }
        Ok(())
    }
}

/// The event a start or finish of a clip raises.
fn status_event(owner: Handle, change: StatusChange) -> AnimationStatusEvent {
    AnimationStatusEvent {
        player: owner,
        clip: change.clip,
        status: match change.status {
            Status::Started => AnimationStatusKind::Started,
            Status::Finished => AnimationStatusKind::Finished,
        },
    }
}
