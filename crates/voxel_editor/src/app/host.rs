//! The host: the window or offscreen target, the renderer, the toolkit driver
//! and the loop that turns events into messages and messages into frames.
//!
//! [`Frontend`] is one frame's worth of plumbing: it feeds events to the
//! toolkit and the viewport, builds the interface, draws the world into the
//! hole the interface leaves in the viewport, and then the interface over it.
//! [`run_window`] drives it from a window's events and [`run_capture`] from a
//! fixed number of frames into a PNG, which needs no display and no pointer.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use voxel_gui::{Clipboard, Gui, Modifiers, PhysicalKey, Rect, Shortcut, Size};
use voxel_render::frame::Extent;
use voxel_render::wgpu;
use voxel_render::{
    Backdrop, DrawOutcome, FrameDraw, PresentRect, Renderer, UiCommand, UiDrawData, UiVertex,
};
use voxel_window::{
    CursorShape, Event, EventKind, EventPump, MouseButton, Window, WindowDescriptor, WindowMode,
};

use super::editor::EditorApp;
use super::message::Message;
use super::options::Options;
use super::state::HostFacts;
use super::theme::{effective_scale, theme_for};
use crate::viewport::CentreView;
use crate::viewport::grid::grid_lines;

/// The title of a window before a project is open.
const WINDOW_TITLE: &str = "Voxel Editor";
/// The size a window asks for before it is maximized.
const WINDOW_SIZE: (u32, u32) = (1600, 900);
/// The longest the loop sleeps when nothing asks for a frame, so that builds,
/// the game's output and file changes are still polled.
const IDLE_POLL: Duration = Duration::from_millis(50);
/// The longest a frame's delta counts for, in seconds.
const MAX_DELTA: f32 = 0.25;

/// What went wrong in the host.
#[derive(Debug)]
pub enum HostError {
    /// The window could not be created.
    Window(voxel_window::WindowError),
    /// The renderer could not be created.
    Render(voxel_render::RenderError),
    /// A capture could not be made or written.
    Capture(String),
}

impl std::fmt::Display for HostError {
    /// Describes the failure.
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Window(problem) => write!(formatter, "{problem}"),
            Self::Render(problem) => write!(formatter, "{problem}"),
            Self::Capture(problem) => write!(formatter, "{problem}"),
        }
    }
}

impl std::error::Error for HostError {}

/// The shortcuts that switch between the open documents.
fn document_shortcuts() -> Vec<Shortcut<Message>> {
    let next = Message::CycleDocument(1);
    let previous = Message::CycleDocument(-1);
    vec![
        Shortcut::new(Modifiers::CONTROL, PhysicalKey::Tab, next.clone()),
        Shortcut::new(
            Modifiers::CONTROL | Modifiers::SHIFT,
            PhysicalKey::Tab,
            previous.clone(),
        ),
        Shortcut::new(Modifiers::CONTROL, PhysicalKey::PageDown, next),
        Shortcut::new(Modifiers::CONTROL, PhysicalKey::PageUp, previous),
    ]
}

/// The renderer and the toolkit, and the state of the window around them.
pub struct Frontend {
    /// The device, target and passes.
    renderer: Renderer,
    /// The toolkit driver.
    gui: Gui<Message>,
    /// The window, when drawing into one.
    window: Option<Arc<Window>>,
    /// The scale the interface is drawn at: the setting, or the display's.
    scale: f32,
    /// The display scale factor.
    display_scale: f32,
    /// When the program started, for the toolkit's clock.
    started: Instant,
    /// The cursor last asked of the window.
    cursor: CursorShape,
    /// Whether the window last had text input enabled.
    text_input: bool,
    /// Whether the window is minimized or hidden.
    hidden: bool,
    /// Whether a frame is wanted regardless of events.
    forced: bool,
}

