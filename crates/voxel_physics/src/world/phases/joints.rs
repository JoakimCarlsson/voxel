//! The joints of the world: making and removing them, keeping the bodies
//! they join in one island and out of each other's way, and handing them to
//! the solver.
//!
//! An island holds no list of its joints. Two rigid bodies that share a
//! joint are merged into one island when the joint is made or either body
//! is activated, and a split of an island keeps them together, so both are
//! awake or both asleep. A joint is solved in a step when its rigid bodies
//! are awake.

use voxel_math::{Basis, Vec3};
use voxel_slot::tagged::StaleHandle;

use crate::body::{RigidHandle, StaticHandle};
use crate::contact::{AWAKE_SET, NULL_LINK};
use crate::joint::{self, Body, Definition, Kind, Pose, Record, Sim};
use crate::shape;
use crate::world;

impl world::World {
    /// Makes a joint between two bodies, the first of which is a rigid
    /// body. Both bodies wake. Unless the definition lets the two collide,
    /// the contacts between them are dropped and none are made while the
    /// joint lives.
    ///
    /// # Errors
    ///
    /// [`joint::Error`] when a body does not exist, the first is not a
    /// rigid body, both are the same, or a number of the definition is not
    /// finite.
    pub fn create_joint(&mut self, definition: &Definition) -> Result<joint::Handle, joint::Error> {
        let checked = joint::checked(definition)?;
        let Body::Rigid(first) = checked.body_a else {
            return Err(joint::Error::FirstNotRigid);
        };
        if !self.rigid_bodies.contains(first) {
            return Err(joint::Error::StaleBody);
        }
        match checked.body_b {
            Body::Rigid(second) if second == first => return Err(joint::Error::SameBody),
            Body::Rigid(second) if self.rigid_bodies.contains(second) => {}
            Body::Static(second) if self.static_bodies.contains(second) => {}
            _ => return Err(joint::Error::StaleBody),
        }
        let handle = self.joints.emplace(Record::new(checked));
        self.bodies[first.index as usize].joints.push(handle);
        match checked.body_b {
            Body::Rigid(second) => self.bodies[second.index as usize].joints.push(handle),
            Body::Static(second) => {
                let slot = second.index as usize;
                if self.static_joints.len() <= slot {
                    self.static_joints.resize(slot + 1, Vec::new());
                }
                self.static_joints[slot].push(handle);
            }
        }
        if !checked.collide {
            self.drop_contacts_between(first, checked.body_b);
        }
        self.wake_set_of_slot(first.index);
        if let Body::Rigid(second) = checked.body_b {
            self.wake_set_of_slot(second.index);
            self.merge_joined(first.index, second.index);
        }
        Ok(handle)
    }

    /// Removes a joint. Its bodies wake, and may collide with each other
    /// again from the next step on.
    ///
    /// # Errors
    ///
    /// [`StaleHandle`] when the handle is not live.
    pub fn destroy_joint(&mut self, handle: joint::Handle) -> Result<(), StaleHandle> {
        let record = self.joints.erase(handle)?;
        let Body::Rigid(first) = record.definition.body_a else {
            return Ok(());
        };
        let slot_a = first.index as usize;
        self.bodies[slot_a].joints.retain(|&joint| joint != handle);
        match record.definition.body_b {
            Body::Rigid(second) => {
                self.bodies[second.index as usize]
                    .joints
                    .retain(|&joint| joint != handle);
                self.wake_set_of_slot(second.index);
            }
            Body::Static(second) => {
                if let Some(list) = self.static_joints.get_mut(second.index as usize) {
                    list.retain(|&joint| joint != handle);
                }
            }
        }
        self.wake_set_of_slot(first.index);
        let island = self.bodies[slot_a].island;
        if island != NULL_LINK {
            self.islands[island as usize].remove_count += 1;
        }
        if !record.definition.collide {
            self.find_pairs_again(record.definition.body_a);
            self.find_pairs_again(record.definition.body_b);
        }
        Ok(())
    }

    /// Tells whether a handle refers to a live joint.
    pub fn has_joint(&self, handle: joint::Handle) -> bool {
        self.joints.contains(handle)
    }

    /// Returns what describes a joint, or `None` for a stale handle.
    pub fn joint(&self, handle: joint::Handle) -> Option<&Definition> {
        self.joints.find(handle).map(|record| &record.definition)
    }

    /// Lists the live joints in insertion-swap order.
    pub fn joints(&self) -> &[joint::Handle] {
        self.joints.handles()
    }

