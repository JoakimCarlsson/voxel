//! Renders a showcase of the value, list and tree widgets through the real
//! interface pass on a headless device and checks a few pixels. Skips when the
//! machine has no adapter. The images are written to the target directory for
//! inspection.

use std::time::Duration;

use voxel_gui::{
    Accent, Column, ComboItem, Element, ExpandState, FocusId, Ghost, Gui, Interactive, LogLine,
    NumberFormat, Rgba, RowZones, Size, Styled, Theme, TreeModel, TreeSelection, ValueRange,
    button, check_row, collapsing_header, color_edit, color_state, combo, combo_state, drag_state,
    drag_value, h_flex, icons, log_state, log_view, progress_bar, property_row, property_span,
    property_table, row_list, scroll_state, selectable, separator_text, slider, spinner, table,
    table_row, table_state, text, toggle_button, tooltip, tree_row, v_flex, vector_drag,
};
use voxel_render::{FrameDraw, Renderer, UiCommand, UiDrawData, UiVertex, wgpu};
use voxel_window::{Event, EventKind};

/// The size of the rendered window in pixels.
const SIZE: (u32, u32) = (980, 700);

/// Renders the gui's last frame on a headless device and writes it as a PNG;
/// returns the pixels, or none when there is no device.
fn render_to_png(gui: &mut Gui<()>, name: &str) -> Option<Vec<u8>> {
    let mut renderer = Renderer::headless(SIZE.0, SIZE.1).ok()?;
    let output = gui.draw_output().clone();
    if let Some(update) = gui.take_atlas_update() {
        renderer.set_ui_atlas(update.extent, update.extent, update.pixels);
    }
    let vertices: &[UiVertex] = bytemuck::cast_slice(&output.vertices);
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
    renderer.prepare_ui(
        SIZE,
        &UiDrawData {
            vertices,
            indices: &output.indices,
            commands: &commands,
        },
    );
    renderer.request_capture();
    renderer.draw(&FrameDraw::clear(wgpu::Color::BLACK, SIZE));
    let image = renderer.take_capture()?.pixels;
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(png) = voxel_image::encode_png(SIZE.0, SIZE.1, &image) {
        let _ = std::fs::write(dir.join(name), png);
    }
    Some(image)
}

/// One pixel of the image as bytes.
fn pixel(image: &[u8], x: u32, y: u32) -> [u8; 4] {
    let at = ((y * SIZE.0 + x) * 4) as usize;
    [image[at], image[at + 1], image[at + 2], image[at + 3]]
}

/// The pointer moved to a point.
fn moved(x: f32, y: f32) -> Event {
    Event {
        x,
        y,
        ..Event::of(EventKind::PointerMoved)
    }
}

/// The primary button pressed or released at a point.
fn button_event(x: f32, y: f32, pressed: bool) -> Event {
    Event {
        x,
        y,
        pressed,
        ..Event::of(EventKind::MouseButton)
    }
}

/// Everything the showcase keeps between frames.
struct Showcase {
    /// Drag value states.
    drags: [voxel_gui::DragHandle; 8],
    /// The combo box.
    combo: voxel_gui::ComboHandle,
    /// The colour editors.
    colors: [voxel_gui::ColorHandle; 2],
    /// The tree's scroll.
    tree_scroll: voxel_gui::ScrollHandle,
    /// The table.
    table: voxel_gui::TableHandle,
    /// The log.
    log: voxel_gui::LogHandle,
}

impl Showcase {
    /// Fresh states.
    fn new() -> Self {
        Self {
            drags: std::array::from_fn(|_| drag_state()),
            combo: combo_state(),
            colors: [color_state(), color_state()],
            tree_scroll: scroll_state(),
            table: table_state(),
            log: log_state(),
        }
    }
}