impl Frontend {
    /// A frontend drawing with a renderer, into a window when there is one.
    pub fn new(
        renderer: Renderer,
        window: Option<Arc<Window>>,
        scale: f32,
        app: &EditorApp,
    ) -> Self {
        let mut gui = Gui::new(app.theme().clone());
        gui.set_linear_output(renderer.target_format().is_srgb());
        gui.set_shortcuts(document_shortcuts());
        if window.is_some() {
            gui.set_clipboard(Clipboard::new(
                || Some(voxel_window::clipboard_text()).filter(|text| !text.is_empty()),
                |text| {
                    voxel_window::set_clipboard_text(text);
                },
            ));
        }
        Self {
            renderer,
            gui,
            window,
            scale: effective_scale(&app.state.context.settings, scale),
            display_scale: scale,
            started: Instant::now(),
            cursor: CursorShape::Arrow,
            text_input: false,
            hidden: false,
            forced: true,
        }
    }

    /// A frontend drawing offscreen into a `width` by `height` image, with no
    /// window.
    ///
    /// # Errors
    ///
    /// [`HostError::Render`] when there is no device.
    pub fn headless(
        width: u32,
        height: u32,
        scale: f32,
        app: &EditorApp,
    ) -> Result<Self, HostError> {
        let renderer = Renderer::headless(width, height).map_err(HostError::Render)?;
        Ok(Self::new(renderer, None, scale, app))
    }

    /// The toolkit driver.
    pub const fn gui(&self) -> &Gui<Message> {
        &self.gui
    }

    /// The toolkit driver, to feed it events directly.
    pub const fn gui_mut(&mut self) -> &mut Gui<Message> {
        &mut self.gui
    }

    /// The scale the interface is drawn at.
    pub const fn scale(&self) -> f32 {
        self.scale
    }

    /// Gives an offscreen target a new size and the interface a new display
    /// scale, the way a window's resize does; a window follows its own size.
    /// A target without area counts as minimized and is not drawn.
    pub fn resize(&mut self, pixels: (u32, u32), display_scale: f32) {
        self.display_scale = display_scale;
        self.hidden = pixels.0 == 0 || pixels.1 == 0;
        if !self.hidden {
            self.renderer.resize_offscreen(pixels.0, pixels.1);
        }
        self.renderer.request_resize();
        self.forced = true;
    }

    /// The renderer.
    pub const fn renderer(&self) -> &Renderer {
        &self.renderer
    }

    /// Wants a frame even if nothing else does.
    pub const fn force_frame(&mut self) {
        self.forced = true;
    }

    /// Whether the window cannot be drawn into.
    pub const fn hidden(&self) -> bool {
        self.hidden
    }

    /// The time since the program started.
    pub fn now(&self) -> Duration {
        self.started.elapsed()
    }

    /// Whether the viewport hole contains a logical point.
    fn over_viewport(app: &EditorApp, position: [f32; 2]) -> bool {
        let viewport = &app.state.viewport;
        viewport.centre() == CentreView::Scene
            && viewport
                .view()
                .area
                .contains(voxel_gui::Point::new(position[0], position[1]))
    }

    /// Routes one window event to the toolkit, the viewport and the
    /// application. Returns false when the editor is to exit.
    pub fn handle_event(&mut self, app: &mut EditorApp, event: &Event) -> bool {
        self.gui.set_time(self.started.elapsed());
        match event.kind {
            EventKind::Quit | EventKind::CloseRequested => {
                app.perform(&crate::app::actions::ActionRequest {
                    action: crate::app::actions::EditorAction::Quit,
                    payload: String::new(),
                });
            }
            EventKind::Resized | EventKind::ScaleChanged => {
                if let Some(window) = &self.window {
                    self.display_scale = window.scale_factor();
                }
                self.renderer.request_resize();
                self.forced = true;
            }
            EventKind::Minimized | EventKind::Occluded => self.hidden = true,
            EventKind::Restored | EventKind::Exposed => {
                self.hidden = false;
                self.forced = true;
            }
            EventKind::FocusGained => {
                app.state.frame.focused = true;
                self.forced = true;
            }
            EventKind::FocusLost => {
                app.state.frame.focused = false;
                app.state.input.release_all();
                let messages = self.gui.event(event);
                app.update_all(messages);
            }
            EventKind::PointerMoved
            | EventKind::PointerEntered
            | EventKind::PointerLeft
            | EventKind::MouseButton
            | EventKind::MouseWheel => self.handle_pointer(app, event),
            EventKind::Key => {
                let messages = self.gui.event(event);
                let consumed = self.gui.last_event_consumed();
                app.state.input.observe_key(event, consumed);
                app.update_all(messages);
            }
            EventKind::Text => {
                let messages = self.gui.event(event);
                app.update_all(messages);
            }
            EventKind::FileDropped => {
                let messages = self.gui.event(event);
                if self.gui.last_event_consumed() {
                    app.update_all(messages);
                } else {
                    app.file_dropped(Path::new(&event.text));
                }
            }
        }
        !app.quit_requested()
    }

