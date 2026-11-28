//! The foliage pass: patches of tapering, leaning boxes drawn into the
//! G-buffer after the grids, in the primary render pass.
//!
//! Every patch keeps a vertex buffer of one record per blade, written only
//! when the patch appears or its version changes. Each frame the patches
//! outside the view or beyond the draw distance are skipped, and a patch
//! past the detail distance draws only the first share of its blades while
//! the vertex stage widens those, so a field keeps its cover and costs less
//! the farther away it is.

use std::collections::HashMap;

use voxel_math::Vec3;

use crate::device::Gpu;
use crate::frame::{
    Camera, Color, FoliageBlade, FoliageKey, FoliagePatch, FoliageSettings, Mat4, RenderFrame,
};
use crate::world::layout::{layout, uniform_buffer};
use crate::world::pipelines::GBUFFER_FORMATS;
use crate::world::shader::{FRAME, module};

/// Vertices of one blade: four sides and a top.
const BLADE_VERTICES: u32 = 30;

/// Bytes of one blade record.
const BLADE_BYTES: u64 = size_of::<BladeRecord>() as u64;

/// Metres a patch's box is grown by before it is tested against the view, so
/// a blade the wind bends out of its box is still drawn.
const BOUNDS_MARGIN: f32 = 0.75;

/// Seconds after which the flutter clock starts over.
const CLOCK_PERIOD: f32 = 3600.0;

/// Relative slack of a clip plane test, against rounding.
const CLIP_MARGIN: f32 = 1e-4;

/// Share of the draw distance over which the farthest blades shrink into
/// the ground instead of ending at a line.
const FADE_SHARE: f32 = 0.2;

/// The block the foliage shader reads.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
struct FoliageParams {
    /// How far the wind has carried the gust pattern.
    travel: [f32; 3],
    /// Seconds the flutter has run.
    clock: f32,
    /// Scales the wind's bend.
    sway: f32,
    /// Scales the still air motion.
    flutter: f32,
    /// Metres from the camera within which blades keep their own width.
    detail_distance: f32,
    /// The most a far blade is widened by.
    widen_limit: f32,
    /// Metres from the camera where blades start to shrink.
    fade_start: f32,
    /// Metres from the camera where the last blades are drawn.
    fade_end: f32,
    /// Index of the grid record foliage surfaces name.
    grid: u32,
    /// Height of the colour steps of a blade; zero for none.
    step: f32,
}

const _: () = assert!(size_of::<FoliageParams>() == 48);

/// A blade as the vertex stage reads it.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
struct BladeRecord {
    /// The base position, then the width of the base.
    base: [f32; 4],
    /// Height, taper, lift and sway.
    shape: [f32; 4],
    /// Lean along X and Z, roughness and emissive.
    pose: [f32; 4],
    /// The square roots of the base colour's channels, as bytes.
    root_color: [u8; 4],
    /// The square roots of the tip colour's channels, as bytes.
    tip_color: [u8; 4],
}

const _: () = assert!(size_of::<BladeRecord>() == 56);

/// The vertex buffer of one patch.
struct PatchBuffer {
    /// The blade records.
    buffer: wgpu::Buffer,
    /// Blades the buffer has room for.
    capacity: u64,
    /// Blades the buffer holds.
    count: u32,
    /// The patch version the buffer holds.
    version: u64,
}

/// One patch to draw and how many of its blades.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PatchDraw {
    /// Which patch.
    key: FoliageKey,
    /// How many of its first blades are drawn.
    count: u32,
}

/// The pipeline and buffers that draw foliage.
pub struct FoliagePass {
    /// Draws blades into the G-buffer.
    pipeline: wgpu::RenderPipeline,
    /// The block the shader reads.
    params: wgpu::Buffer,
    /// The group over the block.
    group: wgpu::BindGroup,
    /// The vertex buffers by patch.
    patches: HashMap<FoliageKey, PatchBuffer>,
    /// What the frame being recorded draws.
    draws: Vec<PatchDraw>,
    /// How far the wind has carried the gust pattern.
    travel: Vec3,
    /// Seconds the flutter has run.
    clock: f32,
}

/// A linear colour as the bytes of its channels' square roots, which keeps
/// dark greens apart in eight bits; the shader squares them again.
fn color_bytes(color: Color) -> [u8; 4] {
    let channel = |value: f32| (value.clamp(0.0, 1.0).sqrt() * 255.0).round() as u8;
    [channel(color.r), channel(color.g), channel(color.b), 255]
}

/// The record of a blade as the vertex stage reads it.
fn blade_record(blade: &FoliageBlade) -> BladeRecord {
    BladeRecord {
        base: [
            blade.position.x,
            blade.position.y,
            blade.position.z,
            blade.width,
        ],
        shape: [blade.height, blade.taper, blade.lift, blade.sway],
        pose: [
            blade.lean_x,
            blade.lean_z,
            blade.roughness.clamp(0.02, 1.0),
            blade.emissive.max(0.0),
        ],
        root_color: color_bytes(blade.color),
        tip_color: color_bytes(blade.tip_color),
    }
}

