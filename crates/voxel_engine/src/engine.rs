//! Starting an engine run: the options of the command line, the window and the
//! renderer, the scene and the application, and the frame loop that drives
//! them to the end.
//!
//! A run that cannot start cleans up what it created, reports why on the
//! standard error and exits with a failure.

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::ExitCode;

use voxel_audio::{Backend, WorldConfig};
use voxel_audio_device::AudioConfig;
use voxel_core::{LoopConfig, LoopError, Zone, run_frame_loop};
use voxel_diagnostic::{active, names};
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
    /// The asset root; empty is the current directory.
    pub project_root: PathBuf,
    /// The scene opened at startup, relative to the project root; empty opens
    /// none.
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
/// `--height <pixels>`.
pub fn parse_run_options(arguments: impl IntoIterator<Item = OsString>) -> RunOptions {
    let bytes: Vec<Vec<u8>> = arguments
        .into_iter()
        .map(|argument| argument_bytes(&argument))
        .collect();
    let parsed = voxel_core::parse_run_options(&bytes);
    let live_environment = bytes
        .iter()
        .any(|argument| argument == b"--live-environment");
    RunOptions {
        window: WindowConfig {
            width: u32::try_from(parsed.width).unwrap_or(0),
            height: u32::try_from(parsed.height).unwrap_or(0),
            embed_parent: parsed.embed_handle,
            ..WindowConfig::default()
        },
        project_root: path_from_bytes(parsed.project_root),
        startup_scene: path_from_bytes(parsed.startup_scene),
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

/// Loads the startup scene and starts the application.
fn start_game(
    app: &mut dyn App,
    simulation: &mut Simulation,
    options: &RunOptions,
) -> EngineResult {
    if !options.startup_scene.as_os_str().is_empty() {
        let _zone = Zone::open(names::intern("startup scene"));
        simulation.load_scene_file(&options.startup_scene)?;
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
    let project_root = if options.project_root.as_os_str().is_empty() {
        std::env::current_dir()
            .map_err(|problem| EngineError::new(format!("No current directory: {problem}")))?
    } else {
        options.project_root.clone()
    };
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
    start_game(app, &mut simulation, options)?;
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
