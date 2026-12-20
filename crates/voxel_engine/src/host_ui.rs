//! The game's interface in the frame: the events queued for it, its layout and
//! drawing, and handing what it drew to the renderer.

use std::collections::HashMap;

use voxel_render::{Renderer, UiCommand, UiDrawData, UiVertex};
use voxel_ui::Event;
use voxel_ui::geometry::{Rect, Vec2};

use crate::Scene;
use crate::host_profile::DrawStats;

/// The interface of the scene as the frame drives it.
#[derive(Default)]
pub struct InterfaceHost {
    /// Events translated from the window, routed at the next
    /// [`InterfaceHost::process_events`].
    events: Vec<Event>,
    /// The viewport last handed to the interface.
    viewport: Option<Vec2>,
    /// The renderer's texture of each image the game made.
    images: HashMap<u64, u64>,
}

impl InterfaceHost {
    /// Makes the interface record what it draws, with the system font.
    pub fn enable_drawing(scene: &mut Scene) {
        scene
            .ui_mut()
            .enable_drawing(voxel_ui::drawlist::find_system_font());
    }

    /// Queues an event for the next routing.
    pub fn push_event(&mut self, event: Event) {
        self.events.push(event);
    }

    /// Gives the interface a viewport at the origin of `size` pixels when it
    /// differs from the last one.
    pub fn set_viewport(&mut self, scene: &mut Scene, size: Vec2) {
        if self.viewport == Some(size) {
            return;
        }
        self.viewport = Some(size);
        scene
            .ui_mut()
            .set_viewport_rect(Rect::new(Vec2::default(), size));
    }

    /// Routes the queued events to the controls and updates what the interface
    /// says it wants. An interface that is not interactive drops them.
    pub fn process_events(&mut self, scene: &mut Scene) {
        let interface = scene.ui().interface();
        let events = std::mem::take(&mut self.events);
        let world = scene.ui_mut().world_mut();
        let interactive = world.ui(interface).is_some_and(|state| state.interactive);
        if !interactive {
            return;
        }
        for event in &events {
            world.process_event(interface, event);
        }
        world.finish_events(interface);
    }

    /// Whether the interface wants the mouse.
    pub fn wants_mouse(scene: &Scene) -> bool {
        let ui = scene.ui();
        ui.world()
            .ui(ui.interface())
            .is_some_and(|state| state.wants_mouse)
    }

    /// Whether the interface wants the keyboard.
    pub fn wants_keyboard(scene: &Scene) -> bool {
        let ui = scene.ui();
        ui.world()
            .ui(ui.interface())
            .is_some_and(|state| state.wants_keyboard)
    }

    /// Applies the entity hierarchy to the controls and lays them out.
    pub fn layout(scene: &mut Scene) {
        scene.resolve_ui_hierarchy();
        let interface = scene.ui().interface();
        scene.ui_mut().world_mut().update_ui(interface);
    }

    /// Records what the controls draw.
    pub fn draw(scene: &mut Scene) {
        let interface = scene.ui().interface();
        scene.ui().world().draw_ui(interface);
    }

    /// What the last drawing holds, none when the interface does not draw.
    pub fn draw_stats(scene: &Scene) -> Option<DrawStats> {
        scene.ui().draw_list().map(|list| {
            list.with_data(|vertices, _, commands| DrawStats {
                commands: commands.len(),
                vertices: vertices.len(),
            })
        })
    }

    /// Hands the renderer what the interface last drew, to be drawn over the
    /// world of the next frame, with the atlas when it changed and the
    /// images the game made since the last frame.
    pub fn submit(&mut self, scene: &mut Scene, renderer: &mut Renderer, pixels: (u32, u32)) {
        for image in scene.ui_mut().take_images() {
            let texture = renderer.create_ui_texture(image.width, image.height, &image.pixels);
            self.images.insert(image.id, texture);
        }
        let images = &self.images;
        let Some(list) = scene.ui().draw_list() else {
            return;
        };
        list.with_dirty_atlas(|extent, atlas| renderer.set_ui_atlas(extent, extent, atlas));
        list.with_data(|vertices, indices, commands| {
            let vertices: Vec<UiVertex> = vertices
                .iter()
                .map(|vertex| UiVertex {
                    position: vertex.position,
                    uv: vertex.uv,
                    rect_center: vertex.rect_center,
                    rect_half: vertex.rect_half,
                    color: vertex.color,
                    radii: vertex.radii,
                    stroke: vertex.stroke,
                    border_color: vertex.border_color,
                    mode: vertex.mode,
                })
                .collect();
            let commands: Vec<UiCommand> = commands
                .iter()
                .map(|command| UiCommand {
                    first_index: command.first_index,
                    index_count: command.index_count,
                    clip: command.clip,
                    texture: images
                        .get(&command.texture)
                        .copied()
                        .unwrap_or(command.texture),
                })
                .collect();
            renderer.prepare_ui(
                pixels,
                &UiDrawData {
                    vertices: &vertices,
                    indices,
                    commands: &commands,
                },
            );
        });
    }
}