/// Whether a box may touch the view of `view_projection`: false when all
/// eight corners lie outside one clip plane.
fn box_in_view(low: Vec3, high: Vec3, view_projection: &Mat4) -> bool {
    let mut outside_all = 0x3f_u32;
    for corner in 0..8u32 {
        let world = Vec3::new(
            if corner & 1 != 0 { high.x } else { low.x },
            if corner & 2 != 0 { high.y } else { low.y },
            if corner & 4 != 0 { high.z } else { low.z },
        );
        let [x, y, z, w] = view_projection.transform_point4(world);
        let margin = CLIP_MARGIN * w.abs().max(1.0);
        let outside = u32::from(x < -w - margin)
            | u32::from(x > w + margin) << 1
            | u32::from(y < -w - margin) << 2
            | u32::from(y > w + margin) << 3
            | u32::from(z < -margin) << 4
            | u32::from(z > w + margin) << 5;
        outside_all &= outside;
        if outside_all == 0 {
            return true;
        }
    }
    false
}

/// The distance from a point to the nearest point of a box.
fn distance_to_box(point: Vec3, low: Vec3, high: Vec3) -> f32 {
    let nearest = Vec3::new(
        point.x.clamp(low.x, high.x),
        point.y.clamp(low.y, high.y),
        point.z.clamp(low.z, high.z),
    );
    (point - nearest).length()
}

/// How many of a patch's `total` blades are drawn for a camera: none outside
/// the view, and otherwise the share the settings give its distance.
fn drawn_blades(
    patch: &FoliagePatch<'_>,
    total: u32,
    camera: &Camera,
    settings: &FoliageSettings,
) -> u32 {
    let margin = Vec3::new(BOUNDS_MARGIN, BOUNDS_MARGIN, BOUNDS_MARGIN);
    let low = patch.low - margin;
    let high = patch.high + margin;
    let away = distance_to_box(camera.position, low, high);
    let share = settings.drawn_share(away);
    if share <= 0.0 || !box_in_view(low, high, &camera.view_projection) {
        return 0;
    }
    ((total as f32 * share).ceil() as u32).min(total)
}

