//! The glue between the particle world and the stage: effect loading with
//! sub effects, the voxel collision of particles, and the conversion of effects
//! and particles to what a frame reads.

use std::sync::OnceLock;

use voxel_assets::AssetLibrary;
use voxel_document as doc;
use voxel_grid::{Coord, Grid, VOXEL_SIZE_METERS, material_is_solid};
use voxel_math::{Aabb, Basis, Vec3};
use voxel_particles::{EffectHandle, Particle, ParticleCollider, ParticleContact, ParticleWorld};
use voxel_render::frame::{
    Color, FieldSettings, FieldState, ParticleBillboard, ParticleBlend, ParticleFieldCover,
    ParticleLayer, ParticleShading, ParticleSprite, ParticleStyle,
};
use voxel_scene::{
    Curve, CurvePoint, EffectLight, EffectSource, Gradient, GradientStop, Simulated, SubEmitter,
};

/// Finds or creates the effect that an effect's sub emitter spawns; invalid
/// when there is none or it fails to load.
fn resolve_sub_effect(
    particles: &mut ParticleWorld,
    assets: &mut AssetLibrary,
    effect: &doc::ParticleEffect,
) -> EffectHandle {
    let sub = &effect.sub_emitter;
    if sub.mode == doc::SubEmitterMode::Disabled
        || !sub.effect.asset.valid()
        || sub.effect.asset == effect.id
    {
        return EffectHandle::default();
    }
    let known = particles.find_asset_effect(sub.effect.asset);
    if known.valid() {
        return known;
    }
    match assets.particle_effect_of(&sub.effect) {
        Ok(loaded) => {
            let created = particles.add_effect((*loaded).clone(), EffectHandle::default());
            particles.bind_asset_effect(sub.effect.asset, created);
            created
        }
        Err(_) => EffectHandle::default(),
    }
}

/// The effect an asset reference names in the world, loading and registering
/// it, with its sub effect, the first time. An effect that changed on disk is
/// reloaded in place.
///
/// # Errors
///
/// A description when the effect cannot be loaded.
pub fn effect_handle(
    particles: &mut ParticleWorld,
    assets: &mut AssetLibrary,
    reference: &doc::AssetReference,
) -> Result<EffectHandle, String> {
    if !reference.asset.valid() {
        return Ok(EffectHandle::default());
    }
    let effect = assets.particle_effect_of(reference)?;
    let known = particles.find_asset_effect(reference.asset);
    if known.valid() {
        if particles.effect(known) != Some(&*effect) {
            reload_effect(particles, assets, reference.asset, &effect);
        }
        return Ok(known);
    }
    let sub = resolve_sub_effect(particles, assets, &effect);
    let created = particles.add_effect((*effect).clone(), sub);
    particles.bind_asset_effect(reference.asset, created);
    Ok(created)
}

/// Replaces the effect bound to an asset with a new version of it.
pub fn reload_effect(
    particles: &mut ParticleWorld,
    assets: &mut AssetLibrary,
    asset: doc::Guid,
    effect: &doc::ParticleEffect,
) {
    let sub = resolve_sub_effect(particles, assets, effect);
    particles.reload_effect(asset, effect.clone(), sub);
}

/// A grid the particles collide with.
struct Entry<'a> {
    /// The grid.
    grid: &'a Grid,
    /// Its bounds in the world.
    bounds: Aabb,
    /// The inverse of its basis.
    inverse: Basis,
}

/// Metres along a side of the blocks of the world the grids are sorted into.
const BLOCK_METERS: f32 = 3.2;

/// Most blocks a swept segment may cross before every grid is looked at
/// instead of the blocks: a particle that moves that far in one step is rare.
const MAX_CROSSED_BLOCKS: i64 = 512;

/// Which grids reach into each block of the world: the blocks are dealt into
/// buckets by a hash of their coordinates, and a bucket lists the grids that
/// reach into any of its blocks, in the order the grids were added.
struct Blocks {
    /// Where the list of each bucket starts in `grids`, and one entry past
    /// the last bucket where the last list ends.
    starts: Vec<u32>,
    /// The lists of the buckets, end to end.
    grids: Vec<u32>,
}

