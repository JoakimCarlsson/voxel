//! The interface controls of the stage: one `voxel_ui` world with one
//! interface whose controls are realized from `Interface` components.

use std::collections::HashMap;
use std::sync::Arc;

use voxel_document::{ComponentRecord, PropertyType};
use voxel_ui::drawlist::ListPainter;
use voxel_ui::geometry::{Color, Rect};
use voxel_ui::props::{Properties, Value, kind_for_component};
use voxel_ui::{Handle as Node, World, default_theme};

use crate::error::StageError;

/// The control tree of the stage.
pub struct StageUi {
    /// Every control and the interface.
    world: World,
    /// The interface.
    interface: Node,
    /// The root control of the interface.
    root: Node,
    /// The control of each entity.
    nodes: HashMap<voxel_slot::Handle, Node>,
    /// The entities with controls in the order the controls were made.
    order: Vec<voxel_slot::Handle>,
    /// The images made that the renderer has not taken yet.
    new_images: Vec<UiImage>,
    /// How many images were made.
    next_image: u64,
}

/// What the names of images made with [`StageUi::create_image`] start
/// above, so that none is taken for a texture the renderer numbered.
const IMAGE_BASE: u64 = 1 << 40;

/// An image a game made for its interface, on its way to the renderer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UiImage {
    /// What controls name it by.
    pub id: u64,
    /// Its width in pixels.
    pub width: u32,
    /// Its height in pixels.
    pub height: u32,
    /// Its pixels as RGBA bytes, row by row from the top.
    pub pixels: Vec<u8>,
}

impl Default for StageUi {
    /// An interface with the default theme and no controls.
    fn default() -> Self {
        let mut world = World::new();
        let theme = world.themes_mut().insert(default_theme());
        let interface = world.create_ui(Some(theme));
        let root = world.ui(interface).map_or(Node::default(), |ui| ui.root);
        Self {
            world,
            interface,
            root,
            nodes: HashMap::new(),
            order: Vec::new(),
            new_images: Vec::new(),
            next_image: 0,
        }
    }
}

/// Converts the properties of a record to the form the control tree applies.
fn properties_of(record: &ComponentRecord) -> Properties {
    let mut result = Properties::new();
    for entry in &record.properties {
        let value = &entry.value;
        let converted = match value.kind {
            PropertyType::Bool => Value::Number(if value.boolean { 1.0 } else { 0.0 }),
            PropertyType::Int => Value::Number(value.integer as f64),
            PropertyType::Float => Value::Number(f64::from(value.number)),
            PropertyType::String | PropertyType::Enum => {
                Value::Text(value.text.clone().into_bytes())
            }
            PropertyType::Color => {
                Value::Color(Color::new(value.color.r, value.color.g, value.color.b, 1.0))
            }
            PropertyType::Array => Value::List(
                value
                    .items
                    .iter()
                    .map(|item| item.text.clone().into_bytes())
                    .collect(),
            ),
            _ => continue,
        };
        result.push((entry.key.clone(), converted));
    }
    result
}

impl StageUi {
    /// The control world.
    pub const fn world(&self) -> &World {
        &self.world
    }

    /// The control world, mutably.
    pub const fn world_mut(&mut self) -> &mut World {
        &mut self.world
    }

    /// The interface.
    pub const fn interface(&self) -> Node {
        self.interface
    }

    /// The root control of the interface.
    pub const fn root(&self) -> Node {
        self.root
    }

    /// The control an entity realizes.
    pub fn node_of(&self, entity: voxel_slot::Handle) -> Option<Node> {
        self.nodes.get(&entity).copied()
    }

    /// Makes the control of a component type for an entity, under the root.
    ///
    /// # Errors
    ///
    /// When the entity has a control or the type is not a control.
    pub fn attach(
        &mut self,
        entity: voxel_slot::Handle,
        component: &str,
    ) -> Result<Node, StageError> {
        if self.nodes.contains_key(&entity) {
            return Err(StageError::new(
                "Entity already has a user interface control",
            ));
        }
        let (code, vertical) = kind_for_component(component)
            .ok_or_else(|| StageError::new("Component type is not a user interface control"))?;
        let node = self.world.create_control(code, vertical);
        self.world.add_child(self.root, node);
        self.nodes.insert(entity, node);
        self.order.push(entity);
        Ok(node)
    }

    /// Names a control.
    pub fn set_name(&mut self, node: Node, name: &str) {
        if let Some(control) = self.world.control_mut(node) {
            control.name = name.as_bytes().to_vec();
        }
    }

    /// Applies the properties of a record to a control.
    pub fn apply_record(&mut self, node: Node, component: &str, record: &ComponentRecord) {
        self.world
            .apply_record(node, component, &properties_of(record));
    }

    /// Destroys the control of an entity.
    pub fn detach(&mut self, entity: voxel_slot::Handle) {
        let Some(node) = self.nodes.remove(&entity) else {
            return;
        };
        self.order.retain(|candidate| *candidate != entity);
        self.world.destroy_tree(node);
    }

    /// Moves each control under the control of its nearest ancestor entity that
    /// has one, or the root.
    pub fn resolve_hierarchy(
        &mut self,
        parent_of: impl Fn(voxel_slot::Handle) -> voxel_slot::Handle,
    ) {
        for entity in self.order.clone() {
            let Some(node) = self.node_of(entity) else {
                continue;
            };
            let mut target = self.root;
            let mut ancestor = parent_of(entity);
            while ancestor.is_valid() {
                if let Some(owner) = self.node_of(ancestor) {
                    target = owner;
                    break;
                }
                ancestor = parent_of(ancestor);
            }
            let current = self.world.control(node).and_then(|control| control.parent);
            if current != Some(target) {
                self.world.reparent(node, target);
            }
        }
    }

    /// Sets the rectangle the root fills.
    pub fn set_viewport_rect(&mut self, rect: Rect) {
        self.world.set_viewport_rect(self.interface, rect);
    }

    /// Switches input to the controls on or off.
    pub fn set_interactive(&mut self, interactive: bool) {
        self.world.set_interactive(self.interface, interactive);
    }

    /// Makes the interface measure and draw with a recording painter.
    pub fn enable_drawing(&mut self, font: Option<Vec<u8>>) {
        self.world.enable_drawing(self.interface, font);
    }

    /// Lays the controls out and records what they draw.
    pub fn draw(&mut self) {
        self.world.update_ui(self.interface);
        self.world.draw_ui(self.interface);
    }

    /// The recorded drawing, once drawing is enabled.
    pub fn draw_list(&self) -> Option<Arc<ListPainter>> {
        self.world
            .ui(self.interface)
            .and_then(|state| state.list.clone())
    }

    /// Makes an image of `width` by `height` pixels from RGBA bytes, row
    /// by row from the top, and returns what a texture rectangle or the
    /// icon of a button names it by. The renderer takes it with the next
    /// frame. Returns zero, which names no image, when an extent is zero or
    /// the bytes are not four for every pixel.
    pub fn create_image(&mut self, width: u32, height: u32, pixels: Vec<u8>) -> u64 {
        let wanted = u64::from(width) * u64::from(height) * 4;
        if wanted == 0 || pixels.len() as u64 != wanted {
            return 0;
        }
        self.next_image += 1;
        let id = IMAGE_BASE + self.next_image;
        self.new_images.push(UiImage {
            id,
            width,
            height,
            pixels,
        });
        id
    }

    /// Gives up the images made since the last call, for the renderer.
    pub fn take_images(&mut self) -> Vec<UiImage> {
        std::mem::take(&mut self.new_images)
    }
}
