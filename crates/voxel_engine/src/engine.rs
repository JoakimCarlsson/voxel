//! Starting an engine run: the options of the command line, the window and the
//! renderer, the scene and the application, and the frame loop that drives
//! them to the end.
//!
//! A run that cannot start cleans up what it created, reports why on the
//! standard error and exits with a failure.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use voxel_audio::{Backend, WorldConfig};
use voxel_audio_device::AudioConfig;
use voxel_core::{LoopConfig, LoopError, Zone, run_frame_loop};
use voxel_diagnostic::{active, names};
use voxel_document::{mount_pack, read_project_text};
use voxel_window::WindowDescriptor;

use crate::app::App;
use crate::desktop;
use crate::error::{EngineError, EngineResult};
use crate::host::Host;
use crate::host_input::new_input_map;
use crate::host_profile::ProfilerSession;
use crate::host_render::RenderHost;
use crate::host_ui::InterfaceHost;
use crate::host_window::WindowHost;
use crate::registry::ComponentRegistry;
use crate::simulation::Simulation;

pub use voxel_window::WindowMode;

/// How the window of a run is created.
pub type WindowConfig = WindowDescriptor;

/// Startup options of a run.
#[derive(Clone, Debug)]
pub struct RunOptions {
    /// How the window is created; its size is also the size of a headless
    /// render.
    pub window: WindowConfig,
    /// The asset root; empty is the asset root of the `project.voxel` beside
    /// the executable, and the current directory without one.
    pub project_root: PathBuf,
    /// The scene opened at startup, relative to the project root; empty opens
    /// the startup scene of the `project.voxel` beside the executable, and
    /// none without one or with an explicit project root.
    pub startup_scene: PathBuf,
    /// Where the screenshot is written; empty takes none.
    pub screenshot: PathBuf,
    /// Frames rendered before the screenshot is taken.
    pub screenshot_frame: u64,
    /// Frames to run, 0 for no limit.
    pub max_frames: u64,
    /// Where the profile capture is written; empty records none.
    pub profile: PathBuf,
    /// Leading frames of a profile flagged as warmup.
    pub profile_warmup: u64,
    /// Whether the run ends once the screenshot is written.
    pub quit_after_screenshot: bool,
    /// Whether to render offscreen without a window.
    pub headless: bool,
    /// Whether the swapchain waits for vertical sync.
    pub vsync: bool,
    /// Whether every frame advances by a fixed delta instead of the clock.
    pub fixed_frame_time: bool,
    /// Whether the editor streams environment settings through standard input.
    pub live_environment: bool,
}

impl Default for RunOptions {
    /// A run in a default window, synchronised to the display, that runs until
    /// the window closes.
    fn default() -> Self {
        Self {
            window: WindowConfig::default(),
            project_root: PathBuf::new(),
            startup_scene: PathBuf::new(),
            screenshot: PathBuf::new(),
            screenshot_frame: 0,
            max_frames: 0,
            profile: PathBuf::new(),
            profile_warmup: 0,
            quit_after_screenshot: true,
            headless: false,
            vsync: true,
            fixed_frame_time: false,
            live_environment: false,
        }
    }
}

/// The bytes of an argument, which paths keep exactly where the platform allows.
fn argument_bytes(argument: &OsString) -> Vec<u8> {
    #[cfg(unix)]
    {
        std::os::unix::ffi::OsStrExt::as_bytes(argument.as_os_str()).to_vec()
    }
    #[cfg(not(unix))]
    {
        argument.to_string_lossy().into_owned().into_bytes()
    }
}

/// The path the bytes of an argument name.
fn path_from_bytes(bytes: Vec<u8>) -> PathBuf {
    #[cfg(unix)]
    {
        PathBuf::from(<OsString as std::os::unix::ffi::OsStringExt>::from_vec(
            bytes,
        ))
    }
    #[cfg(not(unix))]
    {
        PathBuf::from(String::from_utf8_lossy(&bytes).into_owned())
    }
}

