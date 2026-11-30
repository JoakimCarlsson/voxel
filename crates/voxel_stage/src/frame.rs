//! The assembly of the render frame from what the stage holds.

use std::collections::HashMap;

use voxel_render::frame::{Extent, Grid, GridDims, GridHandle, LightKind, Particle, RenderFrame};
use voxel_scene::{
    CameraSource, ComponentKind, EffectSource, EmitterSource, Inputs, LightSource, Simulated, Sky,
    assemble,
};
use voxel_slot::Handle;

use crate::particles::{EffectData, field_state, simulated};
use crate::stage::{Stage, plain};

/// The sky settings the lights read.
fn sky_of(stage: &Stage) -> Sky {
    let values = stage.environment.values();
    Sky {
        physical: values.sky_model == voxel_render::frame::SkyModel::Physical,
        haze: values.sky_haze,
        ground: values.sky_ground,
        atmosphere: values.atmosphere,
        clouds_enabled: values.clouds.enabled,
        cloud_shadow: values.clouds.shadow,
    }
}

/// The particles of an emitter as a frame reads them.
fn simulated_all(particles: &[voxel_particles::Particle]) -> Vec<Simulated> {
    particles.iter().map(simulated).collect()
}

impl Stage {
    /// The lights in the order a frame lists them: directional, point, spot.
    fn light_sources(&self) -> Vec<LightSource> {
        let mut sources = Vec::new();
        for (slot, kind) in [LightKind::Directional, LightKind::Point, LightKind::Spot]
            .into_iter()
            .enumerate()
        {
            let component = match kind {
                LightKind::Directional => ComponentKind::DirectionalLight,
                LightKind::Point => ComponentKind::PointLight,
                LightKind::Spot => ComponentKind::SpotLight,
            };
            for handle in self.lights[slot].handles() {
                if let Some(light) = self.lights[slot].get(*handle) {
                    sources.push(light.source(self.components.owner(component, *handle)));
                }
            }
        }
        sources
    }

    /// The current camera and its owner.
    fn camera_source(&self) -> Option<(Handle, CameraSource)> {
        let handle = self.current_camera()?;
        let camera = self.cameras.get(handle)?;
        Some((
            self.components.owner(ComponentKind::Camera, handle),
            camera.source(),
        ))
    }

    /// Brings what the frame holds of every grid that was added or handed out
    /// to be changed since the last frame up to date: the voxels written
    /// since, and the converted palette when the palette differs from it.
    /// A grid that shares its palette with the grid converted before it takes
    /// that grid's converted palette, so a thousand grids of one palette
    /// convert it once and hold it once.
    fn convert_palettes(&mut self) {
        let mut pending = Vec::new();
        self.palette_pending.drain_into(&mut pending);
        for handle in pending {
            let Some(entry) = self.grids.get_mut(handle) else {
                continue;
            };
            entry.note_frame();
            if entry.palette_converted() {
                continue;
            }
            let Some(entry) = self.grids.get(handle) else {
                continue;
            };
            let shared = self
                .grids
                .get(self.palette_donor)
                .and_then(|donor| donor.palette_for(&entry.grid));
            if let Some(entry) = self.grids.get_mut(handle) {
                match shared {
                    Some(palette) => entry.set_converted_palette(palette),
                    None => entry.refresh_palette(),
                }
                self.palette_donor = handle;
            }
        }
    }

    /// Builds the frame of the stage at a target size.
    ///
    /// Transforms are resolved first. The frame borrows the voxels, palettes
    /// and particles of the stage, so the stage cannot change while the frame
    /// is held; `delta_seconds` is left for the caller to set.
    pub fn render_frame(&mut self, extent: Extent) -> RenderFrame<'_> {
        self.sync_transforms();
        self.convert_palettes();

        let lights = self.light_sources();
        let camera = self.camera_source();
        let sky = sky_of(self);
        let grid_owners: Vec<Handle> = self
            .grids
            .handles()
            .iter()
            .map(|handle| self.components.owner(ComponentKind::VoxelGrid, *handle))
            .collect();
        let emitter_handles = self.particles.emitters().to_vec();

