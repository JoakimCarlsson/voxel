//! The entity world: the hierarchy, groups, activity, destroy queue and global
//! transforms of one scene.

use voxel_math::Transform;
use voxel_slot::{Handle, SlotMap};

use crate::error::Error;
use crate::group::Groups;
use crate::transform::{Cache, Resolved, Stats};

/// How a new entity starts.
#[derive(Clone, Debug)]
pub struct Config {
    /// The name; never empty.
    pub name: String,
    /// The transform relative to the parent.
    pub transform: Transform,
    /// The parent, invalid for a root.
    pub parent: Handle,
    /// Whether the entity itself is active.
    pub active: bool,
}

/// One entity.
#[derive(Clone, Debug)]
pub struct Entity {
    /// The name.
    pub name: String,
    /// The transform relative to the parent.
    pub transform: Transform,
    /// The parent, invalid for a root.
    pub parent: Handle,
    /// The children in the order they were attached.
    pub children: Vec<Handle>,
    /// The groups the entity belongs to, sorted.
    pub groups: Vec<String>,
    /// Whether the entity itself is active.
    pub active: bool,
    /// Whether the entity and all its ancestors are active.
    pub active_in_hierarchy: bool,
}

/// A change of an entity's activity in the hierarchy, which the owner of its
/// components applies and records.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Effect {
    /// The entity.
    pub entity: Handle,
    /// Whether it is now active in the hierarchy.
    pub active: bool,
}

/// The entities of one scene.
#[derive(Default)]
pub struct World {
    /// The entities.
    entities: SlotMap<Entity>,
    /// The cached global transforms.
    cache: Cache,
    /// The entities whose subtrees wait to be written to their consumers.
    dirty_roots: Vec<Handle>,
    /// The groups.
    groups: Groups,
    /// The entities queued for destruction.
    destroy_queue: Vec<Handle>,
    /// The activity changes since they were last taken.
    effects: Vec<Effect>,
    /// The entities whose records changed since they were last taken.
    touched: Vec<Handle>,
    /// The dirty roots seen since the stats were last published.
    dirty_roots_seen: usize,
    /// The transforms marked stale since the stats were last published.
    invalidated: u64,
    /// The transforms recomputed since the stats were last published.
    resolved: u64,
    /// The transforms written since the stats were last published.
    synchronized: u64,
    /// Bumped when entities are created or removed.
    live_revision: u64,
    /// Bumped when a group is created, emptied or changes members.
    group_revision: u64,
    /// Bumped when the destroy queue changes.
    queue_revision: u64,
}

impl World {
    /// Creates an empty world.
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether a handle names a live entity.
    pub fn contains(&self, handle: Handle) -> bool {
        self.entities.contains(handle)
    }

    /// The entity a handle names.
    pub fn get(&self, handle: Handle) -> Option<&Entity> {
        self.entities.get(handle)
    }

    /// The live entities in the container's order.
    pub fn handles(&self) -> &[Handle] {
        self.entities.handles()
    }

    /// The entity a handle names, or the refusal for a dead one.
    fn at(&self, handle: Handle) -> Result<&Entity, Error> {
        self.entities.get(handle).ok_or(Error::NotLive)
    }

    /// The entity a handle names, mutably, or the refusal for a dead one.
    fn at_mut(&mut self, handle: Handle) -> Result<&mut Entity, Error> {
        self.entities.get_mut(handle).ok_or(Error::NotLive)
    }

    /// Records that an entity's record changed.
    fn touch(&mut self, handle: Handle) {
        self.touched.push(handle);
    }

    /// Whether the parent of an entity is active in the hierarchy; true for a root.
    fn parent_active(&self, parent: Handle) -> bool {
        !parent.is_valid()
            || self
                .entities
                .get(parent)
                .is_some_and(|value| value.active_in_hierarchy)
    }

