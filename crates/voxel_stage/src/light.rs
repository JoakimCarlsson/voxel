//! The light components.

use voxel_math::{Transform, Vec3};
use voxel_render::frame::{Color, LightKind};
use voxel_scene::{LightSource, Limit, SkyMode, clamp_light, light_facing};
use voxel_slot::Handle;

/// A directional, point or spot light as the stage holds it.
#[derive(Clone, Copy, Debug)]
pub struct Light {
    /// Which kind of light it is.
    kind: LightKind,
    /// Whether the light is enabled.
    pub enabled: bool,
    /// Whether the light casts shadows.
    pub shadow: bool,
    /// The colour.
    pub color: Color,
    /// The global transform.
    pub transform: Transform,
    /// How a directional light contributes.
    pub sky_mode: SkyMode,
    /// Whether a directional light may cast cloud shadows.
    pub cloud_shadow: bool,
    /// Energy, never negative.
    energy: f32,
    /// Angular size of a directional light.
    angular_size: f32,
    /// Reach of a point or spot light.
    range: f32,
    /// Emitter radius of a point or spot light.
    size: f32,
    /// Cone angle of a spot light.
    spot_angle: f32,
    /// Cone softness of a spot light.
    spot_blend: f32,
}

impl Light {
    /// A light of a kind with the C++ defaults.
    pub const fn new(kind: LightKind) -> Self {
        Self {
            kind,
            enabled: true,
            shadow: true,
            color: Color::WHITE,
            transform: Transform::IDENTITY,
            sky_mode: SkyMode::LightAndSky,
            cloud_shadow: true,
            energy: 1.0,
            angular_size: 1.0,
            range: 5.0,
            size: 0.0,
            spot_angle: 45.0,
            spot_blend: 1.0,
        }
    }

    /// The kind.
    pub const fn kind(&self) -> LightKind {
        self.kind
    }

    /// Sets the energy, never negative.
    pub fn set_energy(&mut self, energy: f32) {
        self.energy = clamp_light(Limit::Energy, energy);
    }

    /// The energy.
    pub const fn energy(&self) -> f32 {
        self.energy
    }

    /// Sets the angular size of a directional light.
    pub fn set_angular_size(&mut self, degrees: f32) {
        self.angular_size = clamp_light(Limit::AngularSize, degrees);
    }

    /// The angular size.
    pub const fn angular_size(&self) -> f32 {
        self.angular_size
    }

    /// Sets the range of a point or spot light.
    pub fn set_range(&mut self, meters: f32) {
        self.range = clamp_light(Limit::Range, meters);
    }

    /// The range.
    pub const fn range(&self) -> f32 {
        self.range
    }

    /// Sets the emitter radius.
    pub fn set_size(&mut self, meters: f32) {
        self.size = clamp_light(Limit::Size, meters);
    }

    /// The emitter radius.
    pub const fn size(&self) -> f32 {
        self.size
    }

    /// Sets the cone angle of a spot light.
    pub fn set_angle(&mut self, degrees: f32) {
        self.spot_angle = clamp_light(Limit::SpotAngle, degrees);
    }

    /// The cone angle.
    pub const fn angle(&self) -> f32 {
        self.spot_angle
    }

    /// Sets the cone softness of a spot light.
    pub fn set_angle_blend(&mut self, blend: f32) {
        self.spot_blend = clamp_light(Limit::SpotBlend, blend);
    }

    /// The cone softness.
    pub const fn angle_blend(&self) -> f32 {
        self.spot_blend
    }

    /// Orients the light to face a direction, keeping its position.
    pub fn set_direction(&mut self, world_direction: Vec3) {
        self.transform.basis = light_facing(self.transform.origin, world_direction);
    }

    /// The light as the frame assembly reads it; settings that do not belong
    /// to the kind are zero.
    pub fn source(&self, owner: Handle) -> LightSource {
        let directional = self.kind == LightKind::Directional;
        let spot = self.kind == LightKind::Spot;
        let ranged = !directional;
        LightSource {
            kind: self.kind,
            owner,
            enabled: self.enabled,
            transform: self.transform,
            color: self.color,
            energy: self.energy,
            shadow: self.shadow,
            range: if ranged { self.range } else { 0.0 },
            size: if ranged { self.size } else { 0.0 },
            spot_angle: if spot { self.spot_angle } else { 0.0 },
            spot_blend: if spot { self.spot_blend } else { 0.0 },
            angular_size: if directional { self.angular_size } else { 0.0 },
            sky_mode: self.sky_mode,
            cloud_shadow: directional && self.cloud_shadow,
        }
    }
}