        let mut slots: HashMap<(u32, u32), usize> = HashMap::new();
        let mut data: Vec<EffectData> = Vec::new();
        let mut slot_of = |particles: &voxel_particles::ParticleWorld,
                           effect: voxel_particles::EffectHandle| {
            if !particles.has_effect(effect) {
                return None;
            }
            let key = (effect.index, effect.generation);
            if let Some(slot) = slots.get(&key) {
                return Some(*slot);
            }
            let asset = particles.effect(effect)?;
            data.push(EffectData::new(asset));
            slots.insert(key, data.len() - 1);
            Some(data.len() - 1)
        };
        let mut wires = Vec::new();
        let mut particle_total = 0;
        for handle in &emitter_handles {
            let Some(emitter) = self.particles.emitter(*handle) else {
                continue;
            };
            let effect = emitter.effect();
            let main = slot_of(&self.particles, effect);
            let sub = slot_of(&self.particles, self.particles.sub_effect(effect));
            let main_particles = simulated_all(emitter.particles());
            let sub_particles = simulated_all(emitter.sub_particles());
            particle_total += main_particles.len() + sub_particles.len();
            wires.push((*handle, main, sub, main_particles, sub_particles));
        }
        let sources: Vec<EffectSource<'_>> = data.iter().map(EffectData::source).collect();
        let mut emitters = Vec::new();
        for (handle, main, sub, main_particles, sub_particles) in &wires {
            let Some(emitter) = self.particles.emitter(*handle) else {
                continue;
            };
            let tint = emitter.tint();
            emitters.push(EmitterSource {
                owner: self
                    .components
                    .owner(ComponentKind::ParticleEmitter, plain(*handle)),
                enabled: emitter.enabled(),
                suspended: emitter.suspended(),
                effect: main.map(|slot| &sources[slot]),
                sub_effect: sub.map(|slot| &sources[slot]),
                transform: *emitter.transform(),
                tint: voxel_render::frame::Color::new(tint.r, tint.g, tint.b),
                seed: emitter.seed(),
                amount_ratio: emitter.amount_ratio(),
                emitting: emitter.emitting(),
                field_state: field_state(emitter.field_state()),
                elapsed: emitter.elapsed(),
                alive: emitter.alive(),
                particles: main_particles,
                sub_particles,
            });
        }

        let mut buffer = std::mem::take(&mut self.frame_particles);
        buffer.clear();
        buffer.resize(particle_total, Particle::default());
        let inputs = Inputs {
            extent,
            camera,
            lights: &lights,
            sky,
            grid_owners: &grid_owners,
            emitters: &emitters,
            wind: self.particles.wind(),
        };
        let assembled = assemble(&self.world, &inputs, &mut buffer);
        drop(emitters);
        drop(sources);
        buffer.truncate(assembled.particle_count);
        self.frame_particles = buffer;

        let grids: Vec<Grid<'_>> = self
            .grids
            .handles()
            .iter()
            .zip(&assembled.active_grids)
            .filter(|(_, active)| **active)
            .filter_map(|(handle, _)| {
                let entry = self.grids.get(*handle)?;
                let dims = entry.grid.dims();
                Some(Grid {
                    handle: GridHandle {
                        index: handle.index,
                        generation: handle.generation,
                    },
                    dims: GridDims {
                        x: dims.x,
                        y: dims.y,
                        z: dims.z,
                    },
                    transform: *entry.grid.transform(),
                    materials: entry.grid.cells(),
                    palette: &entry.palette,
                    version: entry.grid.version(),
                    transform_version: entry.grid.transform_version(),
                    fade: entry.fade,
                    occupancy: entry.occupancy(),
                    changed: &entry.changed,
                    changed_since: entry.changed_since,
                })
            })
            .collect();

        RenderFrame {
            camera: assembled.camera,
            world_volume: self.world_volume,
            lights: assembled.lights,
            environment: self.environment.frame(),
            weather: self.weather,
            grids,
            particle_styles: assembled.styles,
            particles: &self.frame_particles,
            particle_fields: assembled.fields,
            foliage: self.foliage.frame(),
            foliage_settings: *self.foliage.settings(),
            water: self.water.frame(),
            water_settings: *self.water.settings(),
            extent,
            delta_seconds: 0.0,
        }
    }
}
