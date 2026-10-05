//! Particles: the batch built from a frame, its GPU layouts and the passes
//! that light and draw it.
//!
//! The batch sorts the simulated particles far to near, caps them at a render
//! limit, packs them beside one record per style and one per field, and splats
//! the self-shadowing smoke into a coarse density volume. A compute pass lights
//! each particle once as an order-one spherical harmonic; raster passes expand
//! each particle into a quad and blend it into an image of premultiplied
//! radiance and transmittance, one for the scene layer and one for the sharp
//! layer drawn after antialiasing.
//!
//! Modules:
//!
//! - `gpu`: the layouts the shaders read
//! - `batch`: building a batch from a frame
//! - `pass`: the pipelines and buffers that draw a batch

mod batch;
mod gpu;
mod pass;

pub use batch::{ParticleBatch, ParticleVolume};
pub use pass::ParticlePass;
