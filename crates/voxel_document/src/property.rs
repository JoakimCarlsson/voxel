//! Typed property values of component records.

use crate::guid::Guid;
use voxel_math::{Quat, Transform, Vec3};

/// An RGB colour in linear channels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color {
    /// Red.
    pub r: f32,
    /// Green.
    pub g: f32,
    /// Blue.
    pub b: f32,
}

impl Color {
    /// Creates a colour from its channels.
    pub const fn new(r: f32, g: f32, b: f32) -> Self {
        Self { r, g, b }
    }
}

impl Default for Color {
    /// White, as the C++ engine's default colour.
    fn default() -> Self {
        Self::new(1.0, 1.0, 1.0)
    }
}

/// The type of a property value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum PropertyType {
    /// A boolean.
    #[default]
    Bool = 0,
    /// A 64-bit integer.
    Int = 1,
    /// A 32-bit float.
    Float = 2,
    /// Free text.
    String = 3,
    /// The key of one option of a fixed set.
    Enum = 4,
    /// Three floats.
    Vec3 = 5,
    /// An RGB colour.
    Color = 6,
    /// A quaternion.
    Rotation = 7,
    /// A basis and an origin.
    Transform = 8,
    /// A reference to an asset.
    AssetRef = 9,
    /// A reference to an entity.
    EntityRef = 10,
    /// A reference to a component of an entity.
    ComponentRef = 11,
    /// A list of values.
    Array = 12,
}

/// Every property type with its serialised key.
const TYPE_KEYS: [(PropertyType, &str); 13] = [
    (PropertyType::Bool, "bool"),
    (PropertyType::Int, "int"),
    (PropertyType::Float, "float"),
    (PropertyType::String, "string"),
    (PropertyType::Enum, "enum"),
    (PropertyType::Vec3, "vec3"),
    (PropertyType::Color, "color"),
    (PropertyType::Rotation, "rotation"),
    (PropertyType::Transform, "transform"),
    (PropertyType::AssetRef, "asset"),
    (PropertyType::EntityRef, "entity"),
    (PropertyType::ComponentRef, "component"),
    (PropertyType::Array, "array"),
];

impl PropertyType {
    /// The serialised key of the type.
    pub fn key(self) -> &'static str {
        TYPE_KEYS
            .iter()
            .find(|(candidate, _)| *candidate == self)
            .map_or("bool", |(_, key)| key)
    }

    /// The type a serialised key names.
    pub fn from_key(key: &str) -> Option<Self> {
        TYPE_KEYS
            .iter()
            .find(|(_, candidate)| *candidate == key)
            .map(|(property, _)| *property)
    }

    /// The type a wire code names.
    pub fn from_code(code: u8) -> Option<Self> {
        TYPE_KEYS
            .iter()
            .map(|(property, _)| *property)
            .find(|property| *property as u8 == code)
    }
}

/// A reference to an asset by identity, with the path it last had.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AssetReference {
    /// The asset identity.
    pub asset: Guid,
    /// The path the asset last had, for display and recovery.
    pub last_known_path: String,
}

/// A reference to an entity, through the prefab instances that contain it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EntityReference {
    /// The chain of prefab instances leading to the entity.
    pub instances: Vec<Guid>,
    /// The entity inside the innermost prefab or scene.
    pub entity: Guid,
}

/// A property value; the field matching [`PropertyValue::kind`] is the one that
/// carries meaning.
#[derive(Clone, Debug, PartialEq)]
pub struct PropertyValue {
    /// The type of the value.
    pub kind: PropertyType,
    /// The value of a boolean.
    pub boolean: bool,
    /// The value of an integer.
    pub integer: i64,
    /// The value of a float.
    pub number: f32,
    /// The value of a string or the option key of an enum.
    pub text: String,
    /// The value of a vector.
    pub vector: Vec3,
    /// The value of a colour.
    pub color: Color,
    /// The value of a rotation.
    pub rotation: Quat,
    /// The value of a transform.
    pub transform: Transform,
    /// The value of an asset reference.
    pub asset: AssetReference,
    /// The value of an entity reference, or the owner of a component reference.
    pub entity: EntityReference,
    /// The component of a component reference.
    pub component: Guid,
    /// The elements of an array.
    pub items: Vec<PropertyValue>,
}

impl Default for PropertyValue {
    /// A false boolean with every other field at its default.
    fn default() -> Self {
        Self {
            kind: PropertyType::Bool,
            boolean: false,
            integer: 0,
            number: 0.0,
            text: String::new(),
            vector: Vec3::default(),
            color: Color::default(),
            rotation: Quat::IDENTITY,
            transform: Transform::IDENTITY,
            asset: AssetReference::default(),
            entity: EntityReference::default(),
            component: Guid::NONE,
            items: Vec::new(),
        }
    }
}

impl PropertyValue {
    /// The default value of a type.
    pub fn of_kind(kind: PropertyType) -> Self {
        Self {
            kind,
            ..Self::default()
        }
    }
}

/// A named property of a component record.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PropertyEntry {
    /// The property key.
    pub key: String,
    /// The property value.
    pub value: PropertyValue,
}
