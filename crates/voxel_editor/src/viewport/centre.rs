//! The centre of the editor: the Scene and Game views, the navigation camera,
//! picking and the transform gizmo.
//!
//! [`Viewport::update`] runs once per frame before the interface is built: it
//! moves the camera, interacts with the gizmo, picks, and records the overlay
//! that the interface paints over the world. The world itself is rendered by
//! the host into the rectangle the interface leaves open.

use std::rc::Rc;

use voxel_assets::AssetLibrary;
use voxel_authoring::document::Document;
use voxel_authoring::document::nodes::{node_global_transform, node_order};
use voxel_authoring::registry::Registry;
use voxel_document::{ComponentRecord, EntityDocument, Guid};
use voxel_gui::{
    Bounds, ComboHandle, DragHandle, Rect, Theme, bounds_cell, combo_state, drag_state,
};
use voxel_math::projection::ClipRange;
use voxel_math::{Aabb, Vec3};
use voxel_scene::CameraSource;
use voxel_slot::Handle;
use voxel_stage::{Stage, bounds as stage_bounds};
use voxel_window::{MouseButton, PhysicalKey, WindowRect};

use super::game_view::{GameSurface, GameViewSettings, fit_game_surface, game_resolution};
use super::gizmo_draw::{Color, GizmoDraw, GizmoSink, GizmoStroke, GizmoView};
use super::input::RawInput;
use super::picking::{PickBox, PickRay, pick_boxes};
use super::recorder::{OverlayCommand, Recorder, gizmo_color};
use super::target::{DocumentTarget, node_pivot};
use super::transform_gizmo::{GizmoColors, GizmoInput, GizmoMode, GizmoSpace, TransformGizmo};
use crate::app::settings::UserSettings;
use crate::preview::editor_camera::{CameraInput, EditorCamera};

/// The clip planes of the editor camera.
const CAMERA_CLIP: ClipRange = ClipRange {
    z_near: 0.05,
    z_far: 500.0,
};
/// The half extent of the box that `Focus Origin` frames.
const ORIGIN_FOCUS_EXTENT: f32 = 1.0;
/// Pixels the pointer may move during a click that still picks.
const CLICK_TRAVEL: f32 = 6.0;
/// The radius of the axis indicator in em.
const AXIS_RADIUS: f32 = 2.2;
/// The size of an axis label dot relative to the radius.
const AXIS_LABEL_OFFSET: f32 = 0.35;
/// The multiplier of the fly speed with shift held.
const FAST_FLY: f32 = 3.0;
/// The multiplier of the fly speed with alt held.
const SLOW_FLY: f32 = 0.333_333;
/// The field of view range, in degrees.
const FOV_RANGE: (f32, f32) = (20.0, 110.0);

/// Which view fills the centre of the editor.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CentreView {
    /// The scene being authored.
    #[default]
    Scene,
    /// The game running as a separate process.
    Game,
}

/// What the viewport edits and reads while it updates.
pub struct SceneAccess<'a> {
    /// The stage whose camera the viewport drives.
    pub stage: &'a mut Stage,
    /// The current document, when one is open.
    pub document: Option<&'a mut Document>,
    /// The component types.
    pub registry: &'a Registry,
    /// The assets, for the sizes of nodes.
    pub assets: Option<&'a mut AssetLibrary>,
    /// The user's preferences.
    pub settings: &'a UserSettings,
}

/// What a frame brings to the viewport besides the scene.
pub struct FrameFacts<'a> {
    /// The pointer and keyboard.
    pub input: &'a RawInput,
    /// The seconds since the last frame.
    pub delta_seconds: f32,
    /// Whether a text field has the keyboard.
    pub text_input: bool,
    /// Whether the interface has the pointer, over a popup or a control.
    pub pointer_blocked: bool,
    /// The look of the interface.
    pub theme: &'a Theme,
}

