//! The host of the frame loop: every [`Op`] of `voxel_core`'s loop performed on
//! the window, the input, the interface, the renderer, the simulation and the
//! profiler of a run.
//!
//! Modules:
//!
//! - `host_window`: the window and its event pump
//! - `host_input`: keys, and window events as input and interface events
//! - `host_ui`: the interface's events, layout, drawing and submission
//! - `host_render`: the renderer, the render frame, the capture and the screenshot
//! - `host_profile`: the capture of a profiled run and the per-frame counters

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use voxel_core::{Io, LoopError, LoopHost, NO_EVENT, Op};
use voxel_document::{EnvironmentSettings, parse_json, read_environment};
use voxel_render::frame::Extent;
use voxel_ui::geometry::Vec2;
use voxel_window::{Event, EventKind};

use crate::app::{App, FileDrop};
use crate::desktop::{self, MouseMode};
use crate::error::{EngineError, EngineResult};
use crate::host_input::{apply_to_input, to_interface_event};
use crate::host_profile::{FrameCounts, ProfilerSession, record_scene_counters};
use crate::host_render::{FrameRequest, RenderHost};
use crate::host_ui::InterfaceHost;
use crate::host_window::WindowHost;
use crate::simulation::Simulation;
use crate::timing::FrameInfo;
use voxel_input::Map as InputMap;

/// Whether a mouse mode keeps the cursor visible, which is when the interface
/// may own the mouse.
const fn shows_cursor(mode: MouseMode) -> bool {
    matches!(mode, MouseMode::Visible)
}

/// The objects a run's frame loop acts on.
pub struct Host<'a> {
    /// The application.
    pub app: &'a mut dyn App,
    /// The scene, its runtime, the assets and the input state.
    pub simulation: Simulation,
    /// The input actions the application configured.
    pub input_map: InputMap,
    /// The interface's queue and viewport.
    pub interface: InterfaceHost,
    /// The renderer; it goes before the window it presents to.
    pub render: RenderHost,
    /// The window, none headless.
    pub window: Option<WindowHost>,
    /// The capture of a profiled run.
    pub profiler: ProfilerSession,
    /// Where the screenshot is written, empty for none.
    pub screenshot: PathBuf,
    /// The values the frame's counters need that the scene does not hold.
    counts: FrameCounts,
    /// What the render frame is built from, once the frame has been assembled.
    request: Option<FrameRequest>,
    /// Why an op failed, until the run reports it.
    failure: Option<EngineError>,
    /// Environment updates sent by the editor's input pipe.
    live_environment: Option<Receiver<EnvironmentSettings>>,
}

impl<'a> Host<'a> {
    /// Gathers the objects of a run.
    pub fn new(
        app: &'a mut dyn App,
        simulation: Simulation,
        input_map: InputMap,
        render: RenderHost,
        window: Option<WindowHost>,
        profiler: ProfilerSession,
        screenshot: PathBuf,
    ) -> Self {
        Self {
            app,
            simulation,
            input_map,
            interface: InterfaceHost::default(),
            render,
            window,
            profiler,
            screenshot,
            counts: FrameCounts::default(),
            request: None,
            failure: None,
            live_environment: None,
        }
    }