impl Blocks {
    /// The bucket of a block among `buckets` of them, a power of two.
    fn bucket(block: [i32; 3], buckets: usize) -> usize {
        let mixed = (block[0] as u32).wrapping_mul(0x9E37_79B1)
            ^ (block[1] as u32).wrapping_mul(0x85EB_CA77)
            ^ (block[2] as u32).wrapping_mul(0xC2B2_AE3D);
        (mixed ^ (mixed >> 15)) as usize & (buckets - 1)
    }

    /// The blocks of the world a box reaches into, lowest and highest.
    fn span(bounds: &Aabb) -> ([i32; 3], [i32; 3]) {
        let block = GridCollider::block;
        (
            [
                block(bounds.min.x),
                block(bounds.min.y),
                block(bounds.min.z),
            ],
            [
                block(bounds.max.x),
                block(bounds.max.y),
                block(bounds.max.z),
            ],
        )
    }

    /// Calls `visit` with the bucket of every block `bounds` reaches into.
    fn each_bucket(bounds: &Aabb, buckets: usize, mut visit: impl FnMut(usize)) {
        let (low, high) = Self::span(bounds);
        for z in low[2]..=high[2] {
            for y in low[1]..=high[1] {
                for x in low[0]..=high[0] {
                    visit(Self::bucket([x, y, z], buckets));
                }
            }
        }
    }

    /// The grids of the bucket `block` falls in: every grid that reaches
    /// into the block is among them.
    fn around(&self, block: [i32; 3]) -> &[u32] {
        let bucket = Self::bucket(block, self.starts.len() - 1);
        &self.grids[self.starts[bucket] as usize..self.starts[bucket + 1] as usize]
    }

    /// Sorts `entries` into buckets: the grids of each bucket are counted
    /// first, so each list is written once into its place, in the order of
    /// the entries. A grid that reaches into several blocks of one bucket is
    /// listed there once.
    fn new(entries: &[Entry<'_>]) -> Self {
        let reached: usize = entries
            .iter()
            .map(|entry| {
                let (low, high) = Self::span(&entry.bounds);
                (0..3)
                    .map(|axis| (high[axis] - low[axis] + 1).max(0) as usize)
                    .product::<usize>()
            })
            .sum();
        let buckets = reached.next_power_of_two().max(64);
        let mut starts = vec![0_u32; buckets + 1];
        let mut last = vec![u32::MAX; buckets];
        for (index, entry) in entries.iter().enumerate() {
            Self::each_bucket(&entry.bounds, buckets, |bucket| {
                if last[bucket] != index as u32 {
                    last[bucket] = index as u32;
                    starts[bucket + 1] += 1;
                }
            });
        }
        for bucket in 0..buckets {
            starts[bucket + 1] += starts[bucket];
        }
        let mut next = starts.clone();
        let mut grids = vec![0_u32; starts[buckets] as usize];
        last.fill(u32::MAX);
        for (index, entry) in entries.iter().enumerate() {
            Self::each_bucket(&entry.bounds, buckets, |bucket| {
                if last[bucket] != index as u32 {
                    last[bucket] = index as u32;
                    grids[next[bucket] as usize] = index as u32;
                    next[bucket] += 1;
                }
            });
        }
        Self { starts, grids }
    }
}

/// Sweeps particles against voxel grids.
#[derive(Default)]
pub struct GridCollider<'a> {
    /// The grids.
    entries: Vec<Entry<'a>>,
    /// The grids that reach into each block of the world, once a particle
    /// was swept.
    blocks: OnceLock<Blocks>,
}

/// The components of a vector by axis.
const fn axes(value: Vec3) -> [f32; 3] {
    [value.x, value.y, value.z]
}

