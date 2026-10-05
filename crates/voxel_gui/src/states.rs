//! Keeping the state of many widgets across rebuilds without a field for each.
//!
//! Widgets that remember something (whether a combo is open, the text being
//! typed into a drag value, the selection of a log) keep it in a shared handle
//! the caller owns. A panel that shows a variable number of them keeps a
//! [`States`] and asks it for the handle of the widget it is about to build.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::input::FocusId;

/// A state shared between the caller and the widget it belongs to.
pub type Shared<T> = Rc<RefCell<T>>;

/// A map from widget names to their states, created on first use.
pub struct States<T> {
    /// The states by name.
    map: RefCell<HashMap<FocusId, Shared<T>>>,
}

impl<T: Default> States<T> {
    /// A map holding nothing.
    pub fn new() -> Self {
        Self {
            map: RefCell::new(HashMap::new()),
        }
    }

    /// The state of the widget named `id`, created with its default the first
    /// time.
    pub fn get(&self, id: FocusId) -> Shared<T> {
        self.map
            .borrow_mut()
            .entry(id)
            .or_insert_with(|| Rc::new(RefCell::new(T::default())))
            .clone()
    }

    /// Forgets the state of a widget.
    pub fn remove(&self, id: FocusId) {
        self.map.borrow_mut().remove(&id);
    }

    /// Forgets every state.
    pub fn clear(&self) {
        self.map.borrow_mut().clear();
    }

    /// How many states are kept.
    pub fn len(&self) -> usize {
        self.map.borrow().len()
    }

    /// Whether no state is kept.
    pub fn is_empty(&self) -> bool {
        self.map.borrow().is_empty()
    }
}

impl<T: Default> Default for States<T> {
    /// A map holding nothing.
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The same name gives the same state and a new name a fresh one.
    #[test]
    fn states_are_shared_by_name() {
        let states: States<u32> = States::new();
        let first = states.get(FocusId::named("a"));
        *first.borrow_mut() = 7;
        assert_eq!(*states.get(FocusId::named("a")).borrow(), 7);
        assert_eq!(*states.get(FocusId::named("b")).borrow(), 0);
        assert_eq!(states.len(), 2);
        states.remove(FocusId::named("a"));
        assert_eq!(*states.get(FocusId::named("a")).borrow(), 0);
        states.clear();
        assert!(states.is_empty());
    }
}