    /// Creates an entity under a parent and settles its activity. The caller
    /// knows the new record and the parent's new child, so neither is reported
    /// as changed; an activity change is.
    pub fn create(&mut self, config: Config) -> Result<Handle, Error> {
        if config.parent.is_valid() && !self.entities.contains(config.parent) {
            return Err(Error::ParentNotLive);
        }
        if config.name.is_empty() {
            return Err(Error::EmptyName);
        }
        let parent = config.parent;
        let handle = self.entities.insert(Entity {
            name: config.name,
            transform: config.transform,
            parent,
            children: Vec::new(),
            groups: Vec::new(),
            active: config.active,
            active_in_hierarchy: config.active,
        });
        self.cache.add(handle);
        self.live_revision += 1;
        if parent.is_valid()
            && let Some(value) = self.entities.get_mut(parent)
        {
            value.children.push(handle);
        }
        let parent_active = self.parent_active(parent);
        self.refresh_active(handle, parent_active);
        Ok(handle)
    }

    /// Removes an entity whose children and components are already gone.
    pub fn remove(&mut self, handle: Handle) -> Result<(), Error> {
        self.at(handle)?;
        self.leave_all_groups(handle);
        let parent = self.at(handle)?.parent;
        if parent.is_valid() {
            if let Some(value) = self.entities.get_mut(parent) {
                value.children.retain(|child| *child != handle);
            }
            self.touch(parent);
        }
        self.cache.remove(handle);
        self.entities.remove(handle);
        self.live_revision += 1;
        Ok(())
    }

    /// Renames an entity.
    pub fn set_name(&mut self, handle: Handle, name: String) -> Result<(), Error> {
        if name.is_empty() {
            return Err(Error::EmptyName);
        }
        self.at_mut(handle)?.name = name;
        self.touch(handle);
        Ok(())
    }

    /// Sets the local transform of an entity and marks its subtree for synchronisation.
    pub fn set_transform(&mut self, handle: Handle, transform: Transform) -> Result<(), Error> {
        self.at_mut(handle)?.transform = transform;
        self.invalidate(handle);
        Ok(())
    }

    /// Sets the transform of an entity so that its global transform becomes
    /// `global`, and returns the local transform it now has.
    pub fn set_global_transform(
        &mut self,
        handle: Handle,
        global: Transform,
    ) -> Result<Transform, Error> {
        let parent = self.at(handle)?.parent;
        let local = if parent.is_valid() {
            self.global_transform(parent)?
                .inverse_orthonormal()
                .compose(&global)
        } else {
            global
        };
        self.set_transform(handle, local)?;
        Ok(local)
    }

    /// The global transform of an entity, resolving stale ancestors on the way.
    pub fn global_transform(&mut self, handle: Handle) -> Result<Transform, Error> {
        self.at(handle)?;
        Ok(self.resolve_global(handle))
    }

    /// The global transform of a live entity; the identity for any other.
    pub fn resolve_global(&mut self, entity: Handle) -> Transform {
        let Some(slot) = self.cache.find(entity).copied() else {
            return Transform::IDENTITY;
        };
        let Some(value) = self.entities.get(entity) else {
            return Transform::IDENTITY;
        };
        if !slot.stale {
            return slot.global;
        }
        let (parent, local) = (value.parent, value.transform);
        let global = if parent.is_valid() {
            self.resolve_global(parent).compose(&local)
        } else {
            local
        };
        if let Some(target) = self.cache.find_mut(entity) {
            target.global = global;
            target.stale = false;
        }
        self.resolved += 1;
        global
    }

    /// Marks an entity and its descendants stale and pending synchronisation.
    fn mark_subtree(&mut self, entity: Handle) {
        let Some(count) = self.entities.get(entity).map(|value| value.children.len()) else {
            return;
        };
        let Some(slot) = self.cache.find_mut(entity) else {
            return;
        };
        slot.stale = true;
        slot.pending = true;
        self.invalidated += 1;
        for position in 0..count {
            if let Some(child) = self.child_at(entity, position) {
                self.mark_subtree(child);
            }
        }
    }