/// What a gizmo contribution reads of the scene while it draws.
pub struct GizmoScene<'a> {
    /// The entities and instances of the document.
    pub content: &'a EntityDocument,
    /// The component types.
    pub registry: &'a Registry,
    /// The assets, for the sizes of nodes.
    pub assets: &'a mut AssetLibrary,
    /// The colours the gizmos are drawn with.
    pub colors: &'a GizmoColors,
    /// The look of the interface, for its palette.
    pub theme: &'a Theme,
}

/// Draws the viewport gizmos of one component type; a subsystem registers one
/// with [`crate::app::subsystem::SubsystemRegistry::add_gizmo`].
pub trait GizmoContributor {
    /// The component type key this contribution draws.
    fn component_type(&self) -> &str;

    /// Emits the gizmo of `component` of `node` into `sink`.
    fn draw(
        &self,
        draw: &GizmoDraw,
        sink: &mut dyn GizmoSink,
        scene: &mut GizmoScene<'_>,
        node: Guid,
        component: &ComponentRecord,
        selected: bool,
    );
}

/// The rectangles of the viewport as of the last update.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ViewportView {
    /// The area that shows the world and takes input, in logical pixels.
    pub area: Rect,
    /// The aspect ratio of the world rendered into it.
    pub aspect: f32,
}

/// The editor's centre area.
pub struct Viewport {
    /// The navigation camera.
    control: EditorCamera,
    /// The move and rotate handles.
    gizmo: TransformGizmo<Guid>,
    /// The camera of the stage the viewport drives.
    camera: Option<Handle>,
    /// The view shown.
    centre: CentreView,
    /// The active tool.
    mode: GizmoMode,
    /// Whether gizmo axes follow the world or the node.
    space: GizmoSpace,
    /// The game view's resolution and zoom.
    game: GameViewSettings,
    /// The state of the resolution picker of the game toolbar.
    resolution_combo: ComboHandle,
    /// The state of the scale slider of the game toolbar.
    zoom_drag: DragHandle,
    /// Where the interface paints the viewport, written by the interface.
    bounds: Bounds,
    /// The area as of the last update.
    view: ViewportView,
    /// Where the game window belongs.
    game_surface: GameSurface,
    /// Popup rectangles to cut out of the game window.
    game_cutouts: Vec<WindowRect>,
    /// What the interface paints over the world.
    overlay: Rc<Vec<OverlayCommand>>,
    /// Whether the pointer moves the camera.
    navigating: bool,
    /// Whether the pointer is over the viewport.
    hovered: bool,
    /// Subsystems that draw gizmos.
    contributors: Vec<Rc<dyn GizmoContributor>>,
}

impl Default for Viewport {
    /// A viewport on the scene with the move tool.
    fn default() -> Self {
        Self::new()
    }
}

impl Viewport {
    /// A viewport on the scene with the move tool and the default camera.
    pub fn new() -> Self {
        Self {
            control: EditorCamera::default(),
            gizmo: TransformGizmo::default(),
            camera: None,
            centre: CentreView::Scene,
            mode: GizmoMode::Move,
            space: GizmoSpace::World,
            game: GameViewSettings::default(),
            resolution_combo: combo_state(),
            zoom_drag: drag_state(),
            bounds: bounds_cell(),
            view: ViewportView::default(),
            game_surface: GameSurface::default(),
            game_cutouts: Vec::new(),
            overlay: Rc::new(Vec::new()),
            navigating: false,
            hovered: false,
            contributors: Vec::new(),
        }
    }

    /// Makes the camera of the stage that the viewport drives.
    ///
    /// # Errors
    ///
    /// The reason the stage refused the camera.
    pub fn attach(&mut self, stage: &mut Stage) -> Result<(), voxel_stage::StageError> {
        let handle = stage.create_camera()?;
        if let Some(camera) = stage.camera_mut(handle) {
            camera.set_perspective(self.control.fov_degrees(), CAMERA_CLIP);
        }
        stage.set_current_camera(handle)?;
        self.camera = Some(handle);
        Ok(())
    }

    /// Lets a subsystem draw the gizmos of its components.
    pub fn add_contributor(&mut self, contributor: Rc<dyn GizmoContributor>) {
        self.contributors.push(contributor);
    }