    /// Routes a pointer, button or wheel event: the toolkit first, and the
    /// viewport when the press began where the toolkit let it through.
    fn handle_pointer(&mut self, app: &mut EditorApp, event: &Event) {
        let candidate = event.kind == EventKind::MouseButton
            && event.pressed
            && matches!(
                event.button,
                MouseButton::Left | MouseButton::Middle | MouseButton::Right
            )
            && Self::over_viewport(app, [event.x, event.y])
            && !self.gui.wants_pointer();
        let messages = self.gui.event(event);
        let claim = candidate && !self.gui.last_event_consumed();
        app.state.input.observe_pointer(event, claim);
        app.update_all(messages);
    }

    /// The colour the window is cleared to, as the target takes it.
    fn clear_color(&self, app: &EditorApp) -> wgpu::Color {
        let base = app.theme().palette.window_background;
        let color = if self.renderer.target_format().is_srgb() {
            base.to_linear()
        } else {
            base
        };
        wgpu::Color {
            r: f64::from(color.r),
            g: f64::from(color.g),
            b: f64::from(color.b),
            a: 1.0,
        }
    }

    /// The part of the target the world is drawn into, in pixels.
    pub fn world_rect(&self, area: Rect, pixels: (u32, u32)) -> Option<PresentRect> {
        if area.width() < 1.0 || area.height() < 1.0 {
            return None;
        }
        let left = (area.left() * self.scale).round().max(0.0) as u32;
        let top = (area.top() * self.scale).round().max(0.0) as u32;
        let right = ((area.right() * self.scale).round() as u32).min(pixels.0);
        let bottom = ((area.bottom() * self.scale).round() as u32).min(pixels.1);
        (right > left && bottom > top)
            .then(|| PresentRect::new(left, top, right - left, bottom - top))
    }

    /// Builds the interface once.
    fn build(&mut self, app: &EditorApp, logical: Size) {
        let scale = self.scale;
        self.gui.frame(logical, scale, |_theme| {
            crate::app::layout::root(&app.state)
        });
    }

    /// Builds the interface, updating the viewport before and after so that
    /// what is drawn over the world matches where the world is drawn.
    fn build_frame(&mut self, app: &mut EditorApp, logical: Size) {
        let wanted = theme_for(&app.state.context.settings);
        if wanted != *self.gui.theme() {
            self.gui.set_theme(wanted);
        }
        app.state.theme = self.gui.theme().clone();
        let blocked = self.gui.wants_pointer();
        let typing = self.gui.wants_keyboard();
        let overlays = self.gui.overlay_rects().to_vec();
        app.update_viewport(blocked, typing, &overlays);
        crate::subsystems::ui::drive::upload_atlas(&app.state, &mut self.renderer);
        self.build(app, logical);
        if app.state.viewport.bounds_cell().get() != app.state.viewport.view().area {
            let overlays = self.gui.overlay_rects().to_vec();
            app.state.input.end_frame();
            app.update_viewport(blocked, typing, &overlays);
            self.build(app, logical);
        }
        let pending = self.gui.take_pending();
        app.update_all(pending);
    }

