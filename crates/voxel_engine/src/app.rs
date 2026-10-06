//! The application a game implements and the context its callbacks receive.

use std::path::PathBuf;

use voxel_assets::AssetLibrary;
use voxel_input::{Map as InputMap, State as InputState};

use crate::Scene;
use crate::error::EngineResult;
use crate::runtime::Runtime;
use crate::timing::{FixedFrameInfo, FrameInfo};

/// A file dropped onto the window.
#[derive(Clone, Debug, PartialEq)]
pub struct FileDrop {
    /// The path of the file.
    pub path: PathBuf,
    /// Where it was dropped, in window pixels.
    pub position: [f32; 2],
}

/// The scene, runtime, assets and input handed to application callbacks.
pub struct AppContext<'a> {
    /// The scene.
    pub scene: &'a mut Scene,
    /// The scene runtime: behaviours, spawns, scene transitions and events.
    pub runtime: &'a mut Runtime,
    /// The assets of the project.
    pub assets: &'a mut AssetLibrary,
    /// The input state of the frame.
    pub input: &'a InputState,
}

/// A game or tool the engine loop drives.
///
/// A failing callback ends the loop, and the error is reported as the reason
/// the run failed.
pub trait App {
    /// Registers input actions and bindings. Called once before the input state
    /// is built from the map.
    fn configure_input(&mut self, _input_map: &mut InputMap) {}

    /// Called once after startup, with the startup scene loaded.
    ///
    /// # Errors
    ///
    /// The reason the game cannot start.
    fn start(&mut self, context: &mut AppContext<'_>) -> EngineResult;

    /// Called once per fixed physics step, before the behaviours' fixed update.
    ///
    /// # Errors
    ///
    /// The reason the step failed.
    fn fixed_update(
        &mut self,
        _context: &mut AppContext<'_>,
        _frame: &FixedFrameInfo,
    ) -> EngineResult {
        Ok(())
    }

    /// Called once per rendered frame, before the behaviours' update.
    ///
    /// # Errors
    ///
    /// The reason the frame failed.
    fn update(&mut self, context: &mut AppContext<'_>, frame: &FrameInfo) -> EngineResult;

    /// Called when a file is dropped onto the window.
    fn file_dropped(&mut self, _drop: &FileDrop) {}

    /// Whether the engine steps the physics.
    fn simulates_physics(&self) -> bool {
        true
    }

    /// Whether the engine plays audio.
    fn plays_audio(&self) -> bool {
        true
    }

    /// Whether the engine plays animation.
    fn plays_animation(&self) -> bool {
        true
    }

    /// Whether the engine simulates particles.
    fn plays_particles(&self) -> bool {
        true
    }

    /// Whether the application asks the loop to exit.
    fn wants_exit(&self) -> bool {
        false
    }
}
