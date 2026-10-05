//! The frame loop: the order of one frame's phases and the state that carries
//! from frame to frame.
//!
//! The loop owns the frame clock, the running and suspended flags, the mouse
//! mode and text input it last applied, and the decision of when to capture,
//! count and stop. Everything that touches an object the host owns, the
//! window, the scene, the renderer or the application, is an [`Op`] the loop
//! asks the [`LoopHost`] to perform, so the sequence in which the host's
//! objects are touched is written once, here.

use voxel_diagnostic::{active, names};

use crate::clock::{FrameClock, StepMode};

/// The window event kind of a quit request.
const EVENT_QUIT: u32 = 0;
/// The window event kind of a close request.
const EVENT_CLOSE_REQUESTED: u32 = 1;
/// The window event kind of a resize.
const EVENT_RESIZED: u32 = 2;
/// The window event kind of a minimize.
const EVENT_MINIMIZED: u32 = 3;
/// The window event kind of a restore.
const EVENT_RESTORED: u32 = 4;
/// The window event kind of an occlusion.
const EVENT_OCCLUDED: u32 = 5;
/// The window event kind of an expose.
const EVENT_EXPOSED: u32 = 6;
/// The window event kind of a scale change.
const EVENT_SCALE_CHANGED: u32 = 17;

/// What [`Io::value`] holds when a poll found no event.
pub const NO_EVENT: u32 = u32::MAX;

/// How long a suspended or zero-sized window waits for an event, in
/// milliseconds.
const SUSPENDED_WAIT_MILLISECONDS: i32 = 100;

/// A step the host performs on the objects it owns.
#[repr(u32)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Op {
    /// Opens the profiler's frame `index`; `value` is 1 for a warmup frame.
    BeginProfileFrame = 0,
    /// Closes the profiler's open frame.
    EndProfileFrame = 1,
    /// Starts the frame's input state.
    BeginInputFrame = 2,
    /// Polls one window event, dispatches it to the interface and the input,
    /// and answers its kind in `value`, or [`NO_EVENT`].
    PollEvent = 3,
    /// Pumps the file dialogs.
    PumpDialogs = 4,
    /// Reads the drawable size into `width` and `height`; `value` is 0 on
    /// failure.
    DrawableSize = 5,
    /// Waits `width` milliseconds for one event and answers like
    /// [`Op::PollEvent`].
    WaitEvent = 6,
    /// Reads the window size into `width` and `height`; `value` is 0 on
    /// failure.
    WindowSize = 7,
    /// Gives the input and the interface the viewport `width` by `height`.
    SetViewport = 8,
    /// Answers the mouse mode the input wants in `value`.
    MouseMode = 9,
    /// Applies the mouse mode in `value` to the window.
    ApplyMouseMode = 10,
    /// Answers in `value` whether text input is wanted.
    WantsTextInput = 11,
    /// Turns text input on or off, as `value`.
    SetTextInput = 12,
    /// Routes the interface events queued so far.
    ProcessUiEvents = 13,
    /// Answers the render resolution in `width` and `height`; zero when none
    /// is requested.
    RenderResolution = 14,
    /// Answers the fixed step, the most steps a frame may run, the step mode
    /// and the single steps requested.
    PhysicsSettings = 15,
    /// Subtracts the single steps consumed, `value`, from the request.
    ConsumeSingleSteps = 16,
    /// Starts a fixed step in the input.
    BeginFixedStep = 17,
    /// Runs the application's fixed update.
    GameFixedUpdate = 18,
    /// Runs the behaviours' fixed update and ends the fixed step in the input.
    RuntimeFixedUpdate = 19,
    /// Steps the physics.
    StepPhysics = 20,
    /// Delivers the step's physics events.
    PhysicsEvents = 21,
    /// Starts the interface frame.
    UiBegin = 22,
    /// Runs the application's update.
    GameUpdate = 23,
    /// Runs the behaviours', animations' and particles' update.
    RuntimeUpdate = 24,
    /// Resolves the interface hierarchy and lays the interface out.
    UiLayout = 25,
    /// Draws the interface and ends its frame.
    UiDraw = 26,
    /// Notes the queued destroys and recent changes the counters report.
    SnapshotCounts = 27,
    /// Runs the structural boundary.
    StructuralBoundary = 28,
    /// Resolves the transforms and applies interpolation at `alpha`.
    ResolveTransforms = 29,
    /// Submits the scene's audio for `delta_seconds`.
    SubmitAudio = 30,
    /// Builds the render frame at `width` by `height`.
    BuildRenderFrame = 31,
    /// Notes the interface's draw statistics for the counters.
    SnapshotUiDraw = 32,
    /// Records the per-frame profile counters.
    RecordCounters = 33,
    /// Restarts the allocation baseline the counters measure from.
    ResetAllocations = 34,
    /// Submits the interface at `width` by `height` pixels.
    SubmitInterface = 35,
    /// Answers in `value` whether a capture is waiting.
    CapturePending = 36,
    /// Asks the renderer for a capture.
    RequestCapture = 37,
    /// Draws at `width` by `height` pixels with the render extent
    /// `extra_width` by `extra_height`.
    Draw = 38,
    /// Takes a finished capture and answers in `value` whether there was one.
    TakeCapture = 39,
    /// Saves the capture taken.
    SaveScreenshot = 40,
    /// Marks the end of the frame for an external profiler.
    FrameMark = 41,
    /// Answers in `value` whether the application wants to exit.
    WantsExit = 42,
    /// Asks the renderer to resize its target.
    RequestResize = 43,
    /// Collects the outstanding GPU profile data, closes the capture and
    /// releases the desktop resources.
    Finish = 44,
}

