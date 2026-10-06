//! The interface of the centre area: the Scene and Game tabs, the tool buttons,
//! camera controls and display toggles pinned over the scene, and the surface
//! the game window is parked on.

use voxel_gui::{
    FocusId, Gesture, Interactive, NumberFormat, Rect, Size, Styled, Theme, button, canvas,
    checkbox, combo, h_flex, measured, slider, text, v_flex,
};

use super::centre::CentreView;
use super::game_view::{
    GameSurface, MAX_GAME_ZOOM, MIN_GAME_ZOOM, game_resolution, game_resolutions,
};
use super::recorder::paint_commands;
use super::stack::{Corner, Stack, stack};
use super::transform_gizmo::{GizmoMode, GizmoSpace};
use crate::app::actions::EditorAction;
use crate::app::message::Message as AppMessage;
use crate::app::state::EditorState;
use crate::panels::registry::View;

/// How far pinned elements sit from the edges of the viewport.
const OVERLAY_MARGIN: f32 = 8.0;
/// The opacity of the panels pinned over the scene.
const OVERLAY_ALPHA: f32 = 0.85;
/// The width of a tool button.
const TOOL_WIDTH: f32 = 64.0;
/// The degrees one press of a field of view button changes.
const FOV_STEP: f32 = 5.0;
/// The width of the resolution picker in the game toolbar.
const RESOLUTION_WIDTH: f32 = 190.0;
/// The width of the scale slider in the game toolbar.
const SCALE_WIDTH: f32 = 130.0;

/// A message of the viewport.
#[derive(Clone, Debug, PartialEq)]
pub enum Message {
    /// Shows a view in the centre.
    SetCentre(CentreView),
    /// Shows or hides the ground grid.
    SetGrid(bool),
    /// Shows or hides the gizmos.
    SetGizmos(bool),
    /// Lights the preview with the scene's own environment or the editor's.
    SetLighting(bool),
    /// Changes the field of view of the editor camera.
    AdjustFov(f32),
    /// Chooses the game resolution at an index of the presets.
    SetResolution(usize),
    /// Sets the game zoom, within its range.
    SetZoom(f32),
}

/// Applies a viewport message.
pub fn update(state: &mut EditorState, message: Message) {
    match message {
        Message::SetCentre(centre) => state.viewport.set_centre(centre),
        Message::SetGrid(shown) => state.context.settings.show_grid = shown,
        Message::SetGizmos(shown) => state.context.settings.show_gizmos = shown,
        Message::SetLighting(lit) => state.context.settings.scene_lighting = lit,
        Message::AdjustFov(degrees) => {
            let fov = state.viewport.control().fov_degrees() + degrees;
            state.viewport.set_fov(fov);
        }
        Message::SetResolution(index) => {
            let last = game_resolutions().len().saturating_sub(1);
            state.viewport.game_settings_mut().resolution = index.min(last) as i32;
        }
        Message::SetZoom(zoom) => {
            state.viewport.game_settings_mut().zoom = zoom.clamp(MIN_GAME_ZOOM, MAX_GAME_ZOOM);
        }
    }
}

/// The message that carries a viewport message.
fn viewport(message: Message) -> AppMessage {
    AppMessage::Viewport(message)
}

/// A tab of the centre.
fn tab(
    theme: &Theme,
    label: &str,
    shown: bool,
    centre: CentreView,
) -> impl voxel_gui::Element<AppMessage> + use<> {
    let palette = theme.palette;
    h_flex()
        .px(12.0)
        .py(4.0)
        .rounded(voxel_gui::Corners::top(theme.metrics.radius))
        .bg(if shown {
            palette.active_tab
        } else {
            palette.title_bar
        })
        .hover_bg(palette.input_hovered)
        .on_click(viewport(Message::SetCentre(centre)))
        .child(text(label.to_owned()).when_tone(shown))
}

/// Text that is ordinary when `strong` and secondary otherwise.
trait ToneWhen {
    /// The text in the tone `strong` picks.
    fn when_tone(self, strong: bool) -> Self;
}

impl ToneWhen for voxel_gui::Text {
    /// Ordinary text when strong, secondary otherwise.
    fn when_tone(self, strong: bool) -> Self {
        if strong { self } else { self.secondary() }
    }
}

