//! Profiling a run: the capture a `--profile` run records, the GPU results the
//! renderer hands back, and the per-frame counters of every subsystem.
//!
//! The allocation counters of the engine, which replaced the global
//! `operator new`, are not recorded: counting allocations needs a global
//! allocator, which takes `unsafe` code the engine's crates deny. The memory
//! counters report the resident set of the process and the memory of the GPU
//! device.

use std::sync::Arc;

use voxel_core::Zone;
use voxel_diagnostic::{Counter, FrameProfiler, active, model, names};
use voxel_render::Renderer;
use voxel_render::frame::{RenderFrame, VoxelMemory};
use voxel_ui::Handle as Control;
use voxel_ui::World as ControlWorld;

use crate::Scene;

/// Bytes in a megabyte, the unit memory counters use.
const BYTES_PER_MEGABYTE: f64 = 1024.0 * 1024.0;

/// What the interface drew in a frame.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct DrawStats {
    /// Draw commands.
    pub commands: usize,
    /// Vertices.
    pub vertices: usize,
}

/// Per-frame values the counters need that the scene does not hold.
#[derive(Clone, Copy, Debug, Default)]
pub struct FrameCounts {
    /// Entities waiting in the destroy queue.
    pub queued_entities: usize,
    /// Changes in the scene's log.
    pub recent_changes: usize,
    /// Fixed steps the frame ran.
    pub physics_steps: u32,
    /// What the interface drew, none when it does not draw.
    pub interface_draw: Option<DrawStats>,
}

/// The capture a profiled run records, bound as the active profiler for the
/// session's length. A run without a capture path owns none.
pub struct ProfilerSession {
    /// The recorder, when the run is profiled.
    profiler: Option<Arc<FrameProfiler>>,
}

impl ProfilerSession {
    /// Starts a capture at `output`, or none when the path is empty.
    ///
    /// # Errors
    ///
    /// The reason the capture file cannot be created.
    pub fn start(output: &std::path::Path) -> Result<Self, String> {
        if output.as_os_str().is_empty() {
            return Ok(Self { profiler: None });
        }
        let profiler = Arc::new(FrameProfiler::create(output)?);
        active::set_active(Some(profiler.clone()));
        Ok(Self {
            profiler: Some(profiler),
        })
    }

    /// Opens the startup frame when profiling.
    pub fn begin_startup(&self) {
        if let Some(profiler) = &self.profiler {
            profiler.begin_startup();
        }
    }

    /// Opens a frame when profiling.
    pub fn begin_frame(&self, index: u64, warmup: bool) {
        if let Some(profiler) = &self.profiler {
            profiler.begin_frame(index, warmup);
        }
    }

    /// Closes the open frame when profiling.
    pub fn end_frame(&self) {
        if let Some(profiler) = &self.profiler {
            profiler.end_frame();
        }
    }

    /// Collects the GPU results still outstanding and closes the capture when
    /// profiling.
    pub fn finish(&self, renderer: &mut Renderer) {
        if let Some(profiler) = &self.profiler {
            renderer.finish_profile();
            collect_gpu_profiles(renderer);
            profiler.finish();
        }
    }
}

impl Drop for ProfilerSession {
    /// Unbinds the profiler.
    fn drop(&mut self) {
        if let Some(profiler) = self.profiler.take() {
            profiler.finish();
            active::release(&profiler);
            active::set_active(None);
        }
    }
}

/// Records a counter when a frame is being profiled.
fn counter(name: &str, value: f64) {
    active::counter(names::intern(name), value);
}