/// What the loop and the host pass each other for one [`Op`]. Every field an
/// op does not name is left alone.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Io {
    /// Seconds the frame advances by.
    pub delta_seconds: f32,
    /// The fixed step, or the interpolation alpha, as the op names it.
    pub step_seconds: f32,
    /// How far between the last fixed step and the next the frame is.
    pub alpha: f32,
    /// Width over height of the render resolution.
    pub aspect_ratio: f32,
    /// Seconds since the first frame.
    pub elapsed_seconds: f64,
    /// Frames before this one.
    pub frame_index: u64,
    /// A flag, a kind or a count, as the op names it.
    pub value: u32,
    /// Fixed steps this frame ran.
    pub physics_steps: u32,
    /// A width, as the op names it.
    pub width: i32,
    /// A height, as the op names it.
    pub height: i32,
    /// A second width, as the op names it.
    pub extra_width: i32,
    /// A second height, as the op names it.
    pub extra_height: i32,
    /// The most fixed steps a frame may run.
    pub max_steps: u32,
    /// The step mode: 0 idle, 1 paused, 2 running.
    pub mode: u32,
    /// Single steps requested while paused.
    pub single_steps: u32,
    /// Keeps the struct's size a multiple of its alignment.
    pub padding: u32,
}

const _: () = assert!(size_of::<Io>() == 72);

/// Why the loop stopped before it finished.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum LoopError {
    /// The host failed an op and kept the reason itself.
    Host,
    /// The loop failed with a message.
    Message(String),
}

/// Performs the loop's ops on the objects the host owns.
pub trait LoopHost {
    /// Performs `op`, reading and writing `io`. An error is a failure the host
    /// has kept the reason of.
    fn perform(&mut self, op: Op, io: &mut Io) -> Result<(), LoopError>;
}