/// Parses the command line, the program name first, into run options.
///
/// The flags are `--project <dir>`, `--scene <path>`, `--screenshot <png>`,
/// `--after <frames>`, `--frames <count>`, `--profile <file>`,
/// `--profile-warmup <frames>`, `--headless`, `--no-vsync`,
/// `--fixed-frame-time`, `--live-environment`, `--wid <window>`, `--width <pixels>` and
/// `--height <pixels>`. Without `--project` and `--scene`, the startup scene
/// is the one the `project.voxel` beside the executable names, the first
/// scene chosen when publishing, so a published game knows the scene it
/// starts in before `run`.
pub fn parse_run_options(arguments: impl IntoIterator<Item = OsString>) -> RunOptions {
    let bytes: Vec<Vec<u8>> = arguments
        .into_iter()
        .map(|argument| argument_bytes(&argument))
        .collect();
    let parsed = voxel_core::parse_run_options(&bytes);
    let live_environment = bytes
        .iter()
        .any(|argument| argument == b"--live-environment");
    let project_root = path_from_bytes(parsed.project_root);
    let mut startup_scene = path_from_bytes(parsed.startup_scene);
    if project_root.as_os_str().is_empty()
        && startup_scene.as_os_str().is_empty()
        && let Some(shipped) = shipped_project()
    {
        startup_scene = shipped.startup_scene;
    }
    RunOptions {
        window: WindowConfig {
            width: u32::try_from(parsed.width).unwrap_or(0),
            height: u32::try_from(parsed.height).unwrap_or(0),
            embed_parent: parsed.embed_handle,
            ..WindowConfig::default()
        },
        project_root,
        startup_scene,
        screenshot: path_from_bytes(parsed.screenshot),
        screenshot_frame: parsed.screenshot_frame,
        max_frames: parsed.max_frames,
        profile: path_from_bytes(parsed.profile),
        profile_warmup: parsed.profile_warmup,
        headless: parsed.headless,
        vsync: parsed.vsync,
        fixed_frame_time: parsed.fixed_frame_time,
        live_environment,
        ..RunOptions::default()
    }
}

/// Forgets the desktop state of a run when it ends, however it ends.
struct DesktopBinding;

impl Drop for DesktopBinding {
    /// Forgets the window and the dialogs still open.
    fn drop(&mut self) {
        desktop::release();
    }
}

/// Runs the engine loop in a window with default options.
pub fn run_with_window(
    app: &mut dyn App,
    registry: ComponentRegistry,
    window: WindowConfig,
) -> ExitCode {
    run(
        app,
        registry,
        &RunOptions {
            window,
            ..RunOptions::default()
        },
    )
}

/// Runs the engine loop with explicit options until the window closes, the
/// frame limit is reached, the screenshot is written or the application asks to
/// exit. A failure is reported on the standard error and exits with a failure
/// code.
pub fn run(app: &mut dyn App, registry: ComponentRegistry, options: &RunOptions) -> ExitCode {
    match run_to_end(app, registry, options) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("voxel: {error}");
            ExitCode::FAILURE
        }
    }
}

/// The window and the renderer of a run.
fn create_frontend(options: &RunOptions) -> EngineResult<(Option<WindowHost>, RenderHost)> {
    let size = (options.window.width.max(1), options.window.height.max(1));
    if options.headless {
        let _zone = Zone::open(names::intern("renderer"));
        return Ok((None, RenderHost::create(None, size, options.vsync)?));
    }
    let window = {
        let _zone = Zone::open(names::intern("window"));
        WindowHost::create(options.window.clone())?
    };
    let _zone = Zone::open(names::intern("renderer"));
    let render = RenderHost::create(Some(window.window()), size, options.vsync)?;
    Ok((Some(window), render))
}

/// Opens the audio device for the scene's audio, which stays silent when none
/// opens.
fn open_audio_device(simulation: &mut Simulation) -> EngineResult {
    let _zone = Zone::open(names::intern("audio device"));
    let config = AudioConfig {
        world: WorldConfig {
            backend: Backend::Device,
            ..WorldConfig::default()
        },
        device_name: String::new(),
    };
    simulation.scene.configure_audio(&config)?;
    if !simulation.scene.audio_device_open() {
        eprintln!(
            "voxel: audio is silent: {}",
            simulation.scene.audio().diagnostic()
        );
    }
    Ok(())
}

/// The name of the settings file a published game carries beside its
/// executable.
const SETTINGS_NAME: &str = "project.voxel";

/// Where a published game keeps its assets and which scene it starts in.
#[derive(Debug, PartialEq, Eq)]
struct ShippedProject {
    /// The directory the assets live in, or the asset pack that holds them.
    asset_root: PathBuf,
    /// The scene the game starts in, relative to the asset root; empty for
    /// none.
    startup_scene: PathBuf,
}

/// The layout the text of a settings file in a directory describes.
fn shipped_layout(directory: &Path, source: &[u8]) -> ShippedProject {
    let settings = read_project_text(source, "");
    ShippedProject {
        asset_root: directory.join(&settings.asset_root),
        startup_scene: PathBuf::from(settings.startup_scene),
    }
}

/// The project published beside the running executable; `None` when no
/// settings file lies there, as in a development build.
fn shipped_project() -> Option<ShippedProject> {
    let executable = std::env::current_exe().ok()?;
    let directory = executable.parent()?;
    let source = std::fs::read(directory.join(SETTINGS_NAME)).ok()?;
    Some(shipped_layout(directory, &source))
}

