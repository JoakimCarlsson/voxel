//! Renders a showcase of the toolkit through the real interface pass on a
//! headless device and checks pixels. Skips when the machine has no adapter.
//! The image is written to the target directory for inspection.

use voxel_gui::{
    Accent, Corners, Fill, FocusId, Gui, Point, Rgba, Size, Styled, Theme, button, canvas,
    checkbox, div, field, field_state, h_flex, icon, icons, text, v_flex,
};
use voxel_render::{FrameDraw, Renderer, UiCommand, UiDrawData, UiVertex, wgpu};

/// The size of the rendered window in pixels.
const SIZE: (u32, u32) = (480, 360);

/// The showcase tree.
fn showcase(theme: &Theme) -> impl voxel_gui::Element<()> + use<> {
    let palette = theme.palette;
    let swatch = |fill: Fill, radii: Corners| div().w(40.0).h(40.0).bg(fill).rounded(radii);
    v_flex()
        .full()
        .bg(palette.window_background)
        .p(12.0)
        .gap(10.0)
        .child(
            h_flex()
                .gap(10.0)
                .child(swatch(Fill::Solid(Rgba::hex(0xFF0000)), Corners::ZERO))
                .child(swatch(
                    Fill::Solid(Rgba::hex(0x00AA00)),
                    Corners::new(20.0, 0.0, 20.0, 0.0),
                ))
                .child(
                    div()
                        .w(40.0)
                        .h(40.0)
                        .bg(Rgba::hex(0x101030))
                        .border(4.0, Rgba::hex(0x3060FF))
                        .rounded(8.0),
                )
                .child(swatch(
                    Fill::Vertical(Rgba::WHITE, Rgba::BLACK),
                    Corners::all(4.0),
                ))
                .child(canvas(Size::new(120.0, 40.0), |cx, bounds| {
                    cx.circle(
                        Point::new(bounds.left() + 20.0, bounds.center().y),
                        14.0,
                        Rgba::hex(0xFFAA00),
                    );
                    cx.circle_outline(
                        Point::new(bounds.left() + 56.0, bounds.center().y),
                        14.0,
                        Rgba::WHITE,
                        2.0,
                    );
                    cx.triangle(
                        Point::new(bounds.left() + 78.0, bounds.bottom() - 4.0),
                        Point::new(bounds.left() + 118.0, bounds.bottom() - 4.0),
                        Point::new(bounds.left() + 98.0, bounds.top() + 4.0),
                        Rgba::hex(0x7BB04A),
                    );
                    cx.polyline(
                        &[
                            Point::new(bounds.left(), bounds.bottom()),
                            Point::new(bounds.left() + 30.0, bounds.top()),
                            Point::new(bounds.left() + 60.0, bounds.bottom()),
                            Point::new(bounds.left() + 90.0, bounds.top()),
                        ],
                        Rgba::hex(0xD1544F),
                        1.5,
                        false,
                    );
                })),
        )
        .child(
            h_flex()
                .gap(6.0)
                .items_center()
                .child(button("Button").icon(icons::PLUS))
                .child(button("Primary").primary())
                .child(button("Disabled").disabled(true))
                .child(crate::flat_icon()),
        )
        .child(
            h_flex()
                .gap(12.0)
                .child(checkbox("Checked", true))
                .child(checkbox("Unchecked", false)),
        )
        .child(text("The quick brown fox jumps over the lazy dog").size(13.0))
        .child(text("Small secondary text").small().secondary())
        .child(
            h_flex()
                .gap(8.0)
                .items_center()
                .child(icon(icons::FOLDER).size(16.0))
                .child(icon(icons::EYE).size(16.0).color(palette.axis_y))
                .child(icon(icons::TRASH).size(16.0).color(palette.error)),
        )
        .child(field(FocusId::named("field"), field_state("Editable text", false)).w(220.0))
}

/// A flat icon button.
fn flat_icon() -> impl voxel_gui::Element<()> {
    voxel_gui::icon_button::<()>(icons::SETTINGS)
}

/// One pixel of the image as bytes.
fn pixel(image: &[u8], x: u32, y: u32) -> [u8; 4] {
    let at = ((y * SIZE.0 + x) * 4) as usize;
    [image[at], image[at + 1], image[at + 2], image[at + 3]]
}

/// Whether two channels are within a tolerance.
fn near(a: u8, b: u8, tolerance: u8) -> bool {
    a.abs_diff(b) <= tolerance
}