    /// Replaces what a joint leaves free and how: its limits, motor and
    /// springs. The joint keeps what it has applied so far, and its bodies
    /// wake.
    ///
    /// # Errors
    ///
    /// [`joint::Error::StaleBody`] when the handle is not live, and
    /// [`joint::Error::NotFinite`] when a number of the kind is not finite.
    pub fn set_joint_kind(
        &mut self,
        handle: joint::Handle,
        kind: Kind,
    ) -> Result<(), joint::Error> {
        let kind = joint::checked_kind(kind)?;
        let record = self
            .joints
            .find_mut(handle)
            .ok_or(joint::Error::StaleBody)?;
        if record.definition.kind == kind {
            return Ok(());
        }
        record.definition.kind = kind;
        let (first, second) = (record.definition.body_a, record.definition.body_b);
        for body in [first, second] {
            if let Body::Rigid(rigid) = body {
                self.wake_set_of_slot(rigid.index);
            }
        }
        Ok(())
    }

    /// The pose of a body of a joint, or nothing when the body is gone.
    fn joint_pose(&self, body: Body) -> Option<Pose> {
        match body {
            Body::Static(handle) => {
                let body = self.static_bodies.find(handle)?;
                Some(Pose {
                    center: body.transform().origin,
                    rotation: body.rotation(),
                    local_center: Vec3::ZERO,
                    inverse_mass: 0.0,
                    inverse_inertia: Basis::scaled_identity(0.0),
                })
            }
            Body::Rigid(handle) => {
                let body = self.rigid_bodies.find(handle)?;
                Some(Pose {
                    center: body.world_center_of_mass(),
                    rotation: body.rotation(),
                    local_center: body.center_of_mass(),
                    inverse_mass: body.inverse_mass(),
                    inverse_inertia: *body.inverse_inertia_world(),
                })
            }
        }
    }

    /// The angle of a hinge, in radians between minus and plus half a
    /// turn: how far its second frame is turned about the axis from its
    /// first. `None` for a stale handle or a joint that is no hinge.
    pub fn joint_angle(&self, handle: joint::Handle) -> Option<f32> {
        let record = self.joints.find(handle)?;
        if !matches!(record.definition.kind, Kind::Hinge(_)) {
            return None;
        }
        let a = self.joint_pose(record.definition.body_a)?;
        let b = self.joint_pose(record.definition.body_b)?;
        let first = a.rotation * record.definition.frame_a.rotation;
        let second = b.rotation * record.definition.frame_b.rotation;
        Some(joint::twist_angle(joint::relative_rotation(first, second)))
    }

    /// The force, in newtons, and the torque, in newton metres, a joint
    /// applied to its second body in the last substep it was solved in, in
    /// the world. `None` for a stale handle.
    pub fn joint_reaction(&self, handle: joint::Handle) -> Option<(Vec3, Vec3)> {
        let record = self.joints.find(handle)?;
        let rate = self.settings.substeps as f32 / self.settings.fixed_step_seconds;
        Some((record.impulses.linear * rate, record.turning * rate))
    }

    /// Whether a shape belongs to a body.
    fn shape_of(shape: &shape::Ref, body: Body) -> bool {
        match body {
            Body::Rigid(handle) => !shape.is_static() && shape.rigid == handle,
            Body::Static(handle) => shape.is_static() && shape.fixed == handle,
        }
    }

    /// Drops every contact between a rigid body and another body.
    fn drop_contacts_between(&mut self, first: RigidHandle, second: Body) {
        loop {
            let found = self.bodies[first.index as usize]
                .edges
                .iter()
                .find_map(|&key| {
                    let contact = &self.contacts.contacts[(key >> 1) as usize];
                    let hit = Self::shape_of(&contact.shape_a, second)
                        || Self::shape_of(&contact.shape_b, second);
                    hit.then_some(key >> 1)
                });
            let Some(contact) = found else {
                return;
            };
            self.destroy_contact(contact, false);
        }
    }

    /// Has the broadphase look for the pairs of a body again in the next
    /// step, as it does for a body that moved.
    fn find_pairs_again(&mut self, body: Body) {
        let entry = match body {
            Body::Rigid(handle) => self.rigid_proxies.get(handle.index as usize),
            Body::Static(handle) => self.static_proxies.get(handle.index as usize),
        };
        let Some(entry) = entry else {
            return;
        };
        for &proxy in &entry.proxies {
            self.broad_phase.buffer_move(proxy);
        }
    }

    /// Puts two rigid bodies that share a joint into one island, when both
    /// are awake.
    fn merge_joined(&mut self, slot_a: u32, slot_b: u32) {
        let (a, b) = (&self.bodies[slot_a as usize], &self.bodies[slot_b as usize]);
        if a.set != AWAKE_SET || b.set != AWAKE_SET {
            return;
        }
        self.merge_islands(a.island, b.island);
    }

    /// Wakes the rigid bodies a newly active body is joined to and puts it
    /// into their island.
    pub(crate) fn join_island_of_joints(&mut self, slot: u32) {
        for position in 0..self.bodies[slot as usize].joints.len() {
            let joint = self.bodies[slot as usize].joints[position];
            let Some(other) = self.joined_rigid(joint, slot) else {
                continue;
            };
            self.wake_set_of_slot(other);
            self.merge_joined(slot, other);
        }
    }