/// Hands the GPU zones and counters the renderer has read back to the recorder.
pub fn collect_gpu_profiles(renderer: &mut Renderer) {
    while let Some(profile) = renderer.take_profile() {
        if !active::is_bound() {
            continue;
        }
        let mut zones = Vec::with_capacity(profile.zones.len() + 1);
        zones.push(model::Zone {
            name: names::intern("frame"),
            parent: -1,
            begin_ms: 0.0,
            duration_ms: 0.0,
        });
        let mut end_ms = 0.0_f64;
        for zone in &profile.zones {
            zones.push(model::Zone {
                name: names::intern(zone.name),
                parent: zone
                    .parent
                    .map_or(0, |parent| i32::try_from(parent).unwrap_or(0) + 1),
                begin_ms: zone.begin_ms,
                duration_ms: zone.duration_ms,
            });
            end_ms = end_ms.max(zone.begin_ms + zone.duration_ms);
        }
        zones[0].duration_ms = end_ms;
        if profile.zones.is_empty() {
            zones.clear();
        }
        let counters: Vec<Counter> = profile
            .counters
            .iter()
            .map(|entry| Counter {
                name: names::intern(entry.name),
                value: entry.value,
            })
            .collect();
        active::submit_gpu(profile.frame, zones, &counters);
    }
}

/// Records the memory of the GPU device as counters.
pub fn record_gpu_memory(renderer: &Renderer) {
    if let Some((allocated, reserved)) = renderer.gpu().memory_usage() {
        counter(
            "gpu/device memory used MB",
            reserved as f64 / BYTES_PER_MEGABYTE,
        );
        counter("gpu/allocated MB", allocated as f64 / BYTES_PER_MEGABYTE);
    }
}

/// Records how full the renderer's voxel buffer is as counters when a profile
/// is recording.
pub fn record_voxel_memory(memory: &VoxelMemory) {
    if !active::profiling() {
        return;
    }
    counter(
        "render/voxel buffer MB",
        memory.used_bytes as f64 / BYTES_PER_MEGABYTE,
    );
    counter(
        "render/voxel buffer limit MB",
        memory.limit_bytes as f64 / BYTES_PER_MEGABYTE,
    );
    counter("render/refused grids", f64::from(memory.refused_grids));
}

/// Counts a control and all its descendants.
fn count_controls(world: &ControlWorld, control: Control) -> usize {
    world.control(control).map_or(0, |entry| {
        1 + entry
            .children
            .iter()
            .map(|child| count_controls(world, *child))
            .sum::<usize>()
    })
}

/// Records the audio statistics.
fn record_audio(scene: &Scene) {
    let audio = scene.audio().stats();
    counter("audio/sources", audio.sources as f64);
    counter("audio/voices", audio.voices as f64);
    counter("audio/audible voices", audio.audible_voices as f64);
    counter("audio/virtual voices", audio.virtual_voices as f64);
    counter("audio/stolen voices", audio.stolen_voices as f64);
    counter(
        "audio/obstruction queries",
        audio.obstruction_queries as f64,
    );
}

/// Records the animation player counts.
fn record_animation(scene: &Scene) {
    let world = scene.animation();
    let playing = world
        .players()
        .iter()
        .filter(|handle| {
            world
                .player(**handle)
                .is_some_and(|player| player.playing())
        })
        .count();
    counter("animation/players", world.players().len() as f64);
    counter("animation/playing", playing as f64);
}

/// Records the particle statistics.
fn record_particles(scene: &Scene) {
    let particles = scene.particles().stats();
    counter("particles/emitters", f64::from(particles.emitters));
    counter("particles/alive", f64::from(particles.alive));
    counter("particles/collisions", f64::from(particles.collisions));
}

/// Records the control and draw statistics.
fn record_interface(scene: &Scene, draw: Option<DrawStats>) {
    let ui = scene.ui();
    counter("ui/controls", count_controls(ui.world(), ui.root()) as f64);
    if let Some(stats) = draw {
        counter("ui/draw commands", stats.commands as f64);
        counter("ui/vertices", stats.vertices as f64);
    }
}

/// Records the resident memory of the process.
fn record_memory() {
    let resident = voxel_platform::memory::resident_bytes();
    if resident != 0 {
        counter("memory/resident MB", resident as f64 / BYTES_PER_MEGABYTE);
    }
}

/// Records what the scene holds.
fn record_scene(scene: &Scene, counts: &FrameCounts) {
    let inactive = scene
        .entities()
        .iter()
        .filter(|entity| !scene.is_active_in_hierarchy(**entity))
        .count();
    counter("scene/entities", scene.entities().len() as f64);
    counter("scene/inactive entities", inactive as f64);
    counter("scene/groups", scene.group_names().len() as f64);
    counter("scene/queued destroys", counts.queued_entities as f64);
    counter("scene/changes", counts.recent_changes as f64);
}