    /// Reads environment updates from the editor without blocking the frame loop.
    pub fn enable_live_environment(&mut self) {
        use std::io::{self, BufRead};

        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            for line in io::stdin().lock().lines() {
                let Ok(line) = line else { break };
                let Ok(value) = parse_json(&line) else {
                    continue;
                };
                let Ok(settings) = read_environment(Some(&value)) else {
                    continue;
                };
                if sender.send(settings).is_err() {
                    break;
                }
            }
        });
        self.live_environment = Some(receiver);
    }

    /// Takes the reason an op failed.
    pub const fn take_failure(&mut self) -> Option<EngineError> {
        self.failure.take()
    }

    /// Routes a window event to the interface, the input and the application.
    fn dispatch_event(&mut self, event: &Event) {
        if let Some(translated) = to_interface_event(event) {
            self.interface.push_event(translated);
        }
        let scene = &self.simulation.scene;
        let owns_mouse = InterfaceHost::wants_mouse(scene) && shows_cursor(desktop::mouse_mode());
        let owns_keyboard = InterfaceHost::wants_keyboard(scene);
        apply_to_input(
            &mut self.simulation.input,
            &self.input_map,
            event,
            owns_mouse,
            owns_keyboard,
        );
        if event.kind == EventKind::FileDropped && !event.text.is_empty() {
            self.app.file_dropped(&FileDrop {
                path: PathBuf::from(&event.text),
                position: [event.x, event.y],
            });
        }
    }

    /// Answers a poll or a wait for a window event.
    fn answer_event(&mut self, event: Option<Event>, io: &mut Io) {
        match event {
            Some(event) => {
                self.dispatch_event(&event);
                io.value = event.kind as u32;
            }
            None => io.value = NO_EVENT,
        }
    }

    /// Performs the steps that read and write the window and the input.
    fn perform_window(&mut self, op: Op, io: &mut Io) {
        match op {
            Op::BeginInputFrame => self.simulation.input.begin_frame(),
            Op::PollEvent => {
                let event = self.window.as_mut().and_then(WindowHost::poll_event);
                self.answer_event(event, io);
            }
            Op::WaitEvent => {
                let timeout = Duration::from_millis(u64::try_from(io.width).unwrap_or(0));
                let event = self
                    .window
                    .as_mut()
                    .and_then(|window| window.wait_event(timeout));
                self.answer_event(event, io);
            }
            Op::PumpDialogs => desktop::pump_dialogs(),
            Op::DrawableSize => self.answer_size(io, WindowHost::drawable_size),
            Op::WindowSize => self.answer_size(io, WindowHost::logical_size),
            Op::SetViewport => {
                let size = [io.width as f32, io.height as f32];
                self.simulation.input.set_viewport_size(size);
                self.interface
                    .set_viewport(&mut self.simulation.scene, Vec2::new(size[0], size[1]));
            }
            Op::MouseMode => io.value = desktop::mouse_mode() as u32,
            Op::ApplyMouseMode => {
                let mode = match io.value {
                    1 => MouseMode::Captured,
                    2 => MouseMode::Confined,
                    _ => MouseMode::Visible,
                };
                if let Some(window) = &self.window {
                    window.apply_mouse_mode(mode);
                }
            }
            Op::WantsTextInput => {
                io.value = u32::from(InterfaceHost::wants_keyboard(&self.simulation.scene));
            }
            Op::SetTextInput => {
                if let Some(window) = &self.window {
                    window.set_text_input(io.value != 0);
                }
            }
            Op::ProcessUiEvents => self.interface.process_events(&mut self.simulation.scene),
            Op::RenderResolution => {
                let requested = desktop::render_resolution();
                io.value = u32::from(requested.width > 0 && requested.height > 0);
                io.width = i32::try_from(requested.width).unwrap_or(i32::MAX);
                io.height = i32::try_from(requested.height).unwrap_or(i32::MAX);
            }
            Op::RequestResize => self.render.request_resize(),
            _ => {}
        }
    }

    /// Answers a size the window reports, failure without a window.
    fn answer_size(&self, io: &mut Io, read: impl FnOnce(&WindowHost) -> (u32, u32)) {
        match &self.window {
            Some(window) => {
                let (width, height) = read(window);
                io.width = i32::try_from(width).unwrap_or(i32::MAX);
                io.height = i32::try_from(height).unwrap_or(i32::MAX);
                io.value = 1;
            }
            None => io.value = 0,
        }
    }

    /// Performs the steps of a fixed step and of the update.
    fn perform_simulation(&mut self, op: Op, io: &mut Io) -> EngineResult {
        match op {
            Op::PhysicsSettings => {
                let physics = self.simulation.scene.physics();
                let settings = physics.settings();
                let debug = physics.debug();
                io.step_seconds = settings.fixed_step_seconds;
                io.max_steps = settings.max_steps_per_frame;
                io.mode = if !self.app.simulates_physics() {
                    0
                } else if debug.paused {
                    1
                } else {
                    2
                };
                io.single_steps = debug.single_steps;
            }
            Op::ConsumeSingleSteps => {
                let debug = self.simulation.scene.physics_mut().debug_mut();
                debug.single_steps = debug.single_steps.saturating_sub(io.value);
            }
            Op::BeginFixedStep => self.simulation.input.begin_step(),
            Op::GameFixedUpdate => {
                let frame = self.fixed_info(io);
                return self.simulation.game_fixed_update(self.app, &frame);
            }
            Op::RuntimeFixedUpdate => {
                let frame = self.fixed_info(io);
                let result = self.simulation.runtime_fixed_update(&frame);
                self.simulation.input.end_step();
                return result;
            }
            Op::StepPhysics => return self.simulation.step_physics(),
            Op::PhysicsEvents => return self.simulation.physics_events(),
            Op::GameUpdate => return self.simulation.game_update(self.app, &frame_info(io)),
            Op::RuntimeUpdate => return self.simulation.runtime_update(&frame_info(io)),
            Op::UiLayout => InterfaceHost::layout(&mut self.simulation.scene),
            _ => {}
        }
        Ok(())
    }

    /// The timing of the fixed step an op belongs to.
    fn fixed_info(&self, io: &Io) -> crate::timing::FixedFrameInfo {
        self.simulation
            .fixed_info(io.elapsed_seconds, io.step_seconds)
    }

    /// Performs the steps from the interface's drawing to the draw.
    fn perform_presentation(&mut self, op: Op, io: &mut Io) -> EngineResult {
        if op == Op::BuildRenderFrame
            && let Some(settings) = self
                .live_environment
                .as_ref()
                .and_then(|updates| updates.try_iter().last())
        {
            self.simulation
                .scene
                .environment_mut()
                .apply_settings(&settings);
        }
        let scene = &mut self.simulation.scene;
        match op {
            Op::UiDraw => InterfaceHost::draw(scene),
            Op::SnapshotCounts => {
                self.counts = FrameCounts {
                    queued_entities: scene.queued_destroy_entities().len(),
                    recent_changes: scene.changes().count(),
                    physics_steps: io.value,
                    interface_draw: None,
                };
            }
            Op::StructuralBoundary => return self.simulation.structural_boundary(),
            Op::ResolveTransforms => self.simulation.resolve_transforms(io.alpha),
            Op::SubmitAudio => {
                self.simulation.submit_audio(io.delta_seconds);
            }
            Op::BuildRenderFrame => {
                self.request = Some(FrameRequest {
                    extent: Extent {
                        width: u32::try_from(io.width).unwrap_or(0),
                        height: u32::try_from(io.height).unwrap_or(0),
                    },
                    delta_seconds: io.delta_seconds,
                });
            }
            Op::SnapshotUiDraw => self.counts.interface_draw = InterfaceHost::draw_stats(scene),
            Op::RecordCounters => record_scene_counters(scene, &self.counts),
            Op::SubmitInterface => self.interface.submit(
                scene,
                self.render.renderer_mut(),
                (
                    u32::try_from(io.width).unwrap_or(0),
                    u32::try_from(io.height).unwrap_or(0),
                ),
            ),
            Op::Draw => {
                let request = self
                    .request
                    .take()
                    .ok_or_else(|| EngineError::new("No render frame was built"))?;
                let pixels = (
                    u32::try_from(io.width).unwrap_or(0),
                    u32::try_from(io.height).unwrap_or(0),
                );
                return self.render.draw(scene, &request, pixels);
            }
            _ => {}
        }
        Ok(())
    }

    /// Performs the steps of the capture, the profiler and the end of the run.
    fn perform_housekeeping(&mut self, op: Op, io: &mut Io) -> EngineResult {
        match op {
            Op::BeginProfileFrame => self.profiler.begin_frame(io.frame_index, io.value != 0),
            Op::EndProfileFrame => self.profiler.end_frame(),
            Op::CapturePending => io.value = u32::from(self.render.capture_pending()),
            Op::RequestCapture => self.render.request_capture(),
            Op::TakeCapture => io.value = u32::from(self.render.take_capture()),
            Op::SaveScreenshot => return self.render.save_screenshot(&self.screenshot),
            Op::WantsExit => io.value = u32::from(self.app.wants_exit()),
            Op::Finish => {
                self.profiler.finish(self.render.renderer_mut());
                desktop::release();
            }
            _ => {}
        }
        Ok(())
    }
}

/// The timing of the rendered frame an op belongs to.
fn frame_info(io: &Io) -> FrameInfo {
    FrameInfo {
        elapsed_seconds: io.elapsed_seconds,
        delta_seconds: io.delta_seconds,
        frame_index: io.frame_index,
        physics_steps: io.physics_steps,
        physics_alpha: io.alpha,
        aspect_ratio: io.aspect_ratio,
    }
}

impl LoopHost for Host<'_> {
    /// Performs `op`; a failure is kept for the run to report.
    fn perform(&mut self, op: Op, io: &mut Io) -> Result<(), LoopError> {
        self.perform_window(op, io);
        let result = self
            .perform_simulation(op, io)
            .and_then(|()| self.perform_presentation(op, io))
            .and_then(|()| self.perform_housekeeping(op, io));
        result.map_err(|error| {
            self.failure = Some(error);
            LoopError::Host
        })
    }
}