    /// The slot of the rigid body a joint joins the rigid body in `slot`
    /// to, or nothing when the other body is static.
    pub(crate) fn joined_rigid(&self, joint: joint::Handle, slot: u32) -> Option<u32> {
        let definition = &self.joints.find(joint)?.definition;
        match (definition.body_a, definition.body_b) {
            (Body::Rigid(first), Body::Rigid(second)) => Some(if first.index == slot {
                second.index
            } else {
                first.index
            }),
            _ => None,
        }
    }

    /// Removes every joint of a rigid body.
    pub(crate) fn remove_rigid_joints(&mut self, handle: RigidHandle) {
        let slot = handle.index as usize;
        while let Some(&joint) = self.bodies.get(slot).and_then(|body| body.joints.last()) {
            if self.destroy_joint(joint).is_err() {
                self.bodies[slot].joints.pop();
            }
        }
    }

    /// Removes every joint of a static body.
    pub(crate) fn remove_static_joints(&mut self, handle: StaticHandle) {
        let slot = handle.index as usize;
        while let Some(&joint) = self.static_joints.get(slot).and_then(|list| list.last()) {
            if self.destroy_joint(joint).is_err() {
                self.static_joints[slot].pop();
            }
        }
    }

    /// Whether two shapes belong to bodies that share a joint which keeps
    /// them from colliding.
    pub(crate) fn joined_apart(&self, a: &shape::Ref, b: &shape::Ref) -> bool {
        let (rigid, other) = if a.is_static() { (b, a) } else { (a, b) };
        if rigid.is_static() {
            return false;
        }
        let Some(record) = self.bodies.get(rigid.rigid.index as usize) else {
            return false;
        };
        record.joints.iter().any(|&joint| {
            self.joints.find(joint).is_some_and(|found| {
                let definition = &found.definition;
                !definition.collide
                    && (Self::shape_of(other, definition.body_a)
                        || Self::shape_of(other, definition.body_b))
            })
        })
    }

    /// Wakes the rigid bodies that are joined to a kinematic body that is
    /// moving.
    pub(crate) fn wake_kinematic_joints(&mut self) {
        for position in 0..self.static_bodies.handles().len() {
            let handle = self.static_bodies.handles()[position];
            let body = self.static_bodies.at(handle);
            let index = handle.index as usize;
            if !body.kinematic() || !body.moving() || index >= self.static_joints.len() {
                continue;
            }
            for place in 0..self.static_joints[index].len() {
                let joint = self.static_joints[index][place];
                let first = self.joints.find(joint).map(|found| found.definition.body_a);
                if let Some(Body::Rigid(rigid)) = first {
                    self.wake_set_of_slot(rigid.index);
                }
            }
        }
    }

    /// The index among the active bodies of a rigid body that is awake.
    fn active_index(&self, body: RigidHandle) -> Option<u32> {
        let record = self.bodies.get(body.index as usize)?;
        (record.set == AWAKE_SET).then(|| self.body_local[body.index as usize])
    }

    /// Prepares the joints whose rigid bodies are awake for the solver into
    /// `sims`, in the order of their slots, for substeps of `h` seconds.
    /// The index of each awake body among the active bodies has to be
    /// known.
    pub(crate) fn prepare_joints(&self, sims: &mut Vec<Sim>, h: f32) {
        sims.clear();
        if self.joints.is_empty() {
            return;
        }
        let mut order: Vec<joint::Handle> = self.joints.handles().to_vec();
        order.sort_unstable_by_key(|handle| handle.index);
        for handle in order {
            let record = self.joints.at(handle);
            let Body::Rigid(first) = record.definition.body_a else {
                continue;
            };
            let Some(active_a) = self.active_index(first) else {
                continue;
            };
            let (source_b, b_static) = match record.definition.body_b {
                Body::Static(second) => (second.index, true),
                Body::Rigid(second) => match self.active_index(second) {
                    Some(active) => (active, false),
                    None => continue,
                },
            };
            let (Some(a), Some(b)) = (
                self.joint_pose(record.definition.body_a),
                self.joint_pose(record.definition.body_b),
            ) else {
                continue;
            };
            let mut sim = Sim::new(handle, record, &a, &b, h);
            sim.active_a = active_a;
            sim.source_b = source_b;
            sim.b_static = b_static;
            sims.push(sim);
        }
    }

    /// Keeps what the solver left of the joints it solved.
    pub(crate) fn store_joints(&mut self, sims: &[Sim]) {
        for sim in sims {
            if let Some(record) = self.joints.find_mut(sim.joint) {
                record.impulses = sim.impulses;
                record.turning = sim.angular_impulse();
            }
        }
    }
}