    /// The child of an entity at a position.
    fn child_at(&self, entity: Handle, position: usize) -> Option<Handle> {
        self.entities
            .get(entity)
            .and_then(|value| value.children.get(position))
            .copied()
    }

    /// Marks an entity's subtree stale and queues the entity as a dirty root
    /// unless it is already pending.
    fn invalidate(&mut self, entity: Handle) {
        let Some(slot) = self.cache.find(entity) else {
            return;
        };
        if !slot.pending {
            self.dirty_roots.push(entity);
        }
        self.mark_subtree(entity);
    }

    /// Resolves an entity and its descendants in depth-first order, clearing
    /// their pending flags and listing what to write to their consumers.
    fn synchronize_subtree(&mut self, entity: Handle, out: &mut Vec<Resolved>) {
        let Some(count) = self.entities.get(entity).map(|value| value.children.len()) else {
            return;
        };
        let global = self.resolve_global(entity);
        out.push(Resolved { entity, global });
        self.synchronized += 1;
        if let Some(slot) = self.cache.find_mut(entity) {
            slot.pending = false;
        }
        for position in 0..count {
            if let Some(child) = self.child_at(entity, position) {
                self.synchronize_subtree(child, out);
            }
        }
    }

    /// Synchronises every subtree queued as a dirty root, in entity index
    /// order, and lists what to write to the consumers.
    pub fn resolve_transforms(&mut self) -> Vec<Resolved> {
        let mut out = Vec::new();
        if self.dirty_roots.is_empty() {
            return out;
        }
        let mut roots = std::mem::take(&mut self.dirty_roots);
        roots.sort_by_key(|root| root.index);
        self.dirty_roots_seen += roots.len();
        for root in roots {
            if self.cache.find(root).is_some_and(|slot| slot.pending) {
                self.synchronize_subtree(root, &mut out);
            }
        }
        out
    }

    /// Takes the counters gathered since the last call and resets them.
    pub fn publish_stats(&mut self) -> Stats {
        let stats = Stats {
            dirty: self.dirty_roots_seen,
            invalidated: self.invalidated,
            resolved: self.resolved,
            synchronized: self.synchronized,
        };
        self.dirty_roots_seen = 0;
        self.invalidated = 0;
        self.resolved = 0;
        self.synchronized = 0;
        stats
    }

    /// Lists an entity and its descendants with the global transforms derived
    /// from `global`, the global transform of the entity.
    pub fn render_subtree(&self, entity: Handle, global: Transform) -> Vec<Resolved> {
        let mut out = Vec::new();
        self.collect_render_subtree(entity, global, &mut out);
        out
    }

    /// Appends an entity and its descendants in depth-first order.
    fn collect_render_subtree(&self, entity: Handle, global: Transform, out: &mut Vec<Resolved>) {
        let Some(value) = self.entities.get(entity) else {
            return;
        };
        out.push(Resolved { entity, global });
        for &child in &value.children {
            if let Some(child_value) = self.entities.get(child) {
                self.collect_render_subtree(child, global.compose(&child_value.transform), out);
            }
        }
    }

    /// Makes the global transform of an entity `global` as a simulated body
    /// moved it, and lists the subtree to write to its consumers along with the
    /// local transform the entity now has.
    pub fn apply_body_pose(
        &mut self,
        owner: Handle,
        global: Transform,
    ) -> Result<(Vec<Resolved>, Transform), Error> {
        let parent = self.at(owner)?.parent;
        let local = if parent.is_valid() {
            self.resolve_global(parent)
                .inverse_orthonormal()
                .compose(&global)
        } else {
            global
        };
        self.at_mut(owner)?.transform = local;
        self.mark_subtree(owner);
        if let Some(slot) = self.cache.find_mut(owner) {
            slot.global = global;
            slot.stale = false;
        }
        let mut out = Vec::new();
        self.synchronize_subtree(owner, &mut out);
        Ok((out, local))
    }