/// The asset root and the startup scene of a run: the options where they name
/// a project root, then the project published beside the executable, then the
/// current directory. The options' scene wins; without one a published game
/// starts in its first scene. A published asset root that is a file is the
/// game's asset pack, which is mounted so the assets are read from it.
///
/// # Errors
///
/// When the asset pack cannot be mounted, or the current directory is needed
/// and there is none.
fn resolve_project(options: &RunOptions) -> EngineResult<(PathBuf, PathBuf)> {
    if !options.project_root.as_os_str().is_empty() {
        return Ok((options.project_root.clone(), options.startup_scene.clone()));
    }
    let Some(shipped) = shipped_project() else {
        let root = std::env::current_dir()
            .map_err(|problem| EngineError::new(format!("No current directory: {problem}")))?;
        return Ok((root, options.startup_scene.clone()));
    };
    if shipped.asset_root.is_file() {
        mount_pack(&shipped.asset_root).map_err(EngineError::new)?;
    }
    let scene = if options.startup_scene.as_os_str().is_empty() {
        shipped.startup_scene
    } else {
        options.startup_scene.clone()
    };
    Ok((shipped.asset_root, scene))
}

/// Loads the startup scene, when one is named, and starts the application.
fn start_game(
    app: &mut dyn App,
    simulation: &mut Simulation,
    startup_scene: &Path,
) -> EngineResult {
    if !startup_scene.as_os_str().is_empty() {
        let _zone = Zone::open(names::intern("startup scene"));
        simulation.load_scene_file(startup_scene)?;
    }
    let _zone = Zone::open(names::intern("game start"));
    simulation.start(app)
}

/// What the frame loop is told about a run.
fn loop_config(app: &dyn App, options: &RunOptions) -> LoopConfig {
    LoopConfig {
        headless: options.headless,
        fixed_frame_time: options.fixed_frame_time,
        audible: app.plays_audio(),
        screenshot: !options.screenshot.as_os_str().is_empty(),
        screenshot_frame: options.screenshot_frame,
        quit_after_screenshot: options.quit_after_screenshot,
        max_frames: options.max_frames,
        profile_warmup: options.profile_warmup,
        width: i32::try_from(options.window.width).unwrap_or(i32::MAX),
        height: i32::try_from(options.window.height).unwrap_or(i32::MAX),
    }
}

/// Builds everything a run needs, drives the frame loop and tears the
/// behaviours down, returning the first failure.
fn run_to_end(
    app: &mut dyn App,
    registry: ComponentRegistry,
    options: &RunOptions,
) -> EngineResult {
    active::thread_name(names::intern("main"));
    let profiler = ProfilerSession::start(&options.profile).map_err(EngineError::new)?;
    profiler.begin_startup();
    let _binding = DesktopBinding;
    let (window, render) = create_frontend(options)?;
    desktop::bind_window(window.as_ref().map(|host| host.window().clone()));

    let mut input_map = new_input_map();
    app.configure_input(&mut input_map);
    let input = voxel_input::State::new(&input_map);
    let (project_root, startup_scene) = resolve_project(options)?;
    let mut simulation = {
        let _zone = Zone::open(names::intern("asset library"));
        Simulation::new(registry, project_root, input)
    };
    simulation.configure(app);
    if !options.headless {
        InterfaceHost::enable_drawing(&mut simulation.scene);
        if app.plays_audio() {
            open_audio_device(&mut simulation)?;
        }
    }
    start_game(app, &mut simulation, &startup_scene)?;
    profiler.end_frame();

    let config = loop_config(app, options);
    let mut host = Host::new(
        app,
        simulation,
        input_map,
        render,
        window,
        profiler,
        options.screenshot.clone(),
    );
    if options.live_environment {
        host.enable_live_environment();
    }
    let outcome = run_frame_loop(&mut host, &config);
    let shutdown = host.simulation.shutdown();
    match outcome {
        Ok(()) => shutdown,
        Err(LoopError::Host) => Err(host
            .take_failure()
            .unwrap_or_else(|| EngineError::new("The frame loop failed"))),
        Err(LoopError::Message(message)) => Err(EngineError::new(message)),
    }
}

/// Tests of the layout a published game's settings file describes.
#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::{ShippedProject, shipped_layout};

    /// The asset root is taken below the executable's directory and the
    /// startup scene as written.
    #[test]
    fn shipped_layout_reads_the_asset_root_and_the_startup_scene() {
        let layout = shipped_layout(
            Path::new("game"),
            b"asset_root = assets\nstartup_scene = scenes/main.scene\n",
        );
        assert_eq!(
            layout,
            ShippedProject {
                asset_root: PathBuf::from("game").join("assets"),
                startup_scene: PathBuf::from("scenes/main.scene"),
            }
        );
    }

    /// A settings file naming neither keeps the directory and starts no scene.
    #[test]
    fn shipped_layout_defaults_to_the_directory_and_no_scene() {
        let layout = shipped_layout(Path::new("game"), b"name = Game\n");
        assert_eq!(layout.asset_root, PathBuf::from("game").join("."));
        assert!(layout.startup_scene.as_os_str().is_empty());
    }
}
