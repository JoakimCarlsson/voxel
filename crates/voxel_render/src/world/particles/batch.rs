//! Building the particle batch of a frame.

use voxel_math::{Vec3, select_max};

use crate::frame::{
    Particle, ParticleLayer as Layer, ParticleShading as Shading, ParticleStyle, RenderFrame,
};

use super::gpu::{GpuField, GpuParticle, GpuStyle};

/// Most particles drawn in a frame; the nearest are kept.
pub const RENDER_LIMIT: usize = 131_072;

/// Largest side of the density volume in cells.
const VOLUME_MAX_DIM: u32 = 64;

/// Smallest cell of the density volume in metres.
const VOLUME_MIN_CELL: f32 = 0.05;

/// Cells a particle's density is spread over at least, as a radius.
const MIN_SPLAT_CELLS: f32 = 1.5;

/// A particle's depth and its index in the frame.
type Ranked = (f32, usize);

/// A coarse grid of smoke density splatted from volumetric particles.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ParticleVolume {
    /// World position of the grid's corner.
    pub origin: Vec3,
    /// Edge of a cell in metres.
    pub cell_size: f32,
    /// Size in cells.
    pub dims: [u32; 3],
    /// Density of each cell, x fastest.
    pub density: Vec<f32>,
    /// Whether any style casts shadows with it.
    pub casts_shadows: bool,
}

/// One draw of a field's drops or impacts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FieldDraw {
    /// Index of the field.
    pub field: u32,
    /// Quads to draw.
    pub quads: u32,
}

/// The particles and field draws of one layer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LayerBatch {
    /// Index of the layer's first particle.
    pub first: u32,
    /// How many particles the layer holds.
    pub count: u32,
    /// Field drops to draw.
    pub drops: Vec<FieldDraw>,
    /// Field impacts to draw.
    pub impacts: Vec<FieldDraw>,
}

impl LayerBatch {
    /// Whether the layer draws nothing.
    pub fn is_empty(&self) -> bool {
        self.count == 0 && self.drops.is_empty() && self.impacts.is_empty()
    }
}

/// Sorted particles, styles, fields and the density volume of a frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ParticleBatch {
    /// The particles, far to near, scene layer first.
    pub particles: Vec<GpuParticle>,
    /// The styles particles refer to.
    pub styles: Vec<GpuStyle>,
    /// The fields.
    pub fields: Vec<GpuField>,
    /// The scene layer.
    pub scene: LayerBatch,
    /// The sharp layer.
    pub sharp: LayerBatch,
    /// The smoke volume.
    pub volume: ParticleVolume,
}

/// Whether a style adds smoke to the volume.
fn casts_volume(style: &ParticleStyle) -> bool {
    style.shading == Shading::Volumetric
        && (style.self_shadow || style.cast_shadows)
        && style.density > 0.0
}

/// Cells needed to span `extent`, within the volume's limit.
fn cells_along(extent: f32, cell: f32) -> u32 {
    ((extent / cell).ceil() as u32 + 1).clamp(1, VOLUME_MAX_DIM)
}

/// The cell size for smoke whose longest side is `longest` metres: the
/// smallest of the sizes [`VOLUME_MIN_CELL`] doubles to that fits the smoke
/// into the volume with a cell to spare for the snapped corner.
///
/// With the corner snapped to a multiple of the cell, the cells then lie on a
/// lattice fixed in the world that changes only when the smoke grows past a
/// doubling, and not with every particle that drifts: a volume fitted afresh
/// to the particles every frame samples the same smoke differently each time,
/// which shows as shadows that flicker.
fn stable_cell(longest: f32) -> f32 {
    let mut cell = VOLUME_MIN_CELL;
    while longest / cell > (VOLUME_MAX_DIM - 2) as f32 && cell < 1.0e6 {
        cell *= 2.0;
    }
    cell
}

impl ParticleVolume {
    /// Adds the density of one particle to the cells within its radius.
    ///
    /// A particle smaller than [`MIN_SPLAT_CELLS`] cells is spread over that
    /// many, thinned so that it dims a ray through the volume as much as
    /// before: a puff that falls between cell centres would otherwise add
    /// nothing in one frame and all of its density to one cell in the next,
    /// and its shadow would blink as it drifts.
    ///
    /// The cells are taken a row at a time, and a cell of the row outside the
    /// radius is added nothing instead of being skipped, so a row goes
    /// through the processor several cells at once.
    fn splat(&mut self, position: Vec3, size: f32, strength: f32) {
        let radius = size * 0.5;
        if radius <= 0.0 || strength <= 0.0 {
            return;
        }
        let inverse_cell = 1.0 / self.cell_size;
        let local = (position - self.origin) * inverse_cell;
        let centre = [local.x, local.y, local.z];
        let exact = radius * inverse_cell;
        let reach = select_max(exact, MIN_SPLAT_CELLS);
        let thinning = exact / reach;
        let strength = strength * thinning * thinning * thinning;
        let bounds = |axis: usize| {
            let last = self.dims[axis] as i32 - 1;
            let middle = centre[axis];
            (
                ((middle - reach).floor() as i32).clamp(0, last),
                ((middle + reach).ceil() as i32).clamp(0, last),
            )
        };
        let (x_range, y_range, z_range) = (bounds(0), bounds(1), bounds(2));
        if x_range.1 < x_range.0 {
            return;
        }
        let inverse_reach_squared = 1.0 / (reach * reach);
        let across = self.dims[0] as usize;
        let up = self.dims[1] as usize;
        for z in z_range.0..=z_range.1 {
            let dz = z as f32 - centre[2];
            for y in y_range.0..=y_range.1 {
                let dy = y as f32 - centre[1];
                let row = across * (y as usize + up * z as usize);
                let first = row + x_range.0 as usize;
                let last = row + x_range.1 as usize;
                let Some(cells) = self.density.get_mut(first..=last) else {
                    continue;
                };
                for (offset, cell) in cells.iter_mut().enumerate() {
                    let dx = (x_range.0 + offset as i32) as f32 - centre[0];
                    let falloff = 1.0 - (dx * dx + dy * dy + dz * dz) * inverse_reach_squared;
                    let added = strength * falloff * falloff;
                    *cell += if falloff <= 0.0 { 0.0 } else { added };
                }
            }
        }
    }