    /// Hands the interface to the renderer.
    fn prepare_interface(&mut self, pixels: (u32, u32)) {
        if let Some(update) = self.gui.take_atlas_update() {
            self.renderer
                .set_ui_atlas(update.extent, update.extent, update.pixels);
        }
        let output = self.gui.draw_output();
        let vertices: &[UiVertex] = bytemuck::cast_slice(output.vertex_bytes());
        let commands: Vec<UiCommand> = output
            .commands
            .iter()
            .map(|command| UiCommand {
                first_index: command.first_index,
                index_count: command.index_count,
                clip: command.clip,
                texture: command.texture,
            })
            .collect();
        self.renderer.prepare_ui(
            pixels,
            &UiDrawData {
                vertices,
                indices: &output.indices,
                commands: &commands,
            },
        );
    }

    /// Tells the window which cursor to show and whether text is being typed.
    fn update_window_hints(&mut self) {
        let Some(window) = &self.window else {
            return;
        };
        let shape = match self.gui.cursor() {
            voxel_gui::CursorShape::Arrow => crate::subsystems::ui::drive::cursor(),
            other => other,
        };
        if shape != self.cursor {
            self.cursor = shape;
            window.set_cursor_shape(shape);
        }
        match self.gui.text_input_area() {
            Some(area) => {
                if !self.text_input {
                    self.text_input = true;
                    window.set_text_input(true);
                }
                window.set_text_input_area(area.left(), area.top(), area.width(), area.height());
            }
            None if self.text_input => {
                self.text_input = false;
                window.set_text_input(false);
            }
            None => {}
        }
    }

    /// Draws one frame: the interface is built, the world rendered into the
    /// viewport's hole, and the interface drawn over it.
    pub fn draw(&mut self, app: &mut EditorApp, pixels: (u32, u32), capture: bool) -> DrawOutcome {
        self.forced = false;
        if pixels.0 == 0 || pixels.1 == 0 {
            return DrawOutcome::Skipped;
        }
        self.scale = effective_scale(&app.state.context.settings, self.display_scale);
        self.gui.set_time(self.started.elapsed());
        let logical = Size::new(pixels.0 as f32 / self.scale, pixels.1 as f32 / self.scale);
        self.build_frame(app, logical);
        app.sync_preview();
        app.place_game_window();
        self.prepare_interface(pixels);
        self.update_window_hints();
        if capture {
            self.renderer.request_capture();
        }
        let clear = self.clear_color(app);
        let area = app.state.viewport.view().area;
        let show_world = app.state.viewport.centre() == CentreView::Scene;
        let rect = self.world_rect(area, pixels).filter(|_| show_world);
        let delta = app.state.frame.delta_seconds;
        let lines = grid_lines(app.theme());
        let show_grid = app.state.context.settings.show_grid;
        let Some(rect) = rect else {
            return self.renderer.draw(&FrameDraw::clear(clear, pixels));
        };
        let mut frame = app.state.session.stage.render_frame(Extent {
            width: rect.width,
            height: rect.height,
        });
        frame.delta_seconds = delta;
        let mut draw = FrameDraw::world(&frame, pixels)
            .placed(rect)
            .on(Backdrop::Clear(clear));
        if show_grid {
            draw = draw.with_debug(&lines);
        }
        self.renderer.draw(&draw)
    }