    /// The cell the interface writes the viewport's bounds into.
    pub fn bounds_cell(&self) -> Bounds {
        self.bounds.clone()
    }

    /// The navigation camera.
    pub const fn control(&self) -> &EditorCamera {
        &self.control
    }

    /// The navigation camera, mutably.
    pub const fn control_mut(&mut self) -> &mut EditorCamera {
        &mut self.control
    }

    /// The view shown in the centre.
    pub const fn centre(&self) -> CentreView {
        self.centre
    }

    /// Shows a view, cancelling any gizmo drag.
    pub fn set_centre(&mut self, centre: CentreView) {
        self.centre = centre;
        self.gizmo.cancel();
    }

    /// The active tool.
    pub const fn mode(&self) -> GizmoMode {
        self.mode
    }

    /// Selects a tool, cancelling any gizmo drag.
    pub fn set_mode(&mut self, mode: GizmoMode) {
        self.mode = mode;
        self.gizmo.cancel();
    }

    /// Whether gizmo axes are the world's or the node's.
    pub const fn space(&self) -> GizmoSpace {
        self.space
    }

    /// Switches between world and local gizmo axes.
    pub fn toggle_space(&mut self) {
        self.space = match self.space {
            GizmoSpace::World => GizmoSpace::Local,
            GizmoSpace::Local => GizmoSpace::World,
        };
    }

    /// The Game view's resolution and zoom.
    pub const fn game_settings(&self) -> &GameViewSettings {
        &self.game
    }

    /// The Game view's resolution and zoom, mutably.
    pub const fn game_settings_mut(&mut self) -> &mut GameViewSettings {
        &mut self.game
    }

    /// The state of the resolution picker of the game toolbar.
    pub fn resolution_combo(&self) -> ComboHandle {
        self.resolution_combo.clone()
    }

    /// The state of the scale slider of the game toolbar.
    pub fn zoom_drag(&self) -> DragHandle {
        self.zoom_drag.clone()
    }

    /// The rectangles of the viewport as of the last update.
    pub const fn view(&self) -> &ViewportView {
        &self.view
    }

    /// Where the game window belongs, as of the last update.
    pub const fn game_surface(&self) -> &GameSurface {
        &self.game_surface
    }

    /// The popup rectangles that overlap the game surface.
    pub fn game_cutouts(&self) -> &[WindowRect] {
        &self.game_cutouts
    }

    /// Whether the pointer is moving the camera.
    pub const fn navigating(&self) -> bool {
        self.navigating
    }

    /// Whether a gizmo handle is being dragged.
    pub fn dragging_gizmo(&self) -> bool {
        self.gizmo.active()
    }

    /// What the interface paints over the world.
    pub fn overlay(&self) -> Rc<Vec<OverlayCommand>> {
        self.overlay.clone()
    }

    /// Sets the field of view in degrees, within the allowed range.
    pub fn set_fov(&mut self, degrees: f32) {
        self.control
            .set_fov_degrees(degrees.clamp(FOV_RANGE.0, FOV_RANGE.1));
    }

    /// Frames a box with the camera.
    pub fn frame_bounds(&mut self, bounds: &Aabb) {
        self.control.frame(bounds);
    }

    /// Frames the primary selected node, or the whole document when nothing is
    /// selected.
    pub fn focus_selection(
        &mut self,
        document: &Document,
        registry: &Registry,
        assets: &mut AssetLibrary,
    ) {
        let node = document.selection().primary();
        let bounds = if node.valid() {
            stage_bounds::node_bounds(registry, assets, document.content(), node)
        } else {
            stage_bounds::document_bounds(registry, assets, document.content())
        };
        if let Some(bounds) = bounds {
            self.control.frame(&bounds);
        }
    }

    /// Frames the region around the world origin.
    pub fn focus_origin(&mut self) {
        let extent = Vec3::new(
            ORIGIN_FOCUS_EXTENT,
            ORIGIN_FOCUS_EXTENT,
            ORIGIN_FOCUS_EXTENT,
        );
        self.control.frame(&Aabb::new(-extent, extent));
    }

