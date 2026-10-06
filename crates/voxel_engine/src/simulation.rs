//! The state of a running game and the steps of a frame that touch it, which a
//! frame loop calls in the order `voxel_core` decides.

use std::path::{Path, PathBuf};

use voxel_assets::AssetLibrary;
use voxel_input::State as InputState;
use voxel_stage::SceneAudioStats;

use crate::Scene;
use crate::app::{App, AppContext};
use crate::error::{EngineError, EngineResult};
use crate::registry::ComponentRegistry;
use crate::runtime::Runtime;
use crate::scene_file::load_scene;
use crate::services::Services;
use crate::timing::{FixedFrameInfo, FrameInfo};

/// The scene, its runtime, the assets and the input of a running game.
///
/// Each method is one step of the frame loop, named after the loop's op that
/// performs it: the application's callbacks and the runtime's run in the order
/// the loop gives them, and none of them needs a window or a graphics device.
pub struct Simulation {
    /// The live scene.
    pub scene: Scene,
    /// The behaviours, spawns and scene transitions of the scene.
    pub runtime: Runtime,
    /// The assets of the project.
    pub assets: AssetLibrary,
    /// The input state; the frame loop's host feeds it the window's events.
    pub input: InputState,
}

impl Simulation {
    /// Creates an empty scene with a runtime over the registry and the assets of
    /// the project rooted at a directory.
    pub fn new(registry: ComponentRegistry, project_root: PathBuf, input: InputState) -> Self {
        Self {
            scene: Scene::new(),
            runtime: Runtime::new(registry),
            assets: AssetLibrary::new(project_root),
            input,
        }
    }

    /// Applies what the application says of itself: whether animations and
    /// particles play and whether audio is silenced.
    pub fn configure(&mut self, app: &dyn App) {
        self.runtime.set_animating(app.plays_animation());
        self.runtime.set_playing_particles(app.plays_particles());
        if !app.plays_audio() {
            self.scene.audio_mut().set_suspended(true);
        }
    }

    /// Loads a scene file, relative to the project root, as the scene.
    ///
    /// # Errors
    ///
    /// When the file cannot be read or the scene does not load.
    pub fn load_scene_file(&mut self, path: &Path) -> EngineResult {
        let asset = load_scene(&self.assets.root().join(path))?;
        let mut services = Services {
            scene: &mut self.scene,
            assets: &mut self.assets,
            input: &self.input,
        };
        self.runtime.load(&mut services, &asset)
    }

    /// The timing of a fixed step: the physics world's step count is the index.
    pub fn fixed_info(&self, elapsed_seconds: f64, step_seconds: f32) -> FixedFrameInfo {
        FixedFrameInfo {
            elapsed_seconds,
            step_seconds,
            step_index: self.scene.physics().step_index(),
        }
    }

    /// Calls the application's start.
    ///
    /// # Errors
    ///
    /// The failure of the application.
    pub fn start(&mut self, app: &mut dyn App) -> EngineResult {
        app.start(&mut self.context())
    }

    /// Runs the application's fixed update.
    ///
    /// # Errors
    ///
    /// The failure of the application.
    pub fn game_fixed_update(&mut self, app: &mut dyn App, frame: &FixedFrameInfo) -> EngineResult {
        app.fixed_update(&mut self.context(), frame)
    }

    /// Runs the behaviours' fixed update.
    ///
    /// # Errors
    ///
    /// The failure of a behaviour.
    pub fn runtime_fixed_update(&mut self, frame: &FixedFrameInfo) -> EngineResult {
        let (runtime, mut services) = self.split();
        runtime.fixed_update(&mut services, frame)
    }

    /// Steps the physics, which also runs the destruction pass.
    ///
    /// # Errors
    ///
    /// When a step of the destruction pass fails.
    pub fn step_physics(&mut self) -> EngineResult {
        self.scene.step_physics().map_err(EngineError::from)
    }

    /// Delivers the step's physics events to the behaviours.
    ///
    /// # Errors
    ///
    /// The failure of a behaviour.
    pub fn physics_events(&mut self) -> EngineResult {
        let (runtime, mut services) = self.split();
        runtime.after_physics_step(&mut services)
    }

    /// Runs the application's update.
    ///
    /// # Errors
    ///
    /// The failure of the application.
    pub fn game_update(&mut self, app: &mut dyn App, frame: &FrameInfo) -> EngineResult {
        app.update(&mut self.context(), frame)
    }

    /// Runs the behaviours', animations' and particles' update.
    ///
    /// # Errors
    ///
    /// The failure of a behaviour.
    pub fn runtime_update(&mut self, frame: &FrameInfo) -> EngineResult {
        let (runtime, mut services) = self.split();
        runtime.update(&mut services, frame)
    }

    /// Runs the structural boundary: the one place where destruction, spawning
    /// and scene replacement happen.
    ///
    /// # Errors
    ///
    /// The failure of a behaviour or of the scene.
    pub fn structural_boundary(&mut self) -> EngineResult {
        let (runtime, mut services) = self.split();
        runtime.structural_boundary(&mut services)
    }

    /// Resolves the transforms and applies interpolation at `alpha`. These are
    /// the last two calls that touch the scene before the audio is submitted and
    /// the render frame built.
    pub fn resolve_transforms(&mut self, alpha: f32) {
        self.scene.resolve_transforms();
        self.scene.apply_transform_interpolation(alpha);
    }

    /// Submits the scene's audio for a frame of `delta_seconds`.
    pub fn submit_audio(&mut self, delta_seconds: f32) -> SceneAudioStats {
        self.scene.submit_scene_audio(delta_seconds)
    }

    /// Tears the behaviours down so that they see their own destruction. Call it
    /// when the loop has ended.
    ///
    /// # Errors
    ///
    /// The failure of a behaviour.
    pub fn shutdown(&mut self) -> EngineResult {
        let (runtime, mut services) = self.split();
        runtime.teardown(&mut services)
    }

    /// The context the application's callbacks receive.
    fn context(&mut self) -> AppContext<'_> {
        AppContext {
            scene: &mut self.scene,
            runtime: &mut self.runtime,
            assets: &mut self.assets,
            input: &self.input,
        }
    }

    /// The runtime and the objects it works on, borrowed apart.
    fn split(&mut self) -> (&mut Runtime, Services<'_>) {
        (
            &mut self.runtime,
            Services {
                scene: &mut self.scene,
                assets: &mut self.assets,
                input: &self.input,
            },
        )
    }
}