    /// Builds the volume from the shadow casting volumetric particles of a frame.
    fn build(frame: &RenderFrame<'_>) -> Self {
        let styled = |particle: &Particle| {
            frame
                .particle_styles
                .get(particle.style as usize)
                .filter(|style| casts_volume(style))
        };
        let mut bounds: Option<(Vec3, Vec3)> = None;
        for particle in frame.particles {
            if styled(particle).is_some() {
                let half = particle.size * 0.5;
                let radius = Vec3::new(half, half, half);
                let (low, high) = (particle.position - radius, particle.position + radius);
                bounds =
                    Some(bounds.map_or((low, high), |(min, max)| (min.min(low), max.max(high))));
            }
        }
        let Some((low, high)) = bounds else {
            return Self::default();
        };
        let extent = high - low;
        let longest = select_max(select_max(extent.x, extent.y), extent.z);
        let cell = stable_cell(longest);
        let origin = Vec3::new(
            (low.x / cell).floor() * cell,
            (low.y / cell).floor() * cell,
            (low.z / cell).floor() * cell,
        );
        let span = high - origin;
        let dims = [
            cells_along(span.x, cell),
            cells_along(span.y, cell),
            cells_along(span.z, cell),
        ];
        let mut volume = Self {
            origin,
            cell_size: cell,
            dims,
            density: vec![0.0; dims[0] as usize * dims[1] as usize * dims[2] as usize],
            casts_shadows: false,
        };
        for particle in frame.particles {
            if let Some(style) = styled(particle) {
                volume.splat(
                    particle.position,
                    particle.size,
                    particle.alpha * style.density,
                );
                volume.casts_shadows |= style.cast_shadows;
            }
        }
        volume
    }
}

impl ParticleBatch {
    /// Builds the batch of a frame; empty without a camera.
    pub fn build(frame: &RenderFrame<'_>) -> Self {
        let Some(camera) = frame.camera else {
            return Self::default();
        };
        if frame.particles.is_empty() && frame.particle_fields.is_empty() {
            return Self::default();
        }
        let mut batch = Self::default();
        for field in &frame.particle_fields {
            let index = batch.fields.len() as u32;
            batch.fields.push(GpuField::from(field));
            batch.layer_mut(field.style.layer).drops.push(FieldDraw {
                field: index,
                quads: field.count,
            });
            if field.impact.count > 0 {
                batch
                    .layer_mut(field.impact.style.layer)
                    .impacts
                    .push(FieldDraw {
                        field: index,
                        quads: field.impact.count,
                    });
            }
        }
        if frame.particles.is_empty() {
            return batch;
        }
        batch.styles = frame.particle_styles.iter().map(GpuStyle::from).collect();

        let mut order: Vec<Ranked> = frame
            .particles
            .iter()
            .enumerate()
            .map(|(index, particle)| {
                let offset = particle.position - camera.position;
                let depth = if camera.orthographic {
                    offset.dot(camera.forward)
                } else {
                    offset.dot(offset)
                };
                (depth, index)
            })
            .collect();
        order.sort_by(|a, b| b.0.total_cmp(&a.0));
        let skipped = order.len().saturating_sub(RENDER_LIMIT);
        let kept = &order[skipped..];
        let in_scene = |index: usize| {
            frame
                .particle_styles
                .get(frame.particles[index].style as usize)
                .is_none_or(|style| style.layer == Layer::Scene)
        };
        let (scene, sharp): (Vec<&Ranked>, Vec<&Ranked>) =
            kept.iter().partition(|entry| in_scene(entry.1));
        batch.scene.count = scene.len() as u32;
        batch.sharp.first = scene.len() as u32;
        batch.sharp.count = sharp.len() as u32;
        batch.particles = scene
            .iter()
            .chain(&sharp)
            .map(|entry| GpuParticle::from(&frame.particles[entry.1]))
            .collect();
        batch.volume = ParticleVolume::build(frame);
        batch
    }

    /// The layer's batch for modification.
    fn layer_mut(&mut self, layer: Layer) -> &mut LayerBatch {
        match layer {
            Layer::Scene => &mut self.scene,
            Layer::Sharp => &mut self.sharp,
        }
    }

    /// The batch of a layer.
    pub fn layer(&self, layer: Layer) -> &LayerBatch {
        match layer {
            Layer::Scene => &self.scene,
            Layer::Sharp => &self.sharp,
        }
    }
}
