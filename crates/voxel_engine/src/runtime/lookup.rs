//! Finding the behaviours of a scene.

use std::any::Any;

use voxel_document::Guid;
use voxel_slot::Handle;

use super::Runtime;
use crate::behavior::{Behavior, BehaviorId};
use crate::error::{EngineError, EngineResult};

impl Runtime {
    /// The id of the behaviour implementing a component.
    pub fn behavior_id(&self, component: Guid) -> Option<BehaviorId> {
        self.book
            .borrow()
            .find_component((component.high, component.low))
            .filter(|&id| self.slot(id).is_some_and(|slot| !slot.dropped))
    }

    /// The ids of the behaviours of a component type on an entity, in execution
    /// order.
    pub fn behavior_ids(&self, entity: Handle, kind: &str) -> Vec<BehaviorId> {
        self.book
            .borrow()
            .find(entity, kind)
            .into_iter()
            .filter(|&id| self.slot(id).is_some_and(|slot| !slot.dropped))
            .collect()
    }

    /// The id of the only behaviour of a component type on an entity; none when
    /// there is none.
    ///
    /// # Errors
    ///
    /// When the entity has several of that type: use [`Runtime::behavior_ids`]
    /// or a component reference.
    pub fn behavior_id_on(&self, entity: Handle, kind: &str) -> EngineResult<Option<BehaviorId>> {
        let found = self.behavior_ids(entity, kind);
        if found.len() > 1 {
            return Err(EngineError::new(format!(
                "several {kind} behaviours are on this entity; use behavior_ids"
            )));
        }
        Ok(found.first().copied())
    }

    /// The behaviour with an id. A behaviour whose callback is running is not
    /// found.
    pub fn behavior(&self, id: BehaviorId) -> Option<&dyn Behavior> {
        self.slot(id)?.behavior.as_deref()
    }

    /// The behaviour with an id, mutably.
    pub fn behavior_mut(&mut self, id: BehaviorId) -> Option<&mut dyn Behavior> {
        self.slot_mut(id)?.behavior.as_deref_mut()
    }

    /// The behaviour with an id as the type that implements it; none when it is
    /// of another type.
    pub fn behavior_as<T: Behavior>(&self, id: BehaviorId) -> Option<&T> {
        let behavior: &dyn Any = self.behavior(id)?;
        behavior.downcast_ref()
    }

    /// The behaviour with an id as the type that implements it, mutably.
    pub fn behavior_as_mut<T: Behavior>(&mut self, id: BehaviorId) -> Option<&mut T> {
        let behavior: &mut dyn Any = self.behavior_mut(id)?;
        behavior.downcast_mut()
    }

    /// The behaviour implementing a component.
    pub fn find_behavior(&self, component: Guid) -> Option<&dyn Behavior> {
        self.behavior(self.behavior_id(component)?)
    }

    /// The only behaviour of a component type on an entity.
    ///
    /// # Errors
    ///
    /// When the entity has several of that type.
    pub fn find_behavior_on(
        &self,
        entity: Handle,
        kind: &str,
    ) -> EngineResult<Option<&dyn Behavior>> {
        Ok(self
            .behavior_id_on(entity, kind)?
            .and_then(|id| self.behavior(id)))
    }

    /// Every behaviour of a component type on an entity.
    pub fn find_behaviors(&self, entity: Handle, kind: &str) -> Vec<&dyn Behavior> {
        self.behavior_ids(entity, kind)
            .into_iter()
            .filter_map(|id| self.behavior(id))
            .collect()
    }
}