/// Renders the showcase and checks colours, corners and borders.
#[test]
fn showcase_renders() {
    let Ok(mut renderer) = Renderer::headless(SIZE.0, SIZE.1) else {
        return;
    };
    let mut gui: Gui<()> = Gui::new(Theme::dark(Accent::Amber));
    gui.set_linear_output(true);
    gui.set_time(std::time::Duration::from_millis(1));
    gui.frame(Size::new(SIZE.0 as f32, SIZE.1 as f32), 1.0, |theme| {
        showcase(theme)
    });
    let output = gui.draw_output().clone();
    assert!(!output.is_empty());

    let update = gui.take_atlas_update();
    assert!(update.is_some());
    if let Some(update) = update {
        assert!(renderer.set_ui_atlas(update.extent, update.extent, update.pixels));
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
    let image = renderer
        .take_capture()
        .map(|capture| capture.pixels)
        .unwrap_or_default();
    assert_eq!(image.len(), (SIZE.0 * SIZE.1 * 4) as usize);

    let background = pixel(&image, 300, 300);
    assert!(
        near(background[0], 0x1B, 2)
            && near(background[1], 0x1B, 2)
            && near(background[2], 0x1E, 2),
        "{background:?}"
    );
    let red = pixel(&image, 12 + 20, 12 + 20);
    assert!(red[0] > 250 && red[1] < 5 && red[2] < 5, "{red:?}");
    let cut = pixel(&image, 12 + 50 + 1, 12 + 1);
    assert!(
        near(cut[0], 0x1B, 6) && cut[1] < 0x40,
        "square corner of the second swatch is cut away: {cut:?}"
    );
    let kept = pixel(&image, 12 + 50 + 38, 12 + 1);
    assert!(
        kept[1] > 0x80 && kept[0] < 0x20,
        "unrounded top right corner is kept: {kept:?}"
    );
    let border = pixel(&image, 12 + 100 + 20, 12 + 1);
    assert!(border[2] > 0xC0 && border[0] < 0x60, "border: {border:?}");
    let inside = pixel(&image, 12 + 100 + 20, 12 + 20);
    assert!(
        inside[2] < 0x50 && inside[0] < 0x20,
        "fill inside the border: {inside:?}"
    );
    let top = pixel(&image, 12 + 150 + 20, 12 + 2);
    let bottom = pixel(&image, 12 + 150 + 20, 12 + 37);
    assert!(
        top[0] > bottom[0] + 100,
        "vertical gradient: {top:?} {bottom:?}"
    );

    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(png) = voxel_image::encode_png(SIZE.0, SIZE.1, &image) {
        let _ = std::fs::write(dir.join("voxel_gui_showcase.png"), png);
    }
}

/// The game interface's own painter still draws through the same pass: a
/// rounded fill and a rounded outline.
#[test]
fn game_painter_still_renders() {
    use voxel_ui::drawlist::ListPainter;
    use voxel_ui::geometry::{Color, Rect, Vec2};
    use voxel_ui::painter::Painter;

    let Ok(mut renderer) = Renderer::headless(SIZE.0, SIZE.1) else {
        return;
    };
    let painter = ListPainter::new();
    painter.begin(Rect::new(
        Vec2::new(0.0, 0.0),
        Vec2::new(SIZE.0 as f32, SIZE.1 as f32),
    ));
    painter.fill_rect(
        Rect::new(Vec2::new(10.0, 10.0), Vec2::new(60.0, 40.0)),
        Color::new(1.0, 0.0, 0.0, 1.0),
        12.0,
    );
    painter.stroke_rect(
        Rect::new(Vec2::new(100.0, 10.0), Vec2::new(60.0, 40.0)),
        Color::new(0.0, 1.0, 0.0, 1.0),
        3.0,
        0.0,
    );
    let (vertices, indices, commands) = painter.with_data(|vertices, indices, commands| {
        (vertices.to_vec(), indices.to_vec(), commands.to_vec())
    });
    let converted: &[UiVertex] = bytemuck::cast_slice(&vertices);
    let commands: Vec<UiCommand> = commands
        .iter()
        .map(|command| UiCommand {
            first_index: command.first_index,
            index_count: command.index_count,
            clip: command.clip,
            texture: command.texture,
        })
        .collect();
    painter.with_dirty_atlas(|extent, pixels| renderer.set_ui_atlas(extent, extent, pixels));
    renderer.prepare_ui(
        SIZE,
        &UiDrawData {
            vertices: converted,
            indices: &indices,
            commands: &commands,
        },
    );
    renderer.request_capture();
    renderer.draw(&FrameDraw::clear(wgpu::Color::BLACK, SIZE));
    let image = renderer
        .take_capture()
        .map(|capture| capture.pixels)
        .unwrap_or_default();
    assert_eq!(image.len(), (SIZE.0 * SIZE.1 * 4) as usize);
    let filled = pixel(&image, 40, 30);
    assert!(filled[0] > 200 && filled[1] < 30, "fill: {filled:?}");
    let rounded_away = pixel(&image, 10, 10);
    assert!(
        rounded_away[0] < 30,
        "rounded corner is cut away: {rounded_away:?}"
    );
    let outline = pixel(&image, 101, 30);
    assert!(outline[1] > 200 && outline[0] < 30, "outline: {outline:?}");
    let hollow = pixel(&image, 130, 30);
    assert!(hollow[1] < 30, "inside the outline is empty: {hollow:?}");
}

/// Renders the gui's last frame on a headless device and writes it as a PNG.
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

/// Renders panes, a scroll area, a focused field with a selection, a popup
/// and a tooltip, to look at.
#[test]
fn interaction_showcase_renders() {
    use voxel_gui::{
        Axis, Interactive, PaneSize, PhysicalKey, Placement, Popup, scroll_area, scroll_state,
        split, split_state,
    };
    use voxel_window::{Event, EventKind};

    let sizes = split_state(vec![PaneSize::Px(140.0), PaneSize::Weight(1.0)]);
    let scroll = scroll_state();
    let edit = field_state("selected text here", false);
    let mut gui: Gui<()> = Gui::new(Theme::dark(Accent::Blue));
    gui.set_linear_output(true);
    let build = |theme: &Theme| {
        let palette = theme.palette;
        let rows = (0..40).map(|row| {
            h_flex()
                .px(6.0)
                .py(2.0)
                .hover_bg(palette.input_hovered)
                .child(icon(icons::FILE).size(13.0))
                .child(div().w(6.0))
                .child(text(format!("Row number {row}")))
        });
        v_flex()
            .full()
            .bg(palette.window_background)
            .child(
                split(Axis::Horizontal, sizes.clone())
                    .pane(
                        60.0,
                        v_flex()
                            .full()
                            .bg(palette.panel_background)
                            .p(8.0)
                            .gap(6.0)
                            .child(text("Hierarchy").small().secondary())
                            .child(
                                field(FocusId::named("filter"), edit.clone()).placeholder("Filter"),
                            )
                            .child(
                                button("Create")
                                    .icon(icons::PLUS)
                                    .tooltip("Create a new entity"),
                            ),
                    )
                    .pane(
                        60.0,
                        v_flex()
                            .full()
                            .bg(palette.title_bar)
                            .child(scroll_area(scroll.clone(), v_flex().children(rows))),
                    ),
            )
            .child(Popup::new(
                Placement::At(voxel_gui::Point::new(220.0, 40.0)),
                v_flex()
                    .w(140.0)
                    .p(4.0)
                    .bg(palette.panel_background)
                    .border(1.0, palette.border)
                    .rounded(3.0)
                    .child(text("Duplicate").tone(voxel_gui::Tone::Primary))
                    .child(text("Delete").tone(voxel_gui::Tone::Error)),
            ))
    };
    gui.set_time(std::time::Duration::from_millis(1));
    gui.frame(Size::new(SIZE.0 as f32, SIZE.1 as f32), 1.0, build);
    let events = [
        Event {
            x: 40.0,
            y: 40.0,
            ..Event::of(EventKind::PointerMoved)
        },
        Event {
            x: 40.0,
            y: 40.0,
            pressed: true,
            ..Event::of(EventKind::MouseButton)
        },
        Event {
            x: 40.0,
            y: 40.0,
            pressed: false,
            ..Event::of(EventKind::MouseButton)
        },
        Event {
            key: PhysicalKey::A,
            pressed: true,
            modifiers: voxel_gui::Modifiers(voxel_gui::Modifiers::CONTROL),
            ..Event::of(EventKind::Key)
        },
        Event {
            x: 300.0,
            y: 100.0,
            ..Event::of(EventKind::PointerMoved)
        },
        Event {
            dy: -3.0,
            ..Event::of(EventKind::MouseWheel)
        },
        Event {
            x: 60.0,
            y: 71.0,
            ..Event::of(EventKind::PointerMoved)
        },
    ];
    for event in &events {
        gui.event(event);
    }
    gui.set_time(std::time::Duration::from_millis(1000));
    gui.frame(Size::new(SIZE.0 as f32, SIZE.1 as f32), 1.0, build);
    gui.event(&Event {
        x: 60.0,
        y: 71.0,
        ..Event::of(EventKind::PointerMoved)
    });
    gui.set_time(std::time::Duration::from_millis(2000));
    gui.frame(Size::new(SIZE.0 as f32, SIZE.1 as f32), 1.0, build);
    if let Some(image) = render_to_png(&mut gui, "voxel_gui_interaction.png") {
        assert_eq!(image.len(), (SIZE.0 * SIZE.1 * 4) as usize);
    }
}
