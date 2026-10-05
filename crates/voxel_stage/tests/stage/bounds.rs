//! Boxes of authored nodes.

use voxel_document::EntityDocument;
use voxel_math::Vec3;
use voxel_stage::bounds::{
    document_bounds, marker_bounds, node_bounds, node_pivot, node_subtree_local_bounds,
};

use crate::fixtures::{Fixture, entity};

#[test]
fn models_measure_their_extent_and_other_nodes_are_markers() {
    let fixture = Fixture::new();
    let mut fixture = fixture;
    let model = entity("Model", vec![fixture.model_component()]);
    let mut marker = entity("Marker", Vec::new());
    marker.transform.origin = Vec3::new(10.0, 0.0, 0.0);
    let mut child = entity("Child", vec![fixture.model_component()]);
    child.parent = model.id;
    child.transform.origin = Vec3::new(1.0, 0.0, 0.0);
    let (model_id, marker_id) = (model.id, marker.id);
    let document = EntityDocument {
        entities: vec![model, marker, child],
        instances: Vec::new(),
    };
    let registry = fixture.registry.clone();

    let own = node_bounds(&registry, &mut fixture.assets, &document, model_id).expect("bounds");
    assert!((own.max.x - 0.2).abs() < 1e-6 && own.min.x.abs() < 1e-6);

    let marker_box =
        node_bounds(&registry, &mut fixture.assets, &document, marker_id).expect("bounds");
    assert!((marker_box.min.x - (10.0 + marker_bounds().min.x)).abs() < 1e-6);

    let subtree = node_subtree_local_bounds(&registry, &mut fixture.assets, &document, model_id);
    assert!((subtree.max.x - 1.2).abs() < 1e-6);
    let pivot = node_pivot(&registry, &mut fixture.assets, &document, model_id);
    assert!((pivot.x - 0.6).abs() < 1e-6);

    let whole = document_bounds(&registry, &mut fixture.assets, &document).expect("bounds");
    assert!(whole.max.x > 10.0);
    assert!(
        node_bounds(
            &registry,
            &mut fixture.assets,
            &document,
            voxel_document::Guid::generate()
        )
        .is_none()
    );
}
