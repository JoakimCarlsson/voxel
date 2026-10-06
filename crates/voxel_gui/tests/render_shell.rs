//! Renders the window shell (menu bar, dock, tabs, status bar, drag-to-dock
//! overlay, context menu and dialog) through the real interface pass on a
//! headless device, to look at. Skips when the machine has no adapter. The
//! images are written to the target directory.

use std::time::Duration;

use voxel_gui::{
    Accent, DockMsg, DockPanel, DockState, Element, FocusId, Gui, MenuHandle, MouseButton, PanelId,
    Point, Rect, Size, Styled, TabItem, Theme, bounds_cell, button, context_menu, dialog, div,
    dock_view, field, field_state, h_flex, icon, icons, menu, menu_bar, menu_item, menu_separator,
    menu_state, status_bar, status_divider, status_text, submenu, tab_widths, text, v_flex,
};
use voxel_render::{FrameDraw, Renderer, UiCommand, UiDrawData, UiVertex, wgpu};
use voxel_window::{Event, EventKind};

/// The size of the rendered window in pixels.
const SIZE: (u32, u32) = (1100, 700);

/// The messages the showcase sends.
#[derive(Clone, Debug, PartialEq)]
enum Msg {
    /// A dock message.
    Dock(DockMsg),
    /// Anything else.
    Other,
}

/// Rows of text for a panel.
fn rows(theme: &Theme, glyph: char, names: &[&str], selected: usize) -> impl Element<Msg> + use<> {
    let palette = theme.palette;
    let names: Vec<String> = names.iter().map(|name| (*name).to_owned()).collect();
    v_flex()
        .p(4.0)
        .gap(1.0)
        .children(names.into_iter().enumerate().map(move |(index, name)| {
            h_flex()
                .items_center()
                .gap(6.0)
                .px(6.0)
                .py(2.0)
                .rounded(2.0)
                .when(index == selected, |row| row.bg(palette.input_active))
                .hover_bg(palette.input_hovered)
                .child(icon(glyph).size(13.0).color(palette.text_secondary))
                .child(text(name))
        }))
}

/// What a panel shows.
fn panel_content(theme: &Theme, id: &PanelId) -> Box<dyn Element<Msg>> {
    let palette = theme.palette;
    match id.as_str() {
        "Hierarchy" => Box::new(rows(
            theme,
            icons::ENTITY,
            &[
                "main.scene",
                "  Sun",
                "  Camera",
                "  Hero",
                "  Crate stack",
                "  Lamp",
            ],
            3,
        )),
        "Project" => Box::new(rows(
            theme,
            icons::FOLDER,
            &["models", "prefabs", "scenes", "sounds", "project.voxel"],
            0,
        )),
        "Inspector" => Box::new(
            v_flex()
                .p(8.0)
                .gap(6.0)
                .child(text("Hero").large())
                .child(text("Transform").small().secondary())
                .child(field::<Msg>(
                    FocusId::named("x"),
                    field_state("1.25", false),
                ))
                .child(field::<Msg>(
                    FocusId::named("y"),
                    field_state("0.00", false),
                ))
                .child(button::<Msg>("Add Component").icon(icons::PLUS)),
        ),
        "Console" => Box::new(
            v_flex()
                .p(6.0)
                .gap(2.0)
                .child(text("Loaded scene main.scene in 12 ms").color(palette.text_secondary))
                .child(
                    text("warning: prefab hero.prefab has an unresolved override")
                        .tone(voxel_gui::Tone::Warning),
                )
                .child(text("Saved main.scene")),
        ),
        other => Box::new(
            v_flex()
                .p(8.0)
                .child(text(format!("{other} panel")).secondary()),
        ),
    }
}