/// What the loop is told about the run.
#[derive(Clone, Copy, Debug, Default)]
pub struct LoopConfig {
    /// Whether there is no window.
    pub headless: bool,
    /// Whether every frame advances by a fixed delta.
    pub fixed_frame_time: bool,
    /// Whether the scene's audio is submitted.
    pub audible: bool,
    /// Whether a screenshot is wanted.
    pub screenshot: bool,
    /// Frames rendered before the screenshot is requested.
    pub screenshot_frame: u64,
    /// Whether the loop ends once the screenshot is written.
    pub quit_after_screenshot: bool,
    /// Frames to run, 0 for no limit.
    pub max_frames: u64,
    /// Leading frames flagged as warmup.
    pub profile_warmup: u64,
    /// The window width, which is the size of a headless render.
    pub width: i32,
    /// The window height, which is the size of a headless render.
    pub height: i32,
}

/// A profile zone that closes when it goes out of scope.
struct Zone(i32);

impl Zone {
    /// Opens the zone `name` on the calling thread's profiler.
    fn open(name: u32) -> Self {
        Self(active::begin_scope(name))
    }
}

impl Drop for Zone {
    /// Closes the zone.
    fn drop(&mut self) {
        active::end_scope(self.0);
    }
}

/// The interned names of the zones the loop opens.
struct ZoneNames {
    /// Polling the window events.
    events: u32,
    /// One frame's physics.
    physics: u32,
    /// One fixed step.
    fixed_step: u32,
    /// The application's fixed update.
    game_fixed_update: u32,
    /// The physics step.
    physics_step: u32,
    /// The step's physics events.
    physics_events: u32,
    /// Starting the interface frame.
    ui_begin: u32,
    /// The update phase.
    update: u32,
    /// The application's update.
    game_update: u32,
    /// The interface layout.
    ui_layout: u32,
    /// The interface draw.
    ui: u32,
    /// The structural boundary.
    structural_boundary: u32,
    /// The audio submission.
    audio: u32,
    /// Building the render frame.
    build_render_frame: u32,
    /// Submitting the interface.
    submit_interface: u32,
    /// Saving a screenshot.
    save_screenshot: u32,
}

impl ZoneNames {
    /// Interns every name.
    fn intern() -> Self {
        Self {
            events: names::intern("events"),
            physics: names::intern("physics"),
            fixed_step: names::intern("fixed step"),
            game_fixed_update: names::intern("game fixed update"),
            physics_step: names::intern("physics step"),
            physics_events: names::intern("physics events"),
            ui_begin: names::intern("ui begin"),
            update: names::intern("update"),
            game_update: names::intern("game update"),
            ui_layout: names::intern("ui layout"),
            ui: names::intern("ui"),
            structural_boundary: names::intern("structural boundary"),
            audio: names::intern("audio"),
            build_render_frame: names::intern("build render frame"),
            submit_interface: names::intern("submit interface"),
            save_screenshot: names::intern("save screenshot"),
        }
    }
}

/// The state that carries from one frame to the next.
struct State {
    /// Whether the loop goes on after the current frame.
    running: bool,
    /// Whether the window is not visible.
    suspended: bool,
    /// The mouse mode last applied to the window.
    applied_mouse_mode: u32,
    /// Whether text input is on.
    text_input: bool,
}

/// Whether a window event kind asks to quit.
const fn is_close(kind: u32) -> bool {
    kind == EVENT_QUIT || kind == EVENT_CLOSE_REQUESTED
}

/// Whether a window event kind changes the drawable size.
const fn is_resize(kind: u32) -> bool {
    kind == EVENT_RESIZED || kind == EVENT_SCALE_CHANGED || kind == EVENT_RESTORED
}

/// Whether a window event kind stops the window being visible.
const fn is_suspend(kind: u32) -> bool {
    kind == EVENT_MINIMIZED || kind == EVENT_OCCLUDED
}

/// Whether a window event kind makes the window visible again.
const fn is_resume(kind: u32) -> bool {
    kind == EVENT_RESTORED || kind == EVENT_EXPOSED
}