/// The tool buttons and the space toggle.
fn tools(state: &EditorState) -> impl voxel_gui::Element<AppMessage> + use<> {
    let theme = &state.theme;
    let control = state.viewport.control();
    let mode = state.viewport.mode();
    let tool = |label: &str, tool_mode: GizmoMode, action: EditorAction| {
        button(label.to_owned())
            .w(TOOL_WIDTH)
            .when(mode == tool_mode, |button| button.primary())
            .on_click(AppMessage::action(action))
    };
    let space = match state.viewport.space() {
        GizmoSpace::World => "World",
        GizmoSpace::Local => "Local",
    };
    v_flex()
        .p(6.0)
        .gap(4.0)
        .rounded(theme.metrics.radius)
        .bg(theme.palette.panel_background.alpha(OVERLAY_ALPHA))
        .border(theme.metrics.border, theme.palette.border)
        .block_pointer()
        .child(tool("Select", GizmoMode::Select, EditorAction::ToolSelect))
        .child(tool("Move", GizmoMode::Move, EditorAction::ToolMove))
        .child(tool("Rotate", GizmoMode::Rotate, EditorAction::ToolRotate))
        .child(voxel_gui::div().h(1.0).bg(theme.palette.border))
        .child(
            button(space)
                .w(TOOL_WIDTH)
                .on_click(AppMessage::action(EditorAction::ToggleLocalSpace)),
        )
        .child(voxel_gui::div().h(1.0).bg(theme.palette.border))
        .child(
            text(format!("FOV {:.0}", control.fov_degrees()))
                .small()
                .secondary(),
        )
        .child(
            h_flex()
                .gap(4.0)
                .child(button("-").on_click(viewport(Message::AdjustFov(-FOV_STEP))))
                .child(button("+").on_click(viewport(Message::AdjustFov(FOV_STEP)))),
        )
        .child(
            text(format!("{:.1} m/s", control.fly_speed()))
                .small()
                .secondary(),
        )
}

/// The display toggles and the preview error.
fn display_toggles(state: &EditorState) -> impl voxel_gui::Element<AppMessage> + use<> {
    let theme = &state.theme;
    let settings = &state.context.settings;
    let mut row = h_flex()
        .items_center()
        .gap(12.0)
        .px(8.0)
        .py(4.0)
        .rounded(theme.metrics.radius)
        .bg(theme.palette.panel_background.alpha(OVERLAY_ALPHA))
        .border(theme.metrics.border, theme.palette.border)
        .block_pointer()
        .child(
            checkbox("Grid", settings.show_grid)
                .on_toggle(|shown| viewport(Message::SetGrid(shown))),
        )
        .child(
            checkbox("Gizmos", settings.show_gizmos)
                .on_toggle(|shown| viewport(Message::SetGizmos(shown))),
        )
        .child(
            checkbox("Lighting", settings.scene_lighting)
                .on_toggle(|lit| viewport(Message::SetLighting(lit))),
        );
    let error = state.session.error();
    if !error.is_empty() {
        row = row.child(text(error.to_owned()).tone(voxel_gui::Tone::Error));
    }
    row
}

/// The scene view: the world shows through, the recorded overlay and the
/// controls are painted over it.
fn scene_stack(state: &EditorState) -> Stack<AppMessage> {
    let overlay = state.viewport.overlay();
    let theme = state.theme.clone();
    let interface = crate::subsystems::ui::drive::snapshot(state);
    let base = canvas(Size::ZERO, move |cx, bounds: Rect| {
        crate::subsystems::ui::drive::paint(cx, bounds, &interface, &theme);
        paint_commands(cx, &overlay, &theme);
    });
    let mut scene = stack(base, OVERLAY_MARGIN)
        .pin(Corner::TopLeft, tools(state))
        .pin(Corner::BottomLeft, display_toggles(state));
    if let Some(toolbar) = crate::subsystems::ui::toolbar::view(state) {
        scene = scene.pin(Corner::BottomRight, toolbar);
    }
    scene
}

