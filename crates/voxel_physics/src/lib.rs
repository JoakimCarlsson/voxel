//! Bodies, broadphase, contacts, solver, islands and CCD.
//!
//! The collision layer is the self-contained part ported from the C++
//! `engine/physics`: the [`shape`], [`material`] and [`body`] types, the
//! box-box narrowphase, the dynamic AABB tree and broadphase, ray and shape
//! casts against single boxes, and the public settings, statistics, query and
//! event types. The contact layer sits on top of it: [`contact::Contact`] with
//! its cache and recycling, the persistent [`contact::Graph`], contact storage
//! in [`contact::Table`], and the soft step [`solver::Solver`] with its scalar
//! and wide bundle kernels.
//!
//! [`World`] steps them: persistent islands, sleeping sets, kinematic static
//! bodies, contact events, continuous collision and the spatial queries. Its
//! step is a sequence of phase functions that keep the block structure of the
//! C++ phases that run on a thread pool, merged in block order, on the task
//! pool when `worker_threads` allows, with a result that does not depend on
//! the thread count.
//!
//! Every float expression keeps the operand order and association of the C++
//! source and never fuses a multiply with an add, so results match the C++
//! engine built with `-ffp-contract=off` bit for bit.
//!
//! # Naming
//!
//! No item repeats the name of its module or of this crate, as in the standard
//! library, and the module tree is the public path of every item: `body::Rigid`
//! and `body::Static` (handles `body::RigidHandle` and `body::StaticHandle`),
//! `shape::Cuboid`, `material::Material`, `contact::Event`, `solver::Solver`
//! and `world::Stats`. Only [`World`] is re-exported at the crate root. The
//! oriented box is `shape::Cuboid` because `Box` would shadow the standard type.

pub mod body;
pub mod collision;
pub mod contact;
pub mod lane;
pub mod material;
mod parallel;
pub mod profile;
pub mod settings;
pub mod shape;
pub mod solver;
pub mod world;

pub use world::World;