/// Runs the frame loop until the window closes, the frame limit is reached,
/// the screenshot is written or the application asks to exit, then finishes.
///
/// # Errors
///
/// Returns the failure of an op, or a message when the window size cannot be
/// read. The loop does not finish then.
pub fn run_frame_loop(host: &mut dyn LoopHost, config: &LoopConfig) -> Result<(), LoopError> {
    let zones = ZoneNames::intern();
    let mut clock = FrameClock::new(config.headless || config.fixed_frame_time);
    let mut state = State {
        running: true,
        suspended: false,
        applied_mouse_mode: 0,
        text_input: false,
    };
    while state.running {
        run_frame(host, config, &zones, &mut clock, &mut state)?;
    }
    host.perform(Op::Finish, &mut Io::default())
}

/// Performs `op` with nothing to pass.
fn call(host: &mut dyn LoopHost, op: Op) -> Result<(), LoopError> {
    host.perform(op, &mut Io::default())
}

/// Performs `op` and returns the `value` it answers.
fn ask(host: &mut dyn LoopHost, op: Op) -> Result<u32, LoopError> {
    let mut io = Io::default();
    host.perform(op, &mut io)?;
    Ok(io.value)
}

/// Performs `op` with `value` as its argument.
fn tell(host: &mut dyn LoopHost, op: Op, value: u32) -> Result<(), LoopError> {
    host.perform(
        op,
        &mut Io {
            value,
            ..Io::default()
        },
    )
}

/// Performs `op` with a width and a height as its arguments.
fn tell_size(host: &mut dyn LoopHost, op: Op, width: i32, height: i32) -> Result<(), LoopError> {
    host.perform(
        op,
        &mut Io {
            width,
            height,
            ..Io::default()
        },
    )
}

/// Performs `op` and returns the width and height it answers, or `None` when
/// it answers failure.
fn ask_size(host: &mut dyn LoopHost, op: Op) -> Result<Option<(i32, i32)>, LoopError> {
    let mut io = Io::default();
    host.perform(op, &mut io)?;
    Ok((io.value != 0).then_some((io.width, io.height)))
}

/// Applies what an event kind means to the loop.
fn observe_event(host: &mut dyn LoopHost, state: &mut State, kind: u32) -> Result<(), LoopError> {
    if is_close(kind) {
        state.running = false;
    } else if is_resize(kind) {
        call(host, Op::RequestResize)?;
    }
    if is_suspend(kind) {
        state.suspended = true;
    } else if is_resume(kind) {
        state.suspended = false;
    }
    Ok(())
}

/// Performs a poll or wait op and applies the event it found.
fn take_event(
    host: &mut dyn LoopHost,
    state: &mut State,
    op: Op,
    wait_milliseconds: i32,
) -> Result<bool, LoopError> {
    let mut io = Io {
        width: wait_milliseconds,
        ..Io::default()
    };
    host.perform(op, &mut io)?;
    if io.value == NO_EVENT {
        return Ok(false);
    }
    observe_event(host, state, io.value)?;
    Ok(true)
}

/// The failure of a size the window would not give.
fn size_unreadable() -> LoopError {
    LoopError::Message("Could not read the window size".to_owned())
}

/// Routes the events of one frame to the host and applies what they mean.
fn pump_events(
    host: &mut dyn LoopHost,
    zones: &ZoneNames,
    state: &mut State,
) -> Result<(), LoopError> {
    let _zone = Zone::open(zones.events);
    while take_event(host, state, Op::PollEvent, 0)? {}
    call(host, Op::PumpDialogs)
}

/// Gives the window the mouse mode the input wants when it differs from what
/// was last applied.
fn apply_mouse_mode(host: &mut dyn LoopHost, state: &mut State) -> Result<(), LoopError> {
    let mouse_mode = ask(host, Op::MouseMode)?;
    if mouse_mode != state.applied_mouse_mode {
        state.applied_mouse_mode = mouse_mode;
        tell(host, Op::ApplyMouseMode, mouse_mode)?;
    }
    Ok(())
}