impl FoliagePass {
    /// Builds the pipeline over the frame's group layout.
    pub fn new(gpu: &Gpu, frame_layout: &wgpu::BindGroupLayout) -> Self {
        let device = &gpu.device;
        let group_layout = layout(
            device,
            "foliage",
            &[uniform_buffer(0, wgpu::ShaderStages::VERTEX_FRAGMENT)],
        );
        let params = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("foliage params"),
            size: size_of::<FoliageParams>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("foliage"),
            layout: &group_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: params.as_entire_binding(),
            }],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("foliage"),
            bind_group_layouts: &[Some(frame_layout), Some(&group_layout)],
            immediate_size: 0,
        });
        let shader = module(
            device,
            "foliage",
            &[FRAME, include_str!("../shaders/foliage.wgsl")],
        );
        let targets: Vec<Option<wgpu::ColorTargetState>> = GBUFFER_FORMATS
            .iter()
            .map(|format| {
                Some(wgpu::ColorTargetState {
                    format: *format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })
            })
            .collect();
        let attributes = wgpu::vertex_attr_array![
            0 => Float32x4,
            1 => Float32x4,
            2 => Float32x4,
            3 => Unorm8x4,
            4 => Unorm8x4,
        ];
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("foliage"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: BLADE_BYTES,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &attributes,
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &targets,
            }),
            primitive: wgpu::PrimitiveState {
                cull_mode: Some(wgpu::Face::Back),
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Greater),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        Self {
            pipeline,
            params,
            group,
            patches: HashMap::new(),
            draws: Vec::new(),
            travel: Vec3::ZERO,
            clock: 0.0,
        }
    }

    /// Writes the blades of a patch into its buffer when the patch is new or
    /// its version changed, growing the buffer when they do not fit.
    fn upload(&mut self, gpu: &Gpu, patch: &FoliagePatch<'_>) {
        let count = patch.blades.len() as u64;
        let current = self.patches.get(&patch.key);
        if current.is_some_and(|buffer| buffer.version == patch.version) {
            return;
        }
        let capacity = match current {
            Some(buffer) if buffer.capacity >= count => buffer.capacity,
            _ => count.next_power_of_two(),
        };
        let records: Vec<BladeRecord> = patch.blades.iter().map(blade_record).collect();
        let entry = self
            .patches
            .entry(patch.key)
            .or_insert_with(|| PatchBuffer {
                buffer: Self::allocate(gpu, capacity),
                capacity,
                count: 0,
                version: 0,
            });
        if entry.capacity != capacity {
            entry.buffer = Self::allocate(gpu, capacity);
            entry.capacity = capacity;
        }
        gpu.queue
            .write_buffer(&entry.buffer, 0, bytemuck::cast_slice(&records));
        entry.count = count as u32;
        entry.version = patch.version;
    }

    /// Allocates a vertex buffer with room for `capacity` blades.
    fn allocate(gpu: &Gpu, capacity: u64) -> wgpu::Buffer {
        gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("foliage patch"),
            size: capacity.max(1) * BLADE_BYTES,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    /// Takes the foliage of a frame: uploads the patches that changed, drops
    /// the buffers of those that are gone, advances the wind and chooses what
    /// to draw. `grid` is the index of the grid record foliage surfaces name.
    pub fn prepare(&mut self, gpu: &Gpu, frame: &RenderFrame<'_>, grid: u32) {
        let settings = frame.foliage_settings;
        let delta = frame.delta_seconds.max(0.0);
        self.travel += frame.weather.wind * delta;
        self.clock = (self.clock + delta) % CLOCK_PERIOD;
        self.draws.clear();
        let live: std::collections::HashSet<FoliageKey> =
            frame.foliage.iter().map(|patch| patch.key).collect();
        self.patches.retain(|key, _| live.contains(key));
        for patch in &frame.foliage {
            if patch.blades.is_empty() {
                self.patches.remove(&patch.key);
                continue;
            }
            self.upload(gpu, patch);
        }
        let Some(camera) = frame.camera.as_ref().filter(|_| settings.enabled) else {
            return;
        };
        for patch in &frame.foliage {
            let Some(buffer) = self.patches.get(&patch.key) else {
                continue;
            };
            let count = drawn_blades(patch, buffer.count, camera, &settings);
            if count > 0 {
                self.draws.push(PatchDraw {
                    key: patch.key,
                    count,
                });
            }
        }
        let params = FoliageParams {
            travel: self.travel.to_array(),
            clock: self.clock,
            sway: settings.sway,
            flutter: settings.flutter,
            detail_distance: settings.detail_distance,
            widen_limit: settings.widen_limit.max(1.0),
            fade_start: settings.distance * (1.0 - FADE_SHARE),
            fade_end: settings.distance,
            grid,
            step: settings.step.max(0.0),
        };
        gpu.queue
            .write_buffer(&self.params, 0, bytemuck::bytes_of(&params));
    }

    /// Draws the chosen patches into a render pass over the G-buffer.
    pub fn record(&self, pass: &mut wgpu::RenderPass<'_>, frame: &wgpu::BindGroup) {
        if self.draws.is_empty() {
            return;
        }
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, frame, &[]);
        pass.set_bind_group(1, &self.group, &[]);
        for draw in &self.draws {
            let Some(patch) = self.patches.get(&draw.key) else {
                continue;
            };
            pass.set_vertex_buffer(0, patch.buffer.slice(..u64::from(draw.count) * BLADE_BYTES));
            pass.draw(0..BLADE_VERTICES, 0..draw.count);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A camera at the origin looking down -Z through a symmetric projection.
    fn camera() -> Camera {
        let projection = Mat4 {
            m: [
                1.0, 0.0, 0.0, 0.0, //
                0.0, 1.0, 0.0, 0.0, //
                0.0, 0.0, 0.0, -1.0, //
                0.0, 0.0, 0.1, 0.0,
            ],
        };
        Camera {
            view_projection: projection,
            ..Camera::default()
        }
    }

    /// A patch whose box spans one metre around a point `away` metres ahead.
    fn patch_at(blades: &[FoliageBlade], away: f32) -> FoliagePatch<'_> {
        FoliagePatch {
            key: FoliageKey::default(),
            version: 1,
            blades,
            low: Vec3::new(-0.5, -0.5, -away - 0.5),
            high: Vec3::new(0.5, 0.5, -away + 0.5),
        }
    }

    #[test]
    fn near_patch_draws_every_blade() {
        let blades = [FoliageBlade::default(); 8];
        let count = drawn_blades(
            &patch_at(&blades, 5.0),
            8,
            &camera(),
            &FoliageSettings::default(),
        );
        assert_eq!(count, 8);
    }

    #[test]
    fn far_patch_draws_a_share_no_smaller_than_the_limit() {
        let blades = [FoliageBlade::default(); 120];
        let settings = FoliageSettings {
            distance: 100.0,
            detail_distance: 10.0,
            widen_limit: 6.0,
            ..FoliageSettings::default()
        };
        let middle = drawn_blades(&patch_at(&blades, 31.25), 120, &camera(), &settings);
        assert!((40..=41).contains(&middle), "{middle}");
        let far = drawn_blades(&patch_at(&blades, 91.25), 120, &camera(), &settings);
        assert!((20..=21).contains(&far), "{far}");
    }

    #[test]
    fn far_or_hidden_patch_draws_nothing() {
        let blades = [FoliageBlade::default(); 8];
        let settings = FoliageSettings::default();
        assert_eq!(
            drawn_blades(&patch_at(&blades, 200.0), 8, &camera(), &settings),
            0
        );
        assert_eq!(
            drawn_blades(&patch_at(&blades, -20.0), 8, &camera(), &settings),
            0
        );
    }

    #[test]
    fn blade_record_packs_colours_and_clamps_shading() {
        let record = blade_record(&FoliageBlade {
            color: Color::new(0.25, 1.0, 4.0),
            roughness: 0.0,
            emissive: -1.0,
            ..FoliageBlade::default()
        });
        assert_eq!(record.root_color, [128, 255, 255, 255]);
        assert_eq!(record.pose[2], 0.02);
        assert_eq!(record.pose[3], 0.0);
    }
}
