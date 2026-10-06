//! Constructors of the property values a component type declares as defaults.

use voxel_document::{AssetReference, Color, EntityReference, Guid, PropertyType, PropertyValue};
use voxel_math::{Quat, Transform, Vec3};

/// A boolean value.
pub fn boolean(value: bool) -> PropertyValue {
    PropertyValue {
        kind: PropertyType::Bool,
        boolean: value,
        ..PropertyValue::default()
    }
}

/// An integer value.
pub fn integer(value: i64) -> PropertyValue {
    PropertyValue {
        kind: PropertyType::Int,
        integer: value,
        ..PropertyValue::default()
    }
}

/// A float value.
pub fn float(value: f32) -> PropertyValue {
    PropertyValue {
        kind: PropertyType::Float,
        number: value,
        ..PropertyValue::default()
    }
}

/// A text value.
pub fn text(value: impl Into<String>) -> PropertyValue {
    PropertyValue {
        kind: PropertyType::String,
        text: value.into(),
        ..PropertyValue::default()
    }
}

/// The key of one option of an enumeration.
pub fn option(key: impl Into<String>) -> PropertyValue {
    PropertyValue {
        kind: PropertyType::Enum,
        text: key.into(),
        ..PropertyValue::default()
    }
}

/// A vector value.
pub fn vec3(value: Vec3) -> PropertyValue {
    PropertyValue {
        kind: PropertyType::Vec3,
        vector: value,
        ..PropertyValue::default()
    }
}

/// A colour value.
pub fn color(value: Color) -> PropertyValue {
    PropertyValue {
        kind: PropertyType::Color,
        color: value,
        ..PropertyValue::default()
    }
}

/// A rotation value.
pub fn rotation(value: Quat) -> PropertyValue {
    PropertyValue {
        kind: PropertyType::Rotation,
        rotation: value,
        ..PropertyValue::default()
    }
}

/// A transform value.
pub fn transform(value: Transform) -> PropertyValue {
    PropertyValue {
        kind: PropertyType::Transform,
        transform: value,
        ..PropertyValue::default()
    }
}

/// An asset reference value.
pub fn asset(value: AssetReference) -> PropertyValue {
    PropertyValue {
        kind: PropertyType::AssetRef,
        asset: value,
        ..PropertyValue::default()
    }
}

/// An entity reference value.
pub fn entity(value: EntityReference) -> PropertyValue {
    PropertyValue {
        kind: PropertyType::EntityRef,
        entity: value,
        ..PropertyValue::default()
    }
}

/// A reference to a component of the entity `owner` names.
pub fn component(owner: EntityReference, component: Guid) -> PropertyValue {
    PropertyValue {
        kind: PropertyType::ComponentRef,
        entity: owner,
        component,
        ..PropertyValue::default()
    }
}

/// A list of values.
pub fn array(items: Vec<PropertyValue>) -> PropertyValue {
    PropertyValue {
        kind: PropertyType::Array,
        items,
        ..PropertyValue::default()
    }
}