/// Turns text input on or off when the interface's wish differs from what was
/// last applied.
fn apply_text_input(host: &mut dyn LoopHost, state: &mut State) -> Result<(), LoopError> {
    let wanted = ask(host, Op::WantsTextInput)? != 0;
    if wanted != state.text_input {
        state.text_input = wanted;
        tell(host, Op::SetTextInput, u32::from(wanted))?;
    }
    Ok(())
}

/// Runs the fixed steps the frame owes and returns how far between the last
/// step and the next the frame is.
fn run_physics(
    host: &mut dyn LoopHost,
    zones: &ZoneNames,
    clock: &mut FrameClock,
    frame: &mut Io,
) -> Result<f32, LoopError> {
    let _zone = Zone::open(zones.physics);
    let mut settings = Io::default();
    host.perform(Op::PhysicsSettings, &mut settings)?;
    let mode = match settings.mode {
        0 => StepMode::Idle,
        1 => StepMode::Paused {
            single_steps: settings.single_steps,
        },
        _ => StepMode::Running,
    };
    let plan = clock.plan_steps(
        frame.delta_seconds,
        settings.step_seconds,
        settings.max_steps,
        mode,
    );
    if plan.consumed_single_steps != 0 {
        tell(host, Op::ConsumeSingleSteps, plan.consumed_single_steps)?;
    }
    let mut step = Io {
        elapsed_seconds: frame.elapsed_seconds,
        step_seconds: settings.step_seconds,
        ..Io::default()
    };
    for _ in 0..plan.steps {
        let _step_zone = Zone::open(zones.fixed_step);
        call(host, Op::BeginFixedStep)?;
        {
            let _game = Zone::open(zones.game_fixed_update);
            host.perform(Op::GameFixedUpdate, &mut step)?;
        }
        host.perform(Op::RuntimeFixedUpdate, &mut step)?;
        {
            let _physics = Zone::open(zones.physics_step);
            call(host, Op::StepPhysics)?;
        }
        let _events = Zone::open(zones.physics_events);
        call(host, Op::PhysicsEvents)?;
    }
    frame.physics_steps = plan.steps;
    frame.alpha = plan.alpha;
    Ok(plan.alpha)
}

/// Runs the application's, the behaviours' and the interface's update.
fn run_update(host: &mut dyn LoopHost, zones: &ZoneNames, frame: &mut Io) -> Result<(), LoopError> {
    let _zone = Zone::open(zones.update);
    {
        let _game = Zone::open(zones.game_update);
        host.perform(Op::GameUpdate, frame)?;
    }
    host.perform(Op::RuntimeUpdate, frame)?;
    let _layout = Zone::open(zones.ui_layout);
    call(host, Op::UiLayout)
}

/// Runs the frame's phases from the structural boundary to the draw: nothing
/// may touch the scene between building the render frame and drawing it.
fn present(
    host: &mut dyn LoopHost,
    config: &LoopConfig,
    zones: &ZoneNames,
    state: &mut State,
    frame: &Io,
    pixels: (i32, i32),
    render: (i32, i32),
) -> Result<(), LoopError> {
    let mut io = *frame;
    {
        let _zone = Zone::open(zones.structural_boundary);
        call(host, Op::StructuralBoundary)?;
    }
    host.perform(Op::ResolveTransforms, &mut io)?;
    if config.audible {
        let _zone = Zone::open(zones.audio);
        host.perform(Op::SubmitAudio, &mut io)?;
    }
    {
        let _zone = Zone::open(zones.build_render_frame);
        io.width = render.0;
        io.height = render.1;
        host.perform(Op::BuildRenderFrame, &mut io)?;
    }
    if !config.headless {
        call(host, Op::SnapshotUiDraw)?;
    }
    if active::profiling() {
        call(host, Op::RecordCounters)?;
    } else {
        call(host, Op::ResetAllocations)?;
    }
    if !config.headless {
        let _zone = Zone::open(zones.submit_interface);
        tell_size(host, Op::SubmitInterface, pixels.0, pixels.1)?;
    }
    draw(host, config, zones, state, frame, pixels, render)
}