    /// Recomputes activity in the hierarchy for an entity and its descendants,
    /// reporting each change before those of its children.
    fn refresh_active(&mut self, entity: Handle, parent_active: bool) {
        let Some(value) = self.entities.get_mut(entity) else {
            return;
        };
        let active = parent_active && value.active;
        if value.active_in_hierarchy == active {
            return;
        }
        value.active_in_hierarchy = active;
        let count = value.children.len();
        self.touch(entity);
        self.effects.push(Effect { entity, active });
        for position in 0..count {
            if let Some(child) = self.child_at(entity, position) {
                self.refresh_active(child, active);
            }
        }
    }

    /// Moves an entity under a parent, keeping its global transform when asked.
    pub fn reparent(
        &mut self,
        handle: Handle,
        parent: Handle,
        keep_global: bool,
    ) -> Result<(), Error> {
        if handle == parent || (parent.is_valid() && !self.contains(parent)) {
            return Err(Error::ParentInvalid);
        }
        let mut ancestor = parent;
        while ancestor.is_valid() {
            if ancestor == handle {
                return Err(Error::Cycle);
            }
            ancestor = self.at(ancestor)?.parent;
        }
        self.at(handle)?;
        let global = self.global_transform(handle)?;
        let previous = self.at(handle)?.parent;
        if previous.is_valid() {
            if let Some(value) = self.entities.get_mut(previous) {
                value.children.retain(|child| *child != handle);
            }
            self.touch(previous);
        }
        self.at_mut(handle)?.parent = parent;
        if parent.is_valid() {
            if let Some(value) = self.entities.get_mut(parent) {
                value.children.push(handle);
            }
            self.touch(parent);
        }
        self.touch(handle);
        let parent_active = self.parent_active(parent);
        self.refresh_active(handle, parent_active);
        if keep_global {
            self.set_global_transform(handle, global).map(|_| ())
        } else {
            let local = self.at(handle)?.transform;
            self.set_transform(handle, local)
        }
    }

    /// Sets whether an entity itself is active.
    pub fn set_active(&mut self, handle: Handle, active: bool) -> Result<(), Error> {
        let value = self.at_mut(handle)?;
        if value.active == active {
            return Ok(());
        }
        value.active = active;
        let parent = value.parent;
        self.touch(handle);
        let parent_active = self.parent_active(parent);
        self.refresh_active(handle, parent_active);
        Ok(())
    }

    /// Adds an entity to a group, creating the group when needed.
    pub fn join_group(&mut self, entity: Handle, group: &str) -> Result<(), Error> {
        if group.is_empty() {
            return Err(Error::EmptyGroup);
        }
        let value = self.at_mut(entity)?;
        let position = value.groups.partition_point(|name| name.as_str() < group);
        if value.groups.get(position).is_some_and(|name| name == group) {
            return Ok(());
        }
        value.groups.insert(position, group.to_owned());
        self.touch(entity);
        self.groups.join(entity, group);
        self.group_revision += 1;
        Ok(())
    }

    /// Removes an entity from a group.
    pub fn leave_group(&mut self, entity: Handle, group: &str) -> Result<(), Error> {
        let value = self.at_mut(entity)?;
        let position = value.groups.partition_point(|name| name.as_str() < group);
        if value.groups.get(position).is_none_or(|name| name != group) {
            return Ok(());
        }
        value.groups.remove(position);
        self.touch(entity);
        self.groups.leave(entity, group);
        self.group_revision += 1;
        Ok(())
    }

    /// Removes an entity from every group, dropping groups left empty.
    fn leave_all_groups(&mut self, entity: Handle) {
        let Some(value) = self.entities.get_mut(entity) else {
            return;
        };
        let groups = std::mem::take(&mut value.groups);
        if groups.is_empty() {
            return;
        }
        self.touch(entity);
        for group in &groups {
            self.groups.leave(entity, group);
        }
        self.group_revision += 1;
    }

