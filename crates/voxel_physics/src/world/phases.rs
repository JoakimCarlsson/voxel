//! The phases of a step, each an `impl World` block over the world's
//! state.

mod broad_phase;
mod contacts;
mod continuous;
mod events;
mod islands;
mod joints;
pub(crate) mod pairs;
mod sleep;

pub(crate) use broad_phase::{BodyProxies, destroy_proxies};