/// Requests the screenshot when it is due, draws, and saves the capture when
/// one comes back.
fn draw(
    host: &mut dyn LoopHost,
    config: &LoopConfig,
    zones: &ZoneNames,
    state: &mut State,
    frame: &Io,
    pixels: (i32, i32),
    render: (i32, i32),
) -> Result<(), LoopError> {
    if config.screenshot
        && frame.frame_index + 1 > config.screenshot_frame
        && ask(host, Op::CapturePending)? == 0
    {
        call(host, Op::RequestCapture)?;
    }
    host.perform(
        Op::Draw,
        &mut Io {
            width: pixels.0,
            height: pixels.1,
            extra_width: render.0,
            extra_height: render.1,
            ..Io::default()
        },
    )?;
    if ask(host, Op::TakeCapture)? != 0 {
        let _zone = Zone::open(zones.save_screenshot);
        call(host, Op::SaveScreenshot)?;
        if config.quit_after_screenshot {
            state.running = false;
        }
    }
    Ok(())
}

/// Runs one frame, or the wait that stands in for it while the window is not
/// visible.
fn run_frame(
    host: &mut dyn LoopHost,
    config: &LoopConfig,
    zones: &ZoneNames,
    clock: &mut FrameClock,
    state: &mut State,
) -> Result<(), LoopError> {
    host.perform(
        Op::BeginProfileFrame,
        &mut Io {
            frame_index: clock.frames(),
            value: u32::from(clock.frames() < config.profile_warmup),
            ..Io::default()
        },
    )?;
    call(host, Op::BeginInputFrame)?;
    if !config.headless {
        pump_events(host, zones, state)?;
    }
    if !state.running {
        return Ok(());
    }

    let pixels = if config.headless {
        tell_size(host, Op::SetViewport, config.width, config.height)?;
        (config.width, config.height)
    } else {
        let pixels = ask_size(host, Op::DrawableSize)?.ok_or_else(size_unreadable)?;
        if state.suspended || pixels.0 == 0 || pixels.1 == 0 {
            take_event(host, state, Op::WaitEvent, SUSPENDED_WAIT_MILLISECONDS)?;
            return Ok(());
        }
        let window = ask_size(host, Op::WindowSize)?.ok_or_else(size_unreadable)?;
        tell_size(host, Op::SetViewport, window.0, window.1)?;
        apply_mouse_mode(host, state)?;
        pixels
    };
    call(host, Op::ProcessUiEvents)?;
    if !config.headless {
        apply_text_input(host, state)?;
    }
    let render = if config.headless {
        pixels
    } else {
        ask_size(host, Op::RenderResolution)?.unwrap_or(pixels)
    };

    let timing = clock.begin_frame();
    let mut frame = Io {
        delta_seconds: timing.delta_seconds,
        elapsed_seconds: timing.elapsed_seconds,
        frame_index: timing.frame_index,
        aspect_ratio: render.0 as f32 / render.1 as f32,
        ..Io::default()
    };
    run_physics(host, zones, clock, &mut frame)?;
    if !config.headless {
        let _zone = Zone::open(zones.ui_begin);
        call(host, Op::UiBegin)?;
    }
    run_update(host, zones, &mut frame)?;
    if !config.headless {
        let _zone = Zone::open(zones.ui);
        call(host, Op::UiDraw)?;
    }
    tell(host, Op::SnapshotCounts, frame.physics_steps)?;
    present(host, config, zones, state, &frame, pixels, render)?;

    call(host, Op::EndProfileFrame)?;
    call(host, Op::FrameMark)?;
    if config.max_frames != 0 && clock.frames() >= config.max_frames {
        state.running = false;
    }
    if ask(host, Op::WantsExit)? != 0 {
        state.running = false;
    }
    Ok(())
}