/// The world bounds of a grid, from its corners.
fn world_bounds(grid: &Grid) -> Aabb {
    let dims = grid.dims();
    let extent = [
        dims.x as f32 * VOXEL_SIZE_METERS,
        dims.y as f32 * VOXEL_SIZE_METERS,
        dims.z as f32 * VOXEL_SIZE_METERS,
    ];
    let transform = grid.transform();
    let mut bounds = Aabb::new(transform.origin, transform.origin);
    for corner in 1_u32..8 {
        let local = Vec3::new(
            if corner & 1 != 0 { extent[0] } else { 0.0 },
            if corner & 2 != 0 { extent[1] } else { 0.0 },
            if corner & 4 != 0 { extent[2] } else { 0.0 },
        );
        let point = transform.transform_point(local);
        bounds = bounds.merge(&Aabb::new(point, point));
    }
    bounds
}

impl<'a> GridCollider<'a> {
    /// Adds a grid.
    pub fn add(&mut self, grid: &'a Grid) {
        self.entries.push(Entry {
            grid,
            bounds: world_bounds(grid),
            inverse: grid.transform().basis.inverse(),
        });
        self.blocks = OnceLock::new();
    }

    /// Whether no grid was added.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// Whether the cell of a grid is solid.
fn solid(grid: &Grid, cell: [i32; 3]) -> bool {
    let coord = Coord {
        x: cell[0] as u32,
        y: cell[1] as u32,
        z: cell[2] as u32,
    };
    grid.get(coord).is_ok_and(material_is_solid)
}

/// The nearest solid cell a segment crosses in a grid, closer than `best`.
fn sweep_grid(entry: &Entry<'_>, from: Vec3, to: Vec3, best: &mut f32) -> Option<ParticleContact> {
    let grid = entry.grid;
    let scale = 1.0 / VOXEL_SIZE_METERS;
    let origin = grid.transform().origin;
    let start = (entry.inverse * (from - origin)) * scale;
    let end = (entry.inverse * (to - origin)) * scale;
    let delta = end - start;
    let dims = grid.dims();
    let bounds = [dims.x as f32, dims.y as f32, dims.z as f32];
    let (start_axes, delta_axes) = (axes(start), axes(delta));

    let mut t_enter = 0.0_f32;
    let mut t_exit = 1.0_f32;
    let mut enter_axis: i32 = -1;
    for axis in 0..3 {
        let (s, d) = (start_axes[axis], delta_axes[axis]);
        if d.abs() < 1e-9 {
            if s < 0.0 || s >= bounds[axis] {
                return None;
            }
            continue;
        }
        let mut near = (0.0 - s) / d;
        let mut far = (bounds[axis] - s) / d;
        if near > far {
            std::mem::swap(&mut near, &mut far);
        }
        if near > t_enter {
            t_enter = near;
            enter_axis = axis as i32;
        }
        t_exit = t_exit.min(far);
    }
    if t_enter > t_exit || t_enter >= *best {
        return None;
    }

    let mut cell = [0_i32; 3];
    let mut step = [0_i32; 3];
    let mut t_next = [0.0_f32; 3];
    let mut t_delta = [0.0_f32; 3];
    for axis in 0..3 {
        let (s, d) = (start_axes[axis], delta_axes[axis]);
        let at = s + d * t_enter;
        cell[axis] = (at.floor() as i32).clamp(0, bounds[axis] as i32 - 1);
        if d > 0.0 {
            step[axis] = 1;
            t_delta[axis] = 1.0 / d;
            t_next[axis] = ((cell[axis] + 1) as f32 - s) / d;
        } else if d < 0.0 {
            step[axis] = -1;
            t_delta[axis] = -1.0 / d;
            t_next[axis] = (cell[axis] as f32 - s) / d;
        } else {
            step[axis] = 0;
            t_delta[axis] = f32::INFINITY;
            t_next[axis] = f32::INFINITY;
        }
    }

    let to_world_normal = entry.inverse.transposed();
    let contact_at = |t: f32, axis: i32, best: &mut f32| {
        let local = if axis < 0 {
            -delta
        } else {
            let sign = if delta_axes[axis as usize] > 0.0 {
                -1.0
            } else {
                1.0
            };
            match axis {
                0 => Vec3::new(sign, 0.0, 0.0),
                1 => Vec3::new(0.0, sign, 0.0),
                _ => Vec3::new(0.0, 0.0, sign),
            }
        };
        let mut normal = to_world_normal * local;
        let size = normal.length();
        normal = if size > 1e-9 {
            normal / size
        } else {
            Vec3::new(0.0, 1.0, 0.0)
        };
        *best = t;
        ParticleContact {
            position: from.lerp(to, t),
            normal,
        }
    };

    let mut t = t_enter;
    let mut axis_crossed = enter_axis;
    let limit = (bounds[0] + bounds[1] + bounds[2]) as i32 + 3;
    for _ in 0..limit {
        if t > t_exit || t >= *best {
            return None;
        }
        if solid(grid, cell) {
            return Some(contact_at(t, axis_crossed, best));
        }
        let mut axis = 0;
        if t_next[1] < t_next[axis] {
            axis = 1;
        }
        if t_next[2] < t_next[axis] {
            axis = 2;
        }
        t = t_next[axis];
        t_next[axis] += t_delta[axis];
        cell[axis] += step[axis];
        axis_crossed = axis as i32;
        if cell[axis] < 0 || cell[axis] >= bounds[axis] as i32 {
            return None;
        }
    }
    None
}

impl GridCollider<'_> {
    /// The block of the world a coordinate lies in.
    fn block(value: f32) -> i32 {
        (value / BLOCK_METERS).floor() as i32
    }