/// The left column: sections of properties.
fn properties(showcase: &Showcase, theme: &Theme) -> impl Element<()> + use<> {
    let palette = theme.palette;
    let drags = showcase.drags.clone();
    let colors = showcase.colors.clone();
    let combo_handle = showcase.combo.clone();
    let light = collapsing_header::<()>("Point Light", true)
        .icon(icons::BULB)
        .enable_check(true, |_| ())
        .on_toggle(|_| ())
        .trailing(voxel_gui::icon_button::<()>(icons::KEBAB))
        .trailing(voxel_gui::icon_button::<()>(icons::TRASH))
        .body(property_table([
            property_row(
                "Intensity",
                drag_value::<()>(FocusId::named("intensity"), drags[0].clone(), 12.5)
                    .format(NumberFormat::parse("%.2f"))
                    .on_gesture(|_| ()),
            ),
            property_row(
                "Radius",
                slider::<()>(FocusId::named("radius"), drags[1].clone(), 3.2, 0.0, 10.0)
                    .format(NumberFormat::parse("%.2f m"))
                    .on_gesture(|_| ()),
            ),
            property_row(
                "Colour",
                color_edit::<()>(
                    FocusId::named("light-color"),
                    colors[0].clone(),
                    Rgba::new(0.95, 0.62, 0.2, 1.0),
                )
                .on_gesture(|_| ()),
            ),
            property_row(
                "Falloff",
                combo::<(), _>(
                    FocusId::named("falloff"),
                    combo_handle,
                    ["Inverse square", "Linear", "None"],
                    Some(0),
                )
                .on_select(|_| ()),
            ),
            property_row("Casts shadows", check_row::<()>("", true).on_toggle(|_| ())),
            property_row("Cookie", text("none").secondary()).muted(),
            property_span(separator_text("Advanced")),
            property_row(
                "Samples",
                drag_value::<()>(FocusId::named("samples"), drags[2].clone(), 64.0)
                    .integer()
                    .range(ValueRange::between(1.0, 256.0))
                    .on_gesture(|_| ()),
            ),
        ]));
    let transform = collapsing_header::<()>("Transform", true)
        .icon(icons::MOVE)
        .on_toggle(|_| ())
        .body(property_table([
            property_row(
                "Position",
                vector_drag::<()>(
                    FocusId::named("position"),
                    [drags[3].clone(), drags[4].clone(), drags[5].clone()],
                    [1.25, -0.5, 8.0],
                )
                .on_gesture(|_, _| ()),
            ),
            property_row(
                "Rotation",
                vector_drag::<()>(
                    FocusId::named("rotation"),
                    [drags[6].clone(), drags[7].clone(), drags[3].clone()],
                    [0.0, 45.0, 0.0],
                )
                .format(NumberFormat::parse("%.1f"))
                .on_gesture(|_, _| ()),
            ),
        ]));
    let closed = collapsing_header::<()>("Voxel Physics", false)
        .icon(icons::COMPONENT)
        .on_toggle(|_| ());
    v_flex()
        .w(440.0)
        .gap(6.0)
        .p(8.0)
        .bg(palette.panel_background)
        .child(text("Inspector").small().secondary())
        .child(light)
        .child(transform)
        .child(closed)
}

/// The tree rows of the showcase.
fn tree_panel(showcase: &Showcase, theme: &Theme) -> impl Element<()> + use<> {
    let palette = theme.palette;
    let mut open = ExpandState::new();
    open.expand_all_of(&["scene", "player", "lights"]);
    let children = |key: &&str| match *key {
        "scene" => vec!["player", "lights", "ground"],
        "player" => vec!["camera", "body"],
        "lights" => vec!["sun", "lamp", "fill"],
        _ => Vec::new(),
    };
    let model = TreeModel::flatten(&["scene"], children, &open);
    let mut selection = TreeSelection::new();
    selection.click(&model, &"camera", voxel_gui::Modifiers(0));
    selection.click(
        &model,
        &"lamp",
        voxel_gui::Modifiers(voxel_gui::Modifiers::CONTROL),
    );
    let items = model.items().to_vec();
    let selected = selection.selected().to_vec();
    v_flex()
        .w(300.0)
        .h(190.0)
        .bg(palette.panel_background)
        .child(
            row_list::<(), _>(
                FocusId::named("tree"),
                showcase.tree_scroll.clone(),
                items.len(),
                22.0,
                move |index| {
                    let item = &items[index];
                    let icon = match item.key {
                        "scene" => icons::SCENE,
                        "camera" => icons::CAMERA,
                        "sun" | "lamp" | "fill" => icons::BULB,
                        _ => icons::ENTITY,
                    };
                    let mut row = tree_row::<()>(item.depth, item.key)
                        .icon(icon)
                        .selected(selected.contains(&item.key))
                        .cursor(item.key == "lamp")
                        .on_click(())
                        .on_toggle(|_, _| ())
                        .drag_source(index, Ghost::label(item.key))
                        .on_drop::<usize>(RowZones::ALL, |_| true, |_, _| ());
                    if item.has_children {
                        row = row.branch(item.expanded);
                    }
                    if item.key == "sun" {
                        row = row.badge(voxel_gui::icon(icons::EYE_OFF).size(12.0));
                    }
                    row
                },
            )
            .on_key(|_| None),
        )
}