/// The game view's base: the surround, the black surface of the chosen
/// resolution and a caption while no game is shown in it.
fn game_base(state: &EditorState) -> impl voxel_gui::Element<AppMessage> + use<> {
    let surface: GameSurface = state.viewport.game_surface().to_owned();
    let theme = state.theme.clone();
    let resolution = game_resolution(state.viewport.game_settings().resolution);
    let launcher = &state.context.launcher;
    let showing_game = launcher.running() && launcher.embedded();
    let caption = if launcher.running() {
        "The game is running in its own window"
    } else {
        "No game running"
    };
    canvas(Size::ZERO, move |cx, bounds: Rect| {
        let palette = theme.palette;
        cx.fill_rect(bounds, palette.viewport_surround);
        let rect = Rect::from_xywh(
            surface.min[0],
            surface.min[1],
            surface.size[0],
            surface.size[1],
        );
        cx.fill_rect(rect, voxel_gui::Rgba::BLACK);
        cx.stroke_rect(rect, palette.border, 1.0, 0.0);
        if showing_game {
            return;
        }
        let first = resolution.label;
        let style = theme.body();
        let first_size = cx.measure_text(first, style);
        let second_size = cx.measure_text(caption, style);
        let centre = rect.center();
        let height = first_size.height + 4.0 + second_size.height;
        let top = centre.y - (height * 0.5);
        cx.draw_text(
            voxel_gui::Point::new(centre.x - (first_size.width * 0.5), top),
            first,
            style,
            palette.text_secondary,
        );
        cx.draw_text(
            voxel_gui::Point::new(
                centre.x - (second_size.width * 0.5),
                top + first_size.height + 4.0,
            ),
            caption,
            style,
            palette.text_disabled,
        );
    })
}

/// The row of controls above the game surface: the resolution picker, the
/// scale slider and what the game is doing.
fn game_toolbar(state: &EditorState) -> impl voxel_gui::Element<AppMessage> + use<> {
    let theme = &state.theme;
    let settings = state.viewport.game_settings();
    let surface = state.viewport.game_surface();
    let launcher = &state.context.launcher;
    let status = if !launcher.running() {
        "Press Play to run the game here"
    } else if launcher.embedded() {
        "The game is running in this panel"
    } else {
        "The game is running in its own window"
    };
    let labels = game_resolutions().iter().map(|preset| preset.label);
    let chosen = settings
        .resolution
        .clamp(0, game_resolutions().len() as i32 - 1) as usize;
    h_flex()
        .items_center()
        .gap(6.0)
        .px(8.0)
        .py(4.0)
        .bg(theme.palette.active_tab)
        .child(
            combo::<AppMessage, _>(
                FocusId::named("viewport.resolution"),
                state.viewport.resolution_combo(),
                labels,
                Some(chosen),
            )
            .on_select(|index| viewport(Message::SetResolution(index)))
            .w(RESOLUTION_WIDTH),
        )
        .child(text("Scale").secondary())
        .child(
            slider::<AppMessage>(
                FocusId::named("viewport.scale"),
                state.viewport.zoom_drag(),
                f64::from(settings.zoom),
                f64::from(MIN_GAME_ZOOM),
                f64::from(MAX_GAME_ZOOM),
            )
            .format(NumberFormat::parse("%.2f"))
            .on_gesture(|gesture| match gesture {
                Gesture::Changed(zoom) => viewport(Message::SetZoom(zoom as f32)),
                _ => AppMessage::Noop,
            })
            .w(SCALE_WIDTH),
        )
        .child(text(format!("{:.2}x", surface.scale)).secondary())
        .child(if launcher.running() {
            text(status).secondary()
        } else {
            text(status).disabled()
        })
}

/// Builds the centre area.
pub fn view(state: &EditorState) -> View {
    let theme = &state.theme;
    let centre = state.viewport.centre();
    let strip = h_flex()
        .gap(2.0)
        .px(6.0)
        .pt(4.0)
        .bg(theme.palette.title_bar)
        .child(tab(
            theme,
            "Scene",
            centre == CentreView::Scene,
            CentreView::Scene,
        ))
        .child(tab(
            theme,
            "Game",
            centre == CentreView::Game,
            CentreView::Game,
        ));
    let mut column = v_flex().full().grow().child(strip);
    let bounds = state.viewport.bounds_cell();
    match centre {
        CentreView::Scene => {
            column = column.child(measured(bounds, scene_stack(state)));
        }
        CentreView::Game => {
            column = column.child(game_toolbar(state));
            column = column.child(measured(bounds, stack(game_base(state), OVERLAY_MARGIN)));
        }
    }
    Box::new(column)
}