    /// Which grids reach into each block of the world. Built the first time
    /// a particle is swept, so a frame in which no particle collides does
    /// not pay for it.
    fn blocks(&self) -> &Blocks {
        self.blocks.get_or_init(|| Blocks::new(&self.entries))
    }

    /// Sweeps a segment against the grids of `candidates`, in their order.
    fn sweep_among(
        &self,
        candidates: &[u32],
        (from, to): (Vec3, Vec3),
        segment: &Aabb,
    ) -> Option<ParticleContact> {
        let mut best = f32::INFINITY;
        let mut closest = None;
        for &index in candidates {
            let entry = &self.entries[index as usize];
            if !entry.bounds.overlaps(segment) {
                continue;
            }
            if let Some(contact) = sweep_grid(entry, from, to, &mut best) {
                closest = Some(contact);
            }
        }
        closest
    }
}

impl ParticleCollider for GridCollider<'_> {
    /// Sweeps a point from one position to another and returns the nearest
    /// contact among the grids.
    ///
    /// Only the grids listed for the blocks of the world the segment crosses
    /// are looked at, in the order they were added, so a sweep costs the
    /// grids near the particle and not every grid of the scene, and finds
    /// what a sweep against every grid finds: a grid listed for a block it
    /// does not reach into is told apart by its bounds.
    fn sweep(&self, from: Vec3, to: Vec3) -> Option<ParticleContact> {
        let segment = Aabb::new(from.min(to), from.max(to));
        let blocks = self.blocks();
        let low = [
            Self::block(segment.min.x),
            Self::block(segment.min.y),
            Self::block(segment.min.z),
        ];
        let high = [
            Self::block(segment.max.x),
            Self::block(segment.max.y),
            Self::block(segment.max.z),
        ];
        if low == high {
            return self.sweep_among(blocks.around(low), (from, to), &segment);
        }
        let crossed = (high[0] - low[0] + 1) as i64
            * (high[1] - low[1] + 1) as i64
            * (high[2] - low[2] + 1) as i64;
        let mut candidates: Vec<u32> = if crossed > MAX_CROSSED_BLOCKS {
            (0..self.entries.len() as u32).collect()
        } else {
            let mut found = Vec::new();
            for z in low[2]..=high[2] {
                for y in low[1]..=high[1] {
                    for x in low[0]..=high[0] {
                        found.extend_from_slice(blocks.around([x, y, z]));
                    }
                }
            }
            found
        };
        candidates.sort_unstable();
        candidates.dedup();
        self.sweep_among(&candidates, (from, to), &segment)
    }
}

/// Converts an authored colour to the frame's.
const fn frame_color(value: doc::Color) -> Color {
    Color::new(value.r, value.g, value.b)
}