/// The table of the showcase.
fn table_panel(showcase: &Showcase, theme: &Theme) -> impl Element<()> + use<> {
    let palette = theme.palette;
    v_flex()
        .w(300.0)
        .h(150.0)
        .bg(palette.panel_background)
        .child(
            table::<()>(
                FocusId::named("table"),
                showcase.table.clone(),
                vec![
                    Column::stretch("Zone", 3.0),
                    Column::fixed("Calls", 50.0).sortable().right_aligned(),
                    Column::fixed("ms", 56.0).sortable().right_aligned(),
                ],
                40,
                20.0,
                |index| {
                    let name =
                        ["render.world", "physics.step", "scene.resolve", "audio.mix"][index % 4];
                    let cells: Vec<Box<dyn Element<()>>> = vec![
                        Box::new(
                            tree_row::<()>(index % 2, name)
                                .cell()
                                .branch(index % 3 == 0)
                                .icon(icons::CIRCLE),
                        ),
                        Box::new(text(format!("{}", index * 3 + 1)).secondary()),
                        Box::new(text(format!("{:.2}", index as f32 * 0.37))),
                    ];
                    table_row(cells).selected(index == 2)
                },
            )
            .sorted(2, false)
            .on_sort(|_| ())
            .striped(),
        )
}

/// The console of the showcase.
fn log_panel(showcase: &Showcase, theme: &Theme) -> impl Element<()> + use<> {
    let palette = theme.palette;
    v_flex()
        .w(300.0)
        .h(130.0)
        .bg(palette.panel_background)
        .child(log_view(
            FocusId::named("log"),
            showcase.log.clone(),
            80,
            |index| {
                let line = LogLine::new(format!(
                    "[{:03}] {}",
                    index,
                    [
                        "loaded project",
                        "warning: missing material",
                        "error: shader failed",
                        "built 12 models"
                    ][index % 4]
                ));
                match index % 4 {
                    1 => line.colored(Rgba::hex(0xD9A441)),
                    2 => line.colored(Rgba::hex(0xD1544F)),
                    _ => line,
                }
            },
        ))
}

/// The whole showcase.
fn view(showcase: &Showcase, theme: &Theme) -> impl Element<()> + use<> {
    let palette = theme.palette;
    h_flex()
        .full()
        .bg(palette.window_background)
        .p(10.0)
        .gap(10.0)
        .child(properties(showcase, theme))
        .child(
            v_flex()
                .gap(10.0)
                .child(text("Hierarchy").small().secondary())
                .child(tree_panel(showcase, theme))
                .child(text("Profiler").small().secondary())
                .child(table_panel(showcase, theme))
                .child(text("Console").small().secondary())
                .child(log_panel(showcase, theme)),
        )
        .child(
            v_flex()
                .gap(8.0)
                .w(170.0)
                .child(text("Controls").small().secondary())
                .child(
                    h_flex()
                        .gap(2.0)
                        .child(toggle_button::<()>(icons::MOVE, true))
                        .child(toggle_button::<()>(icons::ROTATE, false))
                        .child(toggle_button::<()>(icons::SCALE, false)),
                )
                .child(progress_bar(Some(0.62)).overlay("62%"))
                .child(progress_bar(None))
                .child(
                    h_flex()
                        .gap(8.0)
                        .items_center()
                        .child(spinner(8.0))
                        .child(text("Building")),
                )
                .child(selectable::<()>("Selected row", true).icon(icons::FILE))
                .child(
                    selectable::<()>("Plain row", false)
                        .icon(icons::FOLDER)
                        .trailing("3"),
                )
                .child(selectable::<()>("Disabled row", false).disabled(true))
                .child(tooltip(
                    button::<()>("Hover for tip").icon(icons::INFO),
                    "A tooltip",
                ))
                .child(check_row::<()>("Show gizmos", true).on_toggle(|_| ())),
        )
}

