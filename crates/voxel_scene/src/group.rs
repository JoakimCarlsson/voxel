//! The groups of a scene: names in sorted order, each with its members sorted
//! by entity index.

use voxel_slot::Handle;

/// Every group and its members.
#[derive(Clone, Debug, Default)]
pub(crate) struct Groups {
    /// The names, sorted.
    pub(crate) names: Vec<String>,
    /// The members of each group, sorted by entity index.
    pub(crate) members: Vec<Vec<Handle>>,
}

impl Groups {
    /// The position of a group in the sorted list, or the length when absent.
    pub(crate) fn find(&self, group: &str) -> usize {
        let position = self.names.partition_point(|name| name.as_str() < group);
        match self.names.get(position) {
            Some(name) if name == group => position,
            _ => self.names.len(),
        }
    }

    /// Adds an entity to a group, creating the group when needed.
    pub(crate) fn join(&mut self, entity: Handle, group: &str) {
        let position = self.names.partition_point(|name| name.as_str() < group);
        if self.names.get(position).is_none_or(|name| name != group) {
            self.names.insert(position, group.to_owned());
            self.members.insert(position, Vec::new());
        }
        if let Some(members) = self.members.get_mut(position) {
            let at = members.partition_point(|member| member.index < entity.index);
            members.insert(at, entity);
        }
    }

    /// Removes an entity from a group, dropping the group when it empties.
    pub(crate) fn leave(&mut self, entity: Handle, group: &str) {
        let index = self.find(group);
        if index == self.names.len() {
            return;
        }
        if let Some(members) = self.members.get_mut(index) {
            members.retain(|member| *member != entity);
            if members.is_empty() {
                self.names.remove(index);
                self.members.remove(index);
            }
        }
    }
}