    /// The colours the gizmos are drawn with.
    pub fn gizmo_colors(theme: &Theme) -> GizmoColors {
        let palette = &theme.palette;
        GizmoColors {
            axes: [
                gizmo_color(palette.axis_x),
                gizmo_color(palette.axis_y),
                gizmo_color(palette.axis_z),
            ],
            accent: gizmo_color(theme.accent),
            secondary: gizmo_color(palette.text_secondary),
        }
    }

    /// The camera input of a frame: which gesture the buttons make, the motion,
    /// the wheel and the fly keys.
    fn camera_input(&mut self, facts: &FrameFacts<'_>) -> CameraInput {
        let input = facts.input;
        let modifiers = input.modifiers();
        let shift = modifiers.contains(voxel_window::Modifiers::SHIFT);
        let ctrl = modifiers.contains(voxel_window::Modifiers::CONTROL);
        let alt = modifiers.contains(voxel_window::Modifiers::ALT);
        let mut navigation = CameraInput {
            delta_seconds: facts.delta_seconds,
            fly_speed_scale: 1.0,
            ..CameraInput::default()
        };
        let right = input.is_captured(MouseButton::Right);
        let middle = input.is_captured(MouseButton::Middle);
        if right {
            navigation.look = true;
            navigation.fly = true;
        } else if middle {
            if shift {
                navigation.pan = true;
            } else if ctrl {
                navigation.zoom_drag = true;
            } else {
                navigation.orbit = true;
            }
        }
        self.navigating =
            navigation.pan || navigation.orbit || navigation.look || navigation.zoom_drag;
        navigation.pointer_delta = input.delta();
        if self.hovered || self.navigating {
            navigation.wheel = input.wheel();
        }
        if navigation.fly {
            let axis = |positive: PhysicalKey, negative: PhysicalKey| {
                f32::from(u8::from(input.key_down(positive)))
                    - f32::from(u8::from(input.key_down(negative)))
            };
            navigation.fly_move = Vec3::new(
                axis(PhysicalKey::D, PhysicalKey::A),
                axis(PhysicalKey::E, PhysicalKey::Q),
                axis(PhysicalKey::W, PhysicalKey::S),
            );
            navigation.fly_speed_scale = if shift {
                FAST_FLY
            } else if alt {
                SLOW_FLY
            } else {
                1.0
            };
        }
        navigation
    }

    /// The gizmo input of a frame, with the picking ray under the pointer.
    fn gizmo_input(
        &self,
        facts: &FrameFacts<'_>,
        source: &CameraSource,
        area: Rect,
        aspect: f32,
    ) -> GizmoInput {
        let input = facts.input;
        let pointer = input.pointer().unwrap_or([0.0, 0.0]);
        let x = (pointer[0] - area.left()) / area.width().max(1.0);
        let y = (pointer[1] - area.top()) / area.height().max(1.0);
        let ndc = [(x * 2.0) - 1.0, 1.0 - (y * 2.0)];
        let hovered = self.hovered && !self.navigating;
        let mut gizmo = GizmoInput {
            hovered,
            pointer,
            ray: PickRay {
                origin: source.ray_origin(ndc, aspect),
                direction: source.ray_normal(ndc, aspect),
            },
            pressed: hovered && input.was_pressed(MouseButton::Left),
            down: input.is_captured(MouseButton::Left),
            released: input.was_released(MouseButton::Left),
            ..GizmoInput::default()
        };
        if !facts.text_input && self.gizmo.active() {
            gizmo.cancel = input.key_pressed(PhysicalKey::Escape);
            gizmo.constrain_plane = input.modifiers().contains(voxel_window::Modifiers::SHIFT);
            for (axis, key) in [PhysicalKey::X, PhysicalKey::Y, PhysicalKey::Z]
                .into_iter()
                .enumerate()
            {
                if input.key_pressed(key) {
                    gizmo.constrain_axis = axis as i32;
                }
            }
        }
        gizmo
    }

