//! A library holding a model, and records built from the built-in schemas.

use std::path::PathBuf;

use voxel_assets::{AssetLibrary, VoxModel, VoxObject};
use voxel_authoring::document::components::{
    asset_value, make_component, make_entity, set_property,
};
use voxel_authoring::registry::Registry;
use voxel_document::{
    AssetReference, ComponentRecord, EntityRecord, Guid, PropertyType, PropertyValue,
};
use voxel_grid::Dims;
use voxel_stage::Context;

/// The path of the test model.
pub const MODEL_PATH: &str = "crates/wooden.vox";

/// A library with one 2x2x2 model, and the built-in registry.
pub struct Fixture {
    /// The library.
    pub assets: AssetLibrary,
    /// The registry.
    pub registry: Registry,
    /// The identity of the model.
    pub model: Guid,
}

impl Fixture {
    /// Builds the fixture.
    pub fn new() -> Self {
        let mut assets = AssetLibrary::new(PathBuf::from("."));
        let model = Guid::generate();
        let object = VoxObject {
            name: String::new(),
            dims: Dims { x: 2, y: 2, z: 2 },
            cells: vec![60; 8],
        };
        assets
            .add_vox_model(MODEL_PATH, VoxModel::new(vec![object], Vec::new()))
            .expect("model is added");
        assets.index_mut().add(model, MODEL_PATH.to_owned());
        Self {
            assets,
            registry: Registry::builtin(),
            model,
        }
    }

    /// The adapter context.
    pub fn context(&mut self) -> Context<'_> {
        Context {
            assets: &mut self.assets,
            registry: &self.registry,
        }
    }

    /// A reference to the model.
    pub fn model_reference(&self) -> AssetReference {
        AssetReference {
            asset: self.model,
            last_known_path: MODEL_PATH.to_owned(),
        }
    }

    /// A component of a built-in type with its defaults.
    pub fn component(&self, key: &str) -> ComponentRecord {
        make_component(self.registry.find(key).expect("type is registered"))
    }

    /// A voxel model component naming the model.
    pub fn model_component(&self) -> ComponentRecord {
        let mut record = self.component("voxel.model");
        set_property(&mut record, "asset", asset_value(&self.model_reference()));
        record
    }

    /// A voxel body component of a mode.
    pub fn body_component(&self, mode: &str) -> ComponentRecord {
        let mut record = self.component("voxel.body");
        set_property(&mut record, "mode", text(PropertyType::Enum, mode));
        record
    }
}

/// A text property value.
pub fn text(kind: PropertyType, value: &str) -> PropertyValue {
    PropertyValue {
        kind,
        text: value.to_owned(),
        ..PropertyValue::default()
    }
}

/// A float property value.
pub fn float(value: f32) -> PropertyValue {
    PropertyValue {
        kind: PropertyType::Float,
        number: value,
        ..PropertyValue::default()
    }
}

/// An entity with components.
pub fn entity(name: &str, components: Vec<ComponentRecord>) -> EntityRecord {
    let mut record = make_entity(name);
    record.components = components;
    record
}
