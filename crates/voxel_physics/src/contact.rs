//! Contacts: the persistent record of a pair of shapes, its storage and edge
//! lists, the constraint graph, per-contact narrowphase refresh and recycling,
//! and contact events.
//!
//! The graph, the recycling data and the events keep short names inside their
//! own modules and are used as `graph::Bodies`, `graph::Slot`,
//! `recycle::Poses` and `events::Block`; the headline types are re-exported
//! here as [`Graph`], [`Table`], [`Cache`], [`Event`] and [`Phase`], and none
//! repeats the name `contact`.

pub mod events;
pub mod graph;
mod record;
pub mod recycle;
mod table;
mod update;

pub use events::{Event, Impact, Phase};
pub use graph::Graph;
pub use record::{
    AWAKE_SET, Cache, Contact, DISABLED_SET, FrictionImpulses, MAX_RECYCLED_STEPS, MAX_SIBLINGS,
    MIN_FRICTION_WEIGHT, NULL_LINK, Softness, SoftnessParams, make_softness,
};
pub use table::{EdgeSide, ProxyPair, RigidEdgeLists, Table, list_remove};
pub use update::{mix_materials, refresh_manifold};