    /// Picks the nearest node under a ray.
    fn pick(
        document: &Document,
        registry: &Registry,
        assets: &mut AssetLibrary,
        ray: &PickRay,
    ) -> Option<Guid> {
        let content = document.content();
        let boxes: Vec<PickBox<Guid>> = node_order(content)
            .into_iter()
            .map(|node| PickBox {
                node: node.id,
                transform: node_global_transform(content, node.id),
                local: stage_bounds::node_local_bounds(registry, assets, content, node.id),
            })
            .collect();
        pick_boxes(boxes, ray).map(|hit| hit.node)
    }

    /// Records the axis indicator at the top right of the area.
    fn record_axis_indicator(&self, sink: &mut Recorder, area: Rect, theme: &Theme) {
        let em = theme.type_scale.body;
        let centre = [
            area.right() - (AXIS_RADIUS * em),
            area.top() + (AXIS_RADIUS * em),
        ];
        let radius = (AXIS_RADIUS - AXIS_LABEL_OFFSET) * em * 0.5;
        let basis = self.control.transform().basis;
        let forward = -basis.z;
        let axes = [
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
            Vec3::new(0.0, 0.0, 1.0),
        ];
        let palette = &theme.palette;
        let colors = [palette.axis_x, palette.axis_y, palette.axis_z];
        let names = ["X", "Y", "Z"];
        let mut order = [0_usize, 1, 2];
        order.sort_by(|a, b| {
            axes[*b]
                .dot(forward)
                .partial_cmp(&axes[*a].dot(forward))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        for index in order {
            let axis = axes[index];
            let tip = [
                centre[0] + (axis.dot(basis.x) * radius),
                centre[1] - (axis.dot(basis.y) * radius),
            ];
            let color = gizmo_color(colors[index]);
            sink.line(centre, tip, color, 1.5);
            sink.circle_filled(tip, radius * AXIS_LABEL_OFFSET, color);
            sink.text(
                [tip[0] - (em * 0.3), tip[1] - (em * 0.5)],
                gizmo_color(palette.text),
                names[index],
            );
        }
    }

    /// Records the component gizmos and the boxes of selected nodes.
    fn record_gizmos(
        &self,
        sink: &mut Recorder,
        draw: &GizmoDraw,
        document: &Document,
        registry: &Registry,
        assets: &mut AssetLibrary,
        theme: &Theme,
    ) {
        let colors = Self::gizmo_colors(theme);
        let content = document.content();
        let stroke = GizmoStroke {
            color: colors.accent,
            thickness: 1.0,
        };
        for node in node_order(content) {
            let selected = document.selection().contains(node.id);
            if let Some(entity) = content.find_entity(node.id) {
                for component in &entity.components {
                    for contributor in &self.contributors {
                        if contributor.component_type() != component.kind {
                            continue;
                        }
                        let mut scene = GizmoScene {
                            content,
                            registry,
                            assets: &mut *assets,
                            colors: &colors,
                            theme,
                        };
                        contributor.draw(draw, sink, &mut scene, node.id, component, selected);
                    }
                }
            }
            if selected {
                let local = stage_bounds::node_local_bounds(registry, assets, content, node.id);
                draw.draw_box(
                    sink,
                    &node_global_transform(content, node.id),
                    &local,
                    stroke,
                );
            }
        }
    }

    /// Updates the Game view: the surface the game window belongs on and the
    /// cutouts the interface's popups need.
    fn update_game(&mut self, area: Rect, overlays: &[Rect]) {
        self.navigating = false;
        self.gizmo.cancel();
        let resolution = game_resolution(self.game.resolution);
        self.game_surface = fit_game_surface(
            [area.left(), area.top()],
            [area.width(), area.height()],
            resolution,
            self.game.zoom,
        );
        let surface = Rect::from_xywh(
            self.game_surface.min[0],
            self.game_surface.min[1],
            self.game_surface.size[0],
            self.game_surface.size[1],
        );
        self.game_cutouts = overlays
            .iter()
            .map(|overlay| overlay.intersect(surface))
            .filter(|cut| cut.width() >= 1.0 && cut.height() >= 1.0)
            .map(|cut| WindowRect {
                x: cut.left() as i32,
                y: cut.top() as i32,
                width: cut.width() as i32,
                height: cut.height() as i32,
            })
            .collect();
        self.overlay = Rc::new(Vec::new());
    }

    /// Runs one frame of the viewport: the camera, the gizmo, picking and the
    /// overlay to paint. `overlays` are the interface's popups, which the Game
    /// view cuts out of the game window.
    pub fn update(&mut self, facts: &FrameFacts<'_>, scene: SceneAccess<'_>, overlays: &[Rect]) {
        let area = self.bounds.get();
        let aspect = area.width().max(1.0) / area.height().max(1.0);
        self.view = ViewportView { area, aspect };
        if self.centre == CentreView::Game {
            self.update_game(area, overlays);
            return;
        }
        self.game_surface = GameSurface::default();
        self.game_cutouts.clear();
        let SceneAccess {
            stage,
            mut document,
            registry,
            mut assets,
            settings,
        } = scene;
        self.hovered = facts
            .input
            .pointer()
            .is_some_and(|at| area.contains(voxel_gui::Point::new(at[0], at[1])))
            && !facts.pointer_blocked;

        let navigation = self.camera_input(facts);
        self.control.update(&navigation);

        let Some(handle) = self.camera else {
            return;
        };
        let Some(camera) = stage.camera_mut(handle) else {
            return;
        };
        camera.transform = self.control.transform();
        camera.set_fov_degrees(self.control.fov_degrees());
        let source = camera.source();
        if area.width() < 1.0 || area.height() < 1.0 {
            self.overlay = Rc::new(Vec::new());
            return;
        }

        let draw = GizmoDraw::new(
            source,
            GizmoView {
                min: [area.left(), area.top()],
                size: [area.width(), area.height()],
                aspect,
            },
        );
        let colors = Self::gizmo_colors(facts.theme);
        let gizmo_input = self.gizmo_input(facts, &source, area, aspect);
        let mut recorder = Recorder::default();

        let mut gizmo_used = false;
        if let (Some(document), Some(assets)) = (document.as_deref_mut(), assets.as_deref_mut())
            && settings.show_gizmos
            && !self.navigating
        {
            let node = document.selection().primary();
            let pivot = node_pivot(registry, assets, document, node);
            let mut target = DocumentTarget { document, pivot };
            gizmo_used = self.gizmo.update(
                &mut target,
                &draw,
                &mut recorder,
                &colors,
                &gizmo_input,
                self.mode,
                self.space,
                node,
            );
        }

        let click = self.hovered
            && !self.navigating
            && !gizmo_used
            && facts.input.was_released(MouseButton::Left)
            && facts.input.travel(MouseButton::Left) < CLICK_TRAVEL;
        if click
            && let (Some(document), Some(assets)) = (document.as_deref_mut(), assets.as_deref_mut())
        {
            let ctrl = facts
                .input
                .modifiers()
                .contains(voxel_window::Modifiers::CONTROL);
            match Self::pick(document, registry, assets, &gizmo_input.ray) {
                Some(node) if ctrl => document.selection_mut().toggle(node),
                Some(node) => document.selection_mut().set(node),
                None if !ctrl => document.selection_mut().clear(),
                None => {}
            }
        }

        self.record_axis_indicator(&mut recorder, area, facts.theme);
        if settings.show_gizmos
            && let (Some(document), Some(assets)) = (document.as_deref(), assets)
        {
            self.record_gizmos(
                &mut recorder,
                &draw,
                document,
                registry,
                assets,
                facts.theme,
            );
        }
        self.overlay = Rc::new(recorder.into_commands());
    }

    /// The colour the area around the world is painted with.
    pub fn surround(theme: &Theme) -> voxel_gui::Rgba {
        theme.palette.viewport_surround
    }

    /// The text colour for the overlay.
    pub fn label_color(theme: &Theme) -> Color {
        gizmo_color(theme.palette.text)
    }
}