    /// Copies the groups and activity of one entity to another.
    pub fn inherit_state(&mut self, source: Handle, target: Handle) -> Result<(), Error> {
        if source == target || !self.contains(source) {
            return Ok(());
        }
        let (groups, active) = {
            let value = self.at(source)?;
            (value.groups.clone(), value.active_in_hierarchy)
        };
        for group in &groups {
            self.join_group(target, group)?;
        }
        self.at_mut(target)?.active = active;
        self.touch(target);
        self.refresh_active(target, true);
        Ok(())
    }

    /// The members of a group sorted by entity index; empty when there is none.
    pub fn group_members(&self, group: &str) -> &[Handle] {
        let index = self.groups.find(group);
        self.groups.members.get(index).map_or(&[], Vec::as_slice)
    }

    /// The group names, sorted.
    pub fn group_names(&self) -> &[String] {
        &self.groups.names
    }

    /// The entities that have no parent, in the container's order.
    fn roots(&self) -> Vec<Handle> {
        self.entities
            .handles()
            .iter()
            .copied()
            .filter(|&handle| {
                self.entities
                    .get(handle)
                    .is_some_and(|value| !value.parent.is_valid())
            })
            .collect()
    }

    /// Finds an entity by a path of names below a root; the roots when `root`
    /// is invalid.
    pub fn find(&self, root: Handle, path: &str) -> Result<Handle, Error> {
        let mut current = root;
        let mut rest = path;
        while !rest.is_empty() {
            let (part, tail) = match rest.split_once('/') {
                Some((part, tail)) => (part, Some(tail)),
                None => (rest, None),
            };
            if part.is_empty() {
                return Ok(Handle::default());
            }
            let candidates = if current.is_valid() {
                self.at(current)?.children.clone()
            } else {
                self.roots()
            };
            let mut found = Handle::default();
            for child in candidates {
                if self.at(child)?.name == part {
                    found = child;
                    break;
                }
            }
            if !found.is_valid() {
                return Ok(Handle::default());
            }
            current = found;
            rest = tail.unwrap_or("");
        }
        Ok(current)
    }

    /// Queues an entity for destruction; false when it was already queued.
    pub fn queue_destroy(&mut self, handle: Handle) -> Result<bool, Error> {
        self.at(handle)?;
        if self.destroy_queue.contains(&handle) {
            return Ok(false);
        }
        self.destroy_queue.push(handle);
        self.queue_revision += 1;
        Ok(true)
    }

    /// Whether an entity is queued for destruction.
    pub fn is_destroy_queued(&self, handle: Handle) -> bool {
        handle.is_valid() && self.destroy_queue.contains(&handle)
    }

    /// The queued entities in the order they were queued.
    pub fn destroy_queue(&self) -> &[Handle] {
        &self.destroy_queue
    }

    /// Empties the destroy queue and returns its entities sorted by index.
    pub fn take_destroy_queue(&mut self) -> Vec<Handle> {
        let mut pending = std::mem::take(&mut self.destroy_queue);
        self.queue_revision += 1;
        pending.sort_by_key(|handle| handle.index);
        pending
    }

    /// Takes the activity changes since the last call.
    pub fn take_effects(&mut self) -> Vec<Effect> {
        std::mem::take(&mut self.effects)
    }

    /// Takes the entities whose records changed since the last call, without
    /// repeats, in the order they first changed.
    pub fn take_touched(&mut self) -> Vec<Handle> {
        let touched = std::mem::take(&mut self.touched);
        let mut unique: Vec<Handle> = Vec::with_capacity(touched.len());
        for handle in touched {
            if !unique.contains(&handle) {
                unique.push(handle);
            }
        }
        unique
    }

    /// The revision of the live list.
    pub const fn live_revision(&self) -> u64 {
        self.live_revision
    }

    /// The revision of the groups.
    pub const fn group_revision(&self) -> u64 {
        self.group_revision
    }

    /// The revision of the destroy queue.
    pub const fn queue_revision(&self) -> u64 {
        self.queue_revision
    }
}
