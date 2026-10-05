//! The boxes of authored nodes in their own space, from the sizes the
//! component adapters report.

use voxel_assets::AssetLibrary;
use voxel_authoring::document::NodeKind;
use voxel_authoring::document::nodes::{node_global_transform, node_order, subtree_nodes};
use voxel_authoring::registry::Registry;
use voxel_document::{AssetReference, EntityDocument, EntityRecord, Guid};
use voxel_math::{Aabb, Transform, Vec3};

use crate::adapters::adapter_for;

/// Half the edge of the box that stands for a node with no size.
const MARKER_HALF_EXTENT: f32 = 0.1;

/// How deeply prefabs are followed when measuring.
const MAX_PREFAB_DEPTH: usize = 8;

/// The box that stands for a node with no size.
pub const fn marker_bounds() -> Aabb {
    Aabb::new(
        Vec3::new(
            -MARKER_HALF_EXTENT,
            -MARKER_HALF_EXTENT,
            -MARKER_HALF_EXTENT,
        ),
        Vec3::new(MARKER_HALF_EXTENT, MARKER_HALF_EXTENT, MARKER_HALF_EXTENT),
    )
}

/// The box around a box moved by a transform.
pub fn transformed_bounds(transform: &Transform, local: &Aabb) -> Aabb {
    let corner = |index: u32| {
        transform.transform_point(Vec3::new(
            if index & 1 != 0 {
                local.max.x
            } else {
                local.min.x
            },
            if index & 2 != 0 {
                local.max.y
            } else {
                local.min.y
            },
            if index & 4 != 0 {
                local.max.z
            } else {
                local.min.z
            },
        ))
    };
    let first = corner(0);
    (1..8).fold(Aabb::new(first, first), |result, index| {
        let point = corner(index);
        result.merge(&Aabb::new(point, point))
    })
}

/// The box of an entity record: the union of what its components report, or
/// the marker.
pub fn entity_local_bounds(
    registry: &Registry,
    assets: &mut AssetLibrary,
    entity: &EntityRecord,
) -> Aabb {
    let mut result: Option<Aabb> = None;
    for component in &entity.components {
        let Some(adapter) = adapter_for(registry, &component.kind) else {
            continue;
        };
        if let Some(bounds) = adapter.local_bounds(assets, component) {
            result = Some(result.map_or(bounds, |value| value.merge(&bounds)));
        }
    }
    result.unwrap_or_else(marker_bounds)
}

/// The box of a prefab: its nodes at their places in its own space.
fn prefab_bounds(
    registry: &Registry,
    assets: &mut AssetLibrary,
    reference: &AssetReference,
    depth: usize,
) -> Aabb {
    if depth > MAX_PREFAB_DEPTH {
        return marker_bounds();
    }
    let Ok(asset) = assets.prefab_of(reference) else {
        return marker_bounds();
    };
    let mut result: Option<Aabb> = None;
    for node in node_order(&asset.content) {
        let global = node_global_transform(&asset.content, node.id);
        let local = match node.kind {
            NodeKind::Entity => asset
                .content
                .find_entity(node.id)
                .map_or_else(marker_bounds, |entity| {
                    entity_local_bounds(registry, assets, entity)
                }),
            NodeKind::Instance => asset
                .content
                .find_instance(node.id)
                .map_or_else(marker_bounds, |instance| {
                    prefab_bounds(registry, assets, &instance.prefab, depth + 1)
                }),
        };
        let world = transformed_bounds(&global, &local);
        result = Some(result.map_or(world, |value| value.merge(&world)));
    }
    result.unwrap_or_else(marker_bounds)
}

/// The box of a node in its own space.
pub fn node_local_bounds(
    registry: &Registry,
    assets: &mut AssetLibrary,
    document: &EntityDocument,
    node: Guid,
) -> Aabb {
    if let Some(entity) = document.find_entity(node) {
        return entity_local_bounds(registry, assets, entity);
    }
    if let Some(instance) = document.find_instance(node) {
        return prefab_bounds(registry, assets, &instance.prefab, 0);
    }
    marker_bounds()
}

/// The box of a node and its descendants in the node's own space.
pub fn node_subtree_local_bounds(
    registry: &Registry,
    assets: &mut AssetLibrary,
    document: &EntityDocument,
    node: Guid,
) -> Aabb {
    if !document.has_node(node) {
        return marker_bounds();
    }
    let mut result = node_local_bounds(registry, assets, document, node);
    let to_local = node_global_transform(document, node).inverse_orthonormal();
    for member in subtree_nodes(document, node) {
        if member.id == node {
            continue;
        }
        let relative = to_local * node_global_transform(document, member.id);
        let local = node_local_bounds(registry, assets, document, member.id);
        result = result.merge(&transformed_bounds(&relative, &local));
    }
    result
}

/// The centre of a node's subtree in document space.
pub fn node_pivot(
    registry: &Registry,
    assets: &mut AssetLibrary,
    document: &EntityDocument,
    node: Guid,
) -> Vec3 {
    if !document.has_node(node) {
        return Vec3::ZERO;
    }
    node_global_transform(document, node)
        .transform_point(node_subtree_local_bounds(registry, assets, document, node).center())
}

/// The box of a node in document space, when the node exists.
pub fn node_bounds(
    registry: &Registry,
    assets: &mut AssetLibrary,
    document: &EntityDocument,
    node: Guid,
) -> Option<Aabb> {
    if !document.has_node(node) {
        return None;
    }
    Some(transformed_bounds(
        &node_global_transform(document, node),
        &node_local_bounds(registry, assets, document, node),
    ))
}

/// The box around every node of a document in document space.
pub fn document_bounds(
    registry: &Registry,
    assets: &mut AssetLibrary,
    document: &EntityDocument,
) -> Option<Aabb> {
    let mut result: Option<Aabb> = None;
    for node in node_order(document) {
        if let Some(bounds) = node_bounds(registry, assets, document, node.id) {
            result = Some(result.map_or(bounds, |value| value.merge(&bounds)));
        }
    }
    result
}