/// Records what the render frame holds.
fn record_render(frame: &RenderFrame<'_>) {
    let cells: f64 = frame
        .grids
        .iter()
        .map(|grid| f64::from(grid.dims.x) * f64::from(grid.dims.y) * f64::from(grid.dims.z))
        .sum();
    counter("render/grids", frame.grids.len() as f64);
    counter("render/lights", frame.lights.len() as f64);
    counter("render/voxel cells", cells);
    counter(
        "render/pixels",
        f64::from(frame.extent.width) * f64::from(frame.extent.height),
    );
}

/// Records the physics statistics of the last step.
fn record_physics(scene: &Scene, steps: u32) {
    let physics = scene.physics().stats();
    counter("physics/steps", f64::from(steps));
    counter("physics/awake bodies", f64::from(physics.awake_bodies));
    counter(
        "physics/sleeping bodies",
        f64::from(physics.sleeping_bodies),
    );
    counter(
        "physics/inactive bodies",
        f64::from(physics.inactive_bodies),
    );
    counter("physics/static bodies", f64::from(physics.static_bodies));
    counter(
        "physics/broad phase pairs",
        f64::from(physics.broad_phase_pairs),
    );
    counter("physics/contacts", f64::from(physics.touching_contacts));
    counter("physics/contact points", f64::from(physics.contact_points));
    counter("physics/islands", f64::from(physics.islands));
    counter(
        "physics/longest awake seconds",
        f64::from(physics.longest_awake_seconds),
    );
    counter(
        "physics/awake over 10 seconds",
        f64::from(physics.long_awake_bodies),
    );
    counter("physics/moving bodies", f64::from(physics.moving_bodies));
    counter("physics/fastest speed", f64::from(physics.fastest_speed));
    counter("physics/largest island", f64::from(physics.largest_island));
    counter(
        "physics/bodies that cannot sleep",
        f64::from(physics.bodies_that_cannot_sleep),
    );
    counter(
        "physics/islands awaiting split",
        f64::from(physics.islands_awaiting_split),
    );
    counter(
        "physics/busiest body speed",
        f64::from(physics.busiest_body_speed),
    );
    counter(
        "physics/busiest body x",
        f64::from(physics.busiest_body_position.x),
    );
    counter(
        "physics/busiest body y",
        f64::from(physics.busiest_body_position.y),
    );
    counter(
        "physics/busiest body z",
        f64::from(physics.busiest_body_position.z),
    );
    counter(
        "physics/busiest body cells",
        f64::from(physics.busiest_body_cells),
    );
    counter("physics/contact colors", f64::from(physics.contact_colors));
    counter(
        "physics/overflow contacts",
        f64::from(physics.overflow_contacts),
    );
}

/// Records the transform cache statistics.
fn record_transforms(scene: &Scene) {
    let transforms = scene.transform_stats();
    counter("transforms/dirty", transforms.dirty as f64);
    counter("transforms/invalidated", transforms.invalidated as f64);
    counter("transforms/resolved", transforms.resolved as f64);
    counter("transforms/synchronized", transforms.synchronized as f64);
    counter("transforms/interpolated", transforms.interpolated as f64);
}

/// Records every per-frame counter of the scene when a profile is recording.
/// The render frame borrows the scene, so its own counters are recorded apart
/// by [`record_render_counters`].
pub fn record_scene_counters(scene: &Scene, counts: &FrameCounts) {
    if !active::profiling() {
        return;
    }
    let _zone = Zone::open(names::intern("counters"));
    record_audio(scene);
    record_animation(scene);
    record_particles(scene);
    record_interface(scene, counts.interface_draw);
    record_memory();
    record_scene(scene, counts);
    record_physics(scene, counts.physics_steps);
    record_transforms(scene);
}

/// Records the counters of the render frame when a profile is recording.
pub fn record_render_counters(frame: &RenderFrame<'_>) {
    if !active::profiling() {
        return;
    }
    let _zone = Zone::open(names::intern("counters"));
    record_render(frame);
}
