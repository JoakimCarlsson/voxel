//! The voxel grid and body components, and the inert records of the audio and
//! animation components, which the stage keeps as data and never runs.

use voxel_document::AssetReference;
use voxel_grid::{Dims, Grid, Material, PALETTE_SIZE, default_material};
use voxel_math::{Transform, Vec3};
use voxel_render::frame::{Color, Material as FrameMaterial};
use voxel_scene::BodyKind;
use voxel_slot::Handle;

/// The palette a grid starts with: each id's band default.
pub fn default_palette() -> Vec<Material> {
    (0..PALETTE_SIZE)
        .map(|id| default_material(u8::try_from(id).unwrap_or(u8::MAX)))
        .collect()
}

/// Converts a grid material to the frame's material.
pub const fn frame_material(material: &Material) -> FrameMaterial {
    FrameMaterial {
        color: Color::new(material.color.r, material.color.g, material.color.b),
        density: material.density,
        strength: material.strength,
        friction: material.friction,
        restitution: material.restitution,
        rolling_resistance: material.rolling_resistance,
        emissive: material.emissive,
        roughness: material.roughness,
        metallic: material.metallic,
        transmission: material.transmission,
    }
}

/// A voxel grid with the palette the renderer reads it with.
#[derive(Clone, Debug)]
pub struct GridEntry {
    /// The voxels.
    pub grid: Grid,
    /// The palette converted for the frame.
    pub(crate) palette: Vec<FrameMaterial>,
    /// The grid version the palette was converted at.
    pub(crate) palette_version: u64,
}

impl GridEntry {
    /// Wraps a grid.
    pub fn new(grid: Grid) -> Self {
        let mut entry = Self {
            grid,
            palette: Vec::new(),
            palette_version: 0,
        };
        entry.refresh_palette();
        entry
    }

    /// Converts the palette again when the grid changed.
    pub(crate) fn refresh_palette(&mut self) {
        if self.palette_version == self.grid.version() && !self.palette.is_empty() {
            return;
        }
        self.palette = self.grid.palette().iter().map(frame_material).collect();
        self.palette_version = self.grid.version();
    }
}

/// How a voxel body is created.
#[derive(Clone, Copy, Debug)]
pub struct VoxelBodyConfig {
    /// The extent of the body's grid.
    pub dims: Dims,
    /// Whether it is fixed, simulated or moved by the game.
    pub kind: BodyKind,
    /// The layer below which voxels are anchored; negative for none.
    pub anchor_below: i32,
}

/// A voxel body: its grid and how it would move. Nothing steps it.
#[derive(Clone, Copy, Debug)]
pub struct Body {
    /// Whether it is fixed, simulated or moved by the game.
    pub kind: BodyKind,
    /// The layer below which voxels are anchored; negative for none.
    pub anchor_below: i32,
    /// The grid of the body.
    pub grid: Handle,
}

/// An audio source, kept as data.
#[derive(Clone, Debug, PartialEq)]
pub struct AudioSourceRecord {
    /// The global transform.
    pub transform: Transform,
    /// Whether the source is enabled.
    pub enabled: bool,
    /// The audio resource it plays.
    pub resource: AssetReference,
    /// The bus it routes to.
    pub bus: String,
    /// Gain.
    pub gain: f32,
    /// Pitch.
    pub pitch: f32,
    /// Whether it loops.
    pub looping: bool,
    /// Whether it is positioned in the world.
    pub spatial: bool,
    /// The rolloff key.
    pub attenuation: String,
    /// Distance below which it is not attenuated.
    pub minimum_distance: f32,
    /// Distance beyond which it is silent.
    pub maximum_distance: f32,
    /// Inner cone angle in degrees.
    pub cone_inner_degrees: f32,
    /// Outer cone angle in degrees.
    pub cone_outer_degrees: f32,
    /// Gain outside the outer cone.
    pub cone_outer_gain: f32,
    /// Whether it shifts pitch with motion.
    pub doppler: bool,
    /// Strength of the shift.
    pub doppler_scale: f32,
    /// Share sent to the reverb.
    pub reverb_send: f32,
    /// Voice priority.
    pub priority: i32,
    /// Whether obstruction dampens it.
    pub occlusion: bool,
    /// Whether it starts playing when created.
    pub autoplay: bool,
}

/// An audio listener, kept as data.
#[derive(Clone, Debug, PartialEq)]
pub struct AudioListenerRecord {
    /// The global transform.
    pub transform: Transform,
    /// Whether the listener is enabled.
    pub enabled: bool,
    /// Gain.
    pub gain: f32,
    /// Whether it asks to be the active listener.
    pub active: bool,
}

/// An audio zone, kept as data.
#[derive(Clone, Debug, PartialEq)]
pub struct AudioZoneRecord {
    /// The global transform.
    pub transform: Transform,
    /// Whether the zone is enabled.
    pub enabled: bool,
    /// Half the size of the box along each axis.
    pub half_extents: Vec3,
    /// Priority among overlapping zones.
    pub priority: i32,
    /// Whether it silences lower zones.
    pub exclusive: bool,
    /// Distance over which it fades in.
    pub transition_distance: f32,
    /// Seconds a change of zone takes.
    pub transition_seconds: f32,
    /// Share sent to the reverb.
    pub reverb_send: f32,
    /// Seconds the reverb rings.
    pub reverb_decay: f32,
    /// Damping of the reverb.
    pub reverb_damping: f32,
    /// Damping of high frequencies.
    pub high_frequency_damping: f32,
    /// Gain of the ambience.
    pub ambient_gain: f32,
    /// The ambience it plays.
    pub ambience: AssetReference,
}

/// A clip an animation player lists.
#[derive(Clone, Debug, PartialEq)]
pub struct PlayerClip {
    /// The name the player knows the clip by.
    pub name: String,
    /// The clip asset.
    pub asset: AssetReference,
}

/// An animation player, kept as data.
#[derive(Clone, Debug, PartialEq)]
pub struct AnimationPlayerRecord {
    /// Whether the player is enabled.
    pub enabled: bool,
    /// The clips in order.
    pub clips: Vec<PlayerClip>,
    /// Speed scale.
    pub speed: f32,
    /// Seconds clips blend over.
    pub blend: f32,
    /// Seconds of automatic capture; zero for none.
    pub capture: f32,
    /// The path of the root motion target.
    pub root_motion: String,
    /// The clip to start with.
    pub autoplay: String,
}