/// The whole window: menu bar, dock and status bar.
fn window(
    theme: &Theme,
    dock: &DockState,
    menus: &MenuHandle,
    popup: Option<voxel_gui::Popup<Msg>>,
) -> Box<dyn Element<Msg>> {
    let palette = theme.palette;
    let file = vec![
        menu_item("New Scene", Msg::Other)
            .shortcut("Ctrl+N")
            .icon(icons::FILE),
        menu_item("Open Project...", Msg::Other)
            .shortcut("Ctrl+O")
            .icon(icons::FOLDER_OPEN),
        submenu(
            "Recent Projects",
            vec![
                menu_item("~/Documents/voxel/world", Msg::Other),
                menu_item("~/Documents/voxel/materials", Msg::Other),
            ],
        ),
        menu_separator(),
        menu_item("Save", Msg::Other)
            .shortcut("Ctrl+S")
            .icon(icons::SAVE),
        menu_item("Save All", Msg::Other)
            .shortcut("Ctrl+Shift+S")
            .disabled(),
        menu_separator(),
        menu_item("Show Grid", Msg::Other).checked(true),
        menu_item("Quit", Msg::Other).shortcut("Ctrl+Q"),
    ];
    let menus_data = vec![
        menu("File", file),
        menu(
            "Edit",
            vec![menu_item("Undo", Msg::Other).shortcut("Ctrl+Z")],
        ),
        menu("Window", vec![menu_item("Reset Layout", Msg::Other)]),
        menu("Help", vec![menu_item("About", Msg::Other)]),
    ];
    let mut root = v_flex::<Msg>()
        .full()
        .child(
            menu_bar(menus_data, menus.clone(), Msg::Other)
                .trailing(button::<Msg>("Play").icon(icons::PLAY).primary()),
        )
        .child(dock_view(dock, theme, Msg::Dock, |id, _| {
            let icon = match id.as_str() {
                "Hierarchy" => icons::LIST,
                "Project" => icons::FOLDER,
                "Inspector" => icons::SETTINGS,
                "Console" => icons::TEXT,
                _ => icons::COMPONENT,
            };
            DockPanel::new(id.as_str(), panel_content(theme, id)).icon(icon)
        }))
        .child(status_bar(
            theme,
            vec![
                Box::new(icon(icons::INFO).size(12.0).color(palette.text_secondary)),
                Box::new(status_text("Ready")),
                Box::new(status_divider(theme)),
                Box::new(status_text("main.scene")),
            ],
            vec![
                Box::new(status_text("Selected: Hero")),
                Box::new(status_text("60 fps")),
            ],
        ));
    if let Some(popup) = popup {
        root = root.child(popup);
    }
    Box::new(root)
}

/// Renders the gui's last frame on a headless device and writes a PNG.
fn render(gui: &mut Gui<Msg>, name: &str) -> Option<Vec<u8>> {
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
    renderer.draw(&FrameDraw::clear(
        wgpu::Color {
            r: 0.05,
            g: 0.09,
            b: 0.16,
            a: 1.0,
        },
        SIZE,
    ));
    let image = renderer.take_capture()?.pixels;
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(png) = voxel_image::encode_png(SIZE.0, SIZE.1, &image) {
        let _ = std::fs::write(dir.join(name), png);
    }
    Some(image)
}

/// A gui over the showcase window.
fn gui() -> Gui<Msg> {
    let mut gui = Gui::new(Theme::dark(Accent::Amber));
    gui.set_linear_output(true);
    gui
}

/// The window size in logical pixels.
fn viewport() -> Size {
    Size::new(SIZE.0 as f32, SIZE.1 as f32)
}

/// Sends a pointer move.
fn pointer(gui: &mut Gui<Msg>, x: f32, y: f32) {
    gui.event(&Event {
        x,
        y,
        ..Event::of(EventKind::PointerMoved)
    });
}

/// Sends a primary button press or release.
fn press(gui: &mut Gui<Msg>, x: f32, y: f32, pressed: bool) {
    gui.event(&Event {
        x,
        y,
        pressed,
        button: MouseButton::Left,
        ..Event::of(EventKind::MouseButton)
    });
}

/// The editor window with the File menu and a submenu open.
#[test]
fn window_with_menu() {
    let dock = DockState::editor_default();
    let menus = menu_state();
    let mut gui = gui();
    let mut time = Duration::from_millis(1);
    let mut frame = |gui: &mut Gui<Msg>| {
        time += Duration::from_millis(40);
        gui.set_time(time);
        gui.frame(viewport(), 1.0, |theme| window(theme, &dock, &menus, None));
    };
    frame(&mut gui);
    pointer(&mut gui, 20.0, 11.0);
    press(&mut gui, 20.0, 11.0, true);
    press(&mut gui, 20.0, 11.0, false);
    frame(&mut gui);
    pointer(&mut gui, 80.0, 21.0 + 4.0 + 24.0 * 2.0 + 12.0);
    frame(&mut gui);
    let image = render(&mut gui, "voxel_gui_shell_menu.png");
    if let Some(image) = image {
        assert_eq!(image.len(), (SIZE.0 * SIZE.1 * 4) as usize);
        let central = dock.central_rect();
        let at = (
            (central.center().x as u32 + 200).min(SIZE.0 - 1),
            central.center().y as u32,
        );
        let index = ((at.1 * SIZE.0 + at.0) * 4) as usize;
        assert!(
            image[index + 2] > image[index],
            "the world shows through the central node"
        );
    }
}