    /// The frame read back by the last capture, written as a PNG.
    pub fn write_capture(&mut self, path: &Path) -> Result<(), HostError> {
        let capture = self
            .renderer
            .take_capture()
            .filter(|capture| !capture.pixels.is_empty())
            .ok_or_else(|| HostError::Capture("no frame was captured".to_owned()))?;
        let png = voxel_image::encode_png(capture.width, capture.height, &capture.pixels)
            .map_err(|problem| HostError::Capture(format!("{problem:?}")))?;
        if let Some(parent) = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            std::fs::create_dir_all(parent).map_err(|problem| {
                HostError::Capture(format!("{}: {problem}", parent.display()))
            })?;
        }
        std::fs::write(path, png)
            .map_err(|problem| HostError::Capture(format!("{}: {problem}", path.display())))
    }

    /// How long the loop may wait for events before the next frame.
    pub fn wait_time(&self, app: &EditorApp) -> Duration {
        if self.forced || self.gui.needs_redraw() || app.animating() {
            return Duration::ZERO;
        }
        let now = self.started.elapsed();
        self.gui
            .next_wake()
            .map_or(IDLE_POLL, |wake| wake.saturating_sub(now).min(IDLE_POLL))
    }
}

/// Runs the editor in a window until it is closed.
///
/// # Errors
///
/// [`HostError`] when the window or the renderer cannot be created.
pub fn run_window(options: &Options) -> Result<(), HostError> {
    let descriptor = WindowDescriptor {
        title: WINDOW_TITLE.to_owned(),
        width: WINDOW_SIZE.0,
        height: WINDOW_SIZE.1,
        mode: WindowMode::Maximized,
        embed_host: true,
        ..WindowDescriptor::default()
    };
    let (mut pump, window) = EventPump::create(descriptor).map_err(HostError::Window)?;
    let (width, height) = window.pixel_size();
    let mut renderer =
        Renderer::for_window(window.clone(), width, height).map_err(HostError::Render)?;
    renderer.set_vsync(true);
    let mut app = EditorApp::new(options, true);
    app.start(Some(window.clone()));
    let mut frontend = Frontend::new(renderer, Some(window.clone()), window.scale_factor(), &app);
    let mut last_tick = Instant::now();
    loop {
        pump.pump(frontend.wait_time(&app));
        let mut running = true;
        while let Some(event) = pump.next_event() {
            running &= frontend.handle_event(&mut app, &event);
        }
        if !running {
            break;
        }
        let now = Instant::now();
        let delta = now.duration_since(last_tick).as_secs_f32().min(MAX_DELTA);
        last_tick = now;
        let facts = HostFacts {
            delta_seconds: delta,
            focused: window.is_focused(),
            text_input: frontend.gui().wants_keyboard(),
            pointer_blocked: frontend.gui().wants_pointer(),
        };
        app.tick(facts);
        if app.quit_requested() {
            break;
        }
        let behind = app.changed_behind_events();
        let pixels = window.pixel_size();
        if window.is_minimized() || frontend.hidden() || pixels.0 == 0 || pixels.1 == 0 {
            std::thread::sleep(IDLE_POLL);
            app.state.input.end_frame();
            continue;
        }
        if behind {
            frontend.force_frame();
        }
        if frontend.wait_time(&app) == Duration::ZERO || behind {
            let outcome = frontend.draw(&mut app, pixels, false);
            if outcome == DrawOutcome::Skipped {
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        app.state.input.end_frame();
    }
    Ok(())
}

/// Renders the editor offscreen for a number of frames and writes the last one
/// as a PNG. Nothing is read from or written to the user's settings.
///
/// # Errors
///
/// [`HostError`] when there is no device or the picture cannot be written.
pub fn run_capture(options: &Options, path: &Path) -> Result<(), HostError> {
    let (width, height) = options.size;
    let renderer = Renderer::headless(width, height).map_err(HostError::Render)?;
    let mut app = EditorApp::new(options, false);
    app.start(None);
    let mut frontend = Frontend::new(renderer, None, options.scale, &app);
    let frames = options.frames.max(1);
    for frame in 0..frames {
        app.tick(HostFacts::default());
        let last = frame + 1 == frames;
        let outcome = frontend.draw(&mut app, (width, height), last);
        if outcome == DrawOutcome::Skipped {
            return Err(HostError::Capture("the frame was not drawn".to_owned()));
        }
        app.state.input.end_frame();
    }
    frontend.write_capture(path)
}