/// Converts a simulated particle to the form a frame reads.
pub fn simulated(particle: &Particle) -> Simulated {
    Simulated {
        position: particle.position,
        velocity: particle.velocity,
        origin: particle.origin,
        axis: particle.axis,
        color: frame_color(particle.color.color),
        alpha: particle.color.alpha,
        tint: frame_color(particle.tint),
        angle: particle.angle,
        spin: particle.spin,
        size: particle.size,
        age: particle.age,
        lifetime: particle.lifetime,
        sub_timer: particle.sub_timer,
        seed: particle.seed,
        active: u8::from(particle.active),
    }
}

/// Converts the carried motion of a field to the frame's.
pub const fn field_state(state: &voxel_particles::field::FieldState) -> FieldState {
    FieldState {
        travel: state.travel,
        drift: state.drift,
        phase: state.phase,
        clock: state.clock,
    }
}

/// Converts the draw settings of an effect to a particle style. `clipped` is
/// whether the particles collide with the voxels, which also cuts their
/// sprites off at them.
fn style(draw: &doc::Draw, clipped: bool) -> ParticleStyle {
    ParticleStyle {
        sprite: match draw.sprite {
            doc::Sprite::Soft => ParticleSprite::Soft,
            doc::Sprite::Disc => ParticleSprite::Disc,
            doc::Sprite::Smoke => ParticleSprite::Smoke,
            doc::Sprite::Cube => ParticleSprite::Cube,
            doc::Sprite::Streak => ParticleSprite::Streak,
            doc::Sprite::Ring => ParticleSprite::Ring,
            doc::Sprite::Flame => ParticleSprite::Flame,
        },
        billboard: match draw.billboard {
            doc::Billboard::Camera => ParticleBillboard::Camera,
            doc::Billboard::Velocity => ParticleBillboard::Velocity,
            doc::Billboard::Horizontal => ParticleBillboard::Horizontal,
        },
        shading: match draw.shading {
            doc::Shading::Unlit => ParticleShading::Unlit,
            doc::Shading::Lit => ParticleShading::Lit,
            doc::Shading::Volumetric => ParticleShading::Volumetric,
            doc::Shading::Analytic => ParticleShading::Analytic,
        },
        blend: match draw.blend {
            doc::Blend::Alpha => ParticleBlend::Alpha,
            doc::Blend::Additive => ParticleBlend::Additive,
        },
        layer: match draw.layer {
            doc::Layer::Scene => ParticleLayer::Scene,
            doc::Layer::Sharp => ParticleLayer::Sharp,
        },
        size: draw.size,
        energy: draw.energy,
        emission: draw.emission,
        velocity_stretch: draw.velocity_stretch,
        soft_distance: draw.soft_distance,
        density: draw.density,
        ambient_share: draw.ambient_share,
        scatter_anisotropy: draw.scatter_anisotropy,
        scatter_floor: draw.scatter_floor,
        self_shadow: draw.self_shadow,
        receive_shadows: draw.receive_shadows,
        cast_shadows: draw.cast_shadows,
        clipped,
    }
}

/// Converts the field settings of an effect.
const fn field(settings: &doc::Field) -> FieldSettings {
    FieldSettings {
        enabled: settings.enabled,
        extents: settings.extents,
        density: settings.density,
        velocity: settings.velocity,
        speed_random: settings.speed_random,
        size_random: settings.size_random,
        sway: settings.sway,
        sway_frequency: settings.sway_frequency,
        twinkle: settings.twinkle,
        twinkle_rate: settings.twinkle_rate,
        alpha: settings.alpha,
        edge_fade: settings.edge_fade,
        near_fade_start: settings.near_fade_start,
        near_fade_end: settings.near_fade_end,
        minimum_pixels: settings.minimum_pixels,
        cover: match settings.cover {
            doc::FieldCover::Ignore => ParticleFieldCover::Ignore,
            doc::FieldCover::Stop => ParticleFieldCover::Stop,
        },
        impact_ratio: settings.impact_ratio,
    }
}

