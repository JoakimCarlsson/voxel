//! The world renderer: voxel grids raymarched on the GPU into a G-buffer,
//! lit, shadowed, denoised, composited and tone mapped into a target.
//!
//! The frame follows the renderer's pass structure. A raster pass draws
//! each grid's bounding box and traces primary rays into the G-buffer. Compute
//! passes then light the surfaces without noise at full resolution, trace one
//! jittered shadow ray per light and two ambient rays per half resolution
//! pixel, which gather the sky's light from a volume around the camera,
//! accumulate and filter that visibility, composite the HDR
//! image, anti-alias it temporally, meter its exposure and build the bloom
//! pyramid. A raster pass tone maps into the target. One frame is in flight.
//!
//! Modules:
//!
//! - `renderer`: the renderer and its frame
//! - `frame_buffers`: the buffers of group 0 and their upload
//! - `pipelines`: the compute and render pipelines
//! - `bindings`: the bind groups over the targets
//! - `clouds`: the cloud noise and weather map
//! - `volume`: the world volume of grid ids and its build passes
//! - `sky_volume`: the sky light volume and the pass that updates it
//! - `culling`: which grids the primary pass draws
//! - `foliage`: the pass that draws foliage patches into the G-buffer
//! - `water`: the pass that draws water surfaces for the composite to shade
//! - `debug`: the pass that draws debug lines
//! - `profile`: GPU zones and ray counters
//! - `grow_buffer`: storage buffers that grow
//! - `scatter`: the pass that puts the packed voxels of an upload in place
//! - `particles`: the particle batch and its passes
//! - `layout`: bind group layout entries
//! - `shader`: shader sources

mod bindings;
mod clouds;
mod culling;
mod debug;
mod foliage;
mod frame_buffers;
mod grow_buffer;
mod layout;
mod particles;
mod pipelines;
mod profile;
mod renderer;
mod scatter;
mod shader;
mod sky_volume;
mod volume;
mod water;

pub use particles::ParticleVolume;
pub use profile::{GpuCounter, GpuProfile, GpuZone};
pub use renderer::{RecordedFrame, WorldRenderer};

/// What a scoped thread ended with. A panic of the thread is carried on in
/// the calling one.
fn joined<T>(thread: std::thread::ScopedJoinHandle<'_, T>) -> T {
    match thread.join() {
        Ok(value) => value,
        Err(panic) => std::panic::resume_unwind(panic),
    }
}