/// Renders the widgets at rest and checks that colours and rows are where
/// they belong.
#[test]
fn widgets_render() {
    let Ok(_) = Renderer::headless(SIZE.0, SIZE.1) else {
        return;
    };
    let showcase = Showcase::new();
    let mut gui: Gui<()> = Gui::new(Theme::dark(Accent::Amber));
    gui.set_linear_output(true);
    let size = Size::new(SIZE.0 as f32, SIZE.1 as f32);
    gui.set_time(Duration::from_millis(1));
    gui.frame(size, 1.0, |theme| view(&showcase, theme));
    gui.event(&moved(700.0, 120.0));
    gui.set_time(Duration::from_millis(100));
    gui.frame(size, 1.0, |theme| view(&showcase, theme));
    gui.event(&button_event(620.0, 520.0, true));
    gui.event(&moved(300.0, 520.0));
    gui.event(&moved(100.0, 520.0));
    gui.event(&button_event(100.0, 520.0, false));
    gui.set_time(Duration::from_millis(200));
    gui.frame(size, 1.0, |theme| view(&showcase, theme));
    let Some(image) = render_to_png(&mut gui, "voxel_gui_widgets.png") else {
        return;
    };
    assert_eq!(image.len(), (SIZE.0 * SIZE.1 * 4) as usize);
    let background = pixel(&image, 960, 690);
    assert!(
        background[0] < 0x30 && background[2] < 0x30,
        "{background:?}"
    );
    let swatch = pixel(&image, 300, 130);
    assert!(
        swatch[0] > 0xD0 && swatch[2] < 0x60,
        "the orange swatch is drawn: {swatch:?}"
    );
}

/// Renders an open combo, an open colour picker and a tooltip, to look at.
#[test]
fn popups_render() {
    let Ok(_) = Renderer::headless(SIZE.0, SIZE.1) else {
        return;
    };
    let combo_handle = combo_state();
    let colors = color_state();
    let drag = drag_state();
    let build = |theme: &Theme| {
        let palette = theme.palette;
        v_flex()
            .full()
            .bg(palette.window_background)
            .p(12.0)
            .gap(12.0)
            .child(
                h_flex()
                    .gap(12.0)
                    .child(
                        combo::<(), _>(
                            FocusId::named("combo"),
                            combo_handle.clone(),
                            [
                                ComboItem::new("Inverse square").with_icon(icons::SUN),
                                ComboItem::new("Linear"),
                                ComboItem::new("Quadratic"),
                                ComboItem::new("Cutoff").disabled(),
                                ComboItem::new("None"),
                            ],
                            Some(1),
                        )
                        .w(180.0)
                        .searchable()
                        .on_select(|_| ()),
                    )
                    .child(
                        color_edit::<()>(
                            FocusId::named("color"),
                            colors.clone(),
                            Rgba::new(0.2, 0.55, 0.85, 0.7),
                        )
                        .with_alpha()
                        .w(120.0)
                        .on_gesture(|_| ()),
                    )
                    .child(
                        drag_value::<()>(FocusId::named("drag"), drag.clone(), 3.0)
                            .w(120.0)
                            .tint(palette.axis_x)
                            .label("X")
                            .tooltip("Position along the X axis")
                            .on_gesture(|_| ()),
                    ),
            )
            .child(tooltip(
                button::<()>("Hover me").w(160.0),
                "Creates a new entity under the selection",
            ))
    };
    let mut gui: Gui<()> = Gui::new(Theme::dark(Accent::Blue));
    gui.set_linear_output(true);
    let size = Size::new(SIZE.0 as f32, SIZE.1 as f32);
    gui.set_time(Duration::from_millis(1));
    gui.frame(size, 1.0, build);
    gui.event(&moved(260.0, 24.0));
    gui.event(&button_event(260.0, 24.0, true));
    gui.event(&button_event(260.0, 24.0, false));
    combo_handle.borrow_mut().open(1);
    gui.set_time(Duration::from_millis(100));
    gui.frame(size, 1.0, build);
    gui.event(&moved(400.0, 24.0));
    gui.set_time(Duration::from_millis(900));
    gui.frame(size, 1.0, build);
    let Some(image) = render_to_png(&mut gui, "voxel_gui_popups.png") else {
        return;
    };
    assert_eq!(image.len(), (SIZE.0 * SIZE.1 * 4) as usize);
}