/// A curve converted to the points a frame samples.
fn points(curve: &doc::Curve) -> Vec<CurvePoint> {
    curve
        .points
        .iter()
        .map(|point| CurvePoint {
            offset: point.offset,
            value: point.value,
        })
        .collect()
}

/// A gradient converted to the stops a frame samples.
fn stops(gradient: &doc::Gradient) -> Vec<GradientStop> {
    gradient
        .stops
        .iter()
        .map(|stop| GradientStop {
            offset: stop.offset,
            color: frame_color(stop.value.color),
            alpha: stop.value.alpha,
        })
        .collect()
}

/// What a frame reads of an effect, owning the curves and gradients.
pub struct EffectData {
    /// Particles at full amount.
    amount: u32,
    /// Seconds a particle lives.
    lifetime: f32,
    /// Whether particles are in the emitter's space.
    local_coords: bool,
    /// Share of the wind that moves the effect.
    wind_influence: f32,
    /// The colour.
    color: Color,
    /// How the particles look.
    draw: ParticleStyle,
    /// The field settings.
    field: FieldSettings,
    /// The light.
    light: EffectLight,
    /// Whether the sub emitter spawns at collisions.
    sub_at_collision: bool,
    /// Smallest scale.
    scale_minimum: f32,
    /// Largest scale.
    scale_maximum: f32,
    /// Whether the scale curve is smooth.
    scale_smooth: bool,
    /// Points of the scale curve.
    scale_points: Vec<CurvePoint>,
    /// Whether the opacity curve is smooth.
    alpha_smooth: bool,
    /// Points of the opacity curve.
    alpha_points: Vec<CurvePoint>,
    /// Stops of the colour over life.
    ramp: Vec<GradientStop>,
    /// Stops of the colour at birth.
    initial_ramp: Vec<GradientStop>,
}

impl EffectData {
    /// Converts an effect.
    pub fn new(effect: &doc::ParticleEffect) -> Self {
        let scale = voxel_particles::parameter(effect, voxel_particles::ParameterId::Scale);
        Self {
            amount: effect.amount,
            lifetime: effect.lifetime,
            local_coords: effect.local_coords,
            wind_influence: effect.wind_influence,
            color: frame_color(effect.color),
            draw: style(
                &effect.draw,
                effect.collision.mode != doc::CollisionMode::Disabled,
            ),
            field: field(&effect.field),
            light: EffectLight {
                enabled: effect.light.enabled,
                color: frame_color(effect.light.color),
                energy: effect.light.energy,
                range: effect.light.range,
                size: effect.light.size,
                flicker: effect.light.flicker,
                shadow: effect.light.shadow,
            },
            sub_at_collision: effect.sub_emitter.mode == doc::SubEmitterMode::AtCollision,
            scale_minimum: scale.minimum,
            scale_maximum: scale.maximum,
            scale_smooth: scale.curve.interpolation == doc::CurveInterpolation::Smooth,
            scale_points: points(&scale.curve),
            alpha_smooth: effect.alpha_curve.interpolation == doc::CurveInterpolation::Smooth,
            alpha_points: points(&effect.alpha_curve),
            ramp: stops(&effect.color_ramp),
            initial_ramp: stops(&effect.color_initial_ramp),
        }
    }

    /// The effect as the frame assembly reads it.
    pub fn source(&self) -> EffectSource<'_> {
        EffectSource {
            amount: self.amount,
            lifetime: self.lifetime,
            local_coords: self.local_coords,
            wind_influence: self.wind_influence,
            color: self.color,
            draw: self.draw,
            field: self.field,
            light: self.light,
            sub_emitter: if self.sub_at_collision {
                SubEmitter::AtCollision
            } else {
                SubEmitter::Other
            },
            scale_minimum: self.scale_minimum,
            scale_maximum: self.scale_maximum,
            scale_curve: Curve {
                smooth: self.scale_smooth,
                points: &self.scale_points,
            },
            alpha_curve: Curve {
                smooth: self.alpha_smooth,
                points: &self.alpha_points,
            },
            color_ramp: Gradient { stops: &self.ramp },
            color_initial_ramp: Gradient {
                stops: &self.initial_ramp,
            },
        }
    }
}