/// A tab being dragged over the Inspector, with the drop preview shown.
#[test]
fn drag_to_dock_preview() {
    let dock = DockState::editor_default();
    let menus = menu_state();
    let mut gui = gui();
    let mut time = Duration::from_millis(1);
    let mut frame = |gui: &mut Gui<Msg>| {
        time += Duration::from_millis(40);
        gui.set_time(time);
        gui.frame(viewport(), 1.0, |theme| window(theme, &dock, &menus, None));
    };
    frame(&mut gui);
    let layout = dock.layout(Rect::from_xywh(0.0, 24.0, 1100.0, 700.0 - 24.0 - 23.0), 1.0);
    let console = layout
        .groups
        .iter()
        .find(|(id, _)| Some(*id) == dock.group_of(&PanelId::new("Console")))
        .map(|(_, rect)| *rect)
        .unwrap_or_default();
    let inspector = layout
        .groups
        .iter()
        .find(|(id, _)| Some(*id) == dock.group_of(&PanelId::new("Inspector")))
        .map(|(_, rect)| *rect)
        .unwrap_or_default();
    let items = [
        TabItem::new("Console"),
        TabItem::new("Animation"),
        TabItem::new("Profiler"),
    ];
    let widths = tab_widths(&items, gui.text(), &Theme::default());
    let tab = (
        console.left() + widths[0] + widths[1] * 0.4,
        console.top() + 12.0,
    );
    pointer(&mut gui, tab.0, tab.1);
    press(&mut gui, tab.0, tab.1, true);
    pointer(&mut gui, tab.0 + 12.0, tab.1 - 12.0);
    frame(&mut gui);
    let target = Point::new(inspector.left() + 24.0, inspector.center().y);
    pointer(&mut gui, target.x, target.y);
    frame(&mut gui);
    let image = render(&mut gui, "voxel_gui_shell_drag.png");
    if let Some(image) = image {
        assert_eq!(image.len(), (SIZE.0 * SIZE.1 * 4) as usize);
    }
}

/// A context menu over the Hierarchy and a modal dialog.
#[test]
fn context_menu_and_dialog() {
    let dock = DockState::editor_default();
    let menus = menu_state();
    let context = menu_state();
    let name = field_state("new_scene", false);
    let mut gui = gui();
    let mut time = Duration::from_millis(1);
    let rail = bounds_cell();
    let mut frame = |gui: &mut Gui<Msg>, with_dialog: bool| {
        time += Duration::from_millis(40);
        gui.set_time(time);
        gui.frame(viewport(), 1.0, |theme| {
            let popup = with_dialog.then(|| {
                dialog("New Scene", Msg::Other, Msg::Other)
                    .field(FocusId::named("scene_name"), name.clone())
                    .placeholder("Name")
                    .note("Creates scenes/new_scene.scene")
                    .validate(|typed| (typed.len() > 24).then(|| "name too long".to_owned()))
                    .build(theme)
            });
            Box::new(v_flex().full().child(context_menu(
                context.clone(),
                div().full().child(voxel_gui::measured(
                    rail.clone(),
                    window(theme, &dock, &menus, popup),
                )),
                vec![
                        menu_item("Create Entity", Msg::Other).icon(icons::PLUS),
                        menu_item("Duplicate", Msg::Other).shortcut("Ctrl+D").icon(icons::COPY),
                        menu_separator(),
                        menu_item("Delete", Msg::Other).shortcut("Del").icon(icons::TRASH),
                        menu_item("Rename", Msg::Other).shortcut("F2").disabled(),
                    ],
                Msg::Other,
            ))) as Box<dyn Element<Msg>>
        });
    };
    frame(&mut gui, false);
    pointer(&mut gui, 60.0, 120.0);
    gui.event(&Event {
        x: 60.0,
        y: 120.0,
        pressed: true,
        button: MouseButton::Right,
        ..Event::of(EventKind::MouseButton)
    });
    frame(&mut gui, false);
    let image = render(&mut gui, "voxel_gui_shell_context.png");
    assert!(image.is_none_or(|image| image.len() == (SIZE.0 * SIZE.1 * 4) as usize));

    context.borrow_mut().close();
    frame(&mut gui, true);
    frame(&mut gui, true);
    let image = render(&mut gui, "voxel_gui_shell_dialog.png");
    assert!(image.is_none_or(|image| image.len() == (SIZE.0 * SIZE.1 * 4) as usize));
}
