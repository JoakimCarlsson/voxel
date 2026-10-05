//! Interface controls realized from components.

use voxel_authoring::document::components::set_property;
use voxel_document::EntityDocument;
use voxel_stage::{Stage, default_config, realize_document};
use voxel_ui::geometry::{Rect, Vec2};

use crate::fixtures::{Fixture, entity, float, text};

#[test]
fn controls_follow_the_entity_hierarchy_and_draw() {
    let mut fixture = Fixture::new();
    let mut panel_component = fixture.component("voxel.ui_panel");
    for key in ["offset_right", "offset_bottom"] {
        set_property(&mut panel_component, key, float(100.0));
    }
    let panel = entity("Panel", vec![panel_component]);
    let mut label_component = fixture.component("voxel.ui_label");
    set_property(
        &mut label_component,
        "text",
        text(voxel_document::PropertyType::String, "Hello"),
    );
    let mut label = entity("Label", vec![label_component]);
    label.parent = panel.id;
    let (panel_id, label_id) = (panel.id, label.id);
    let document = EntityDocument {
        entities: vec![panel, label],
        instances: Vec::new(),
    };
    let mut stage = Stage::new();
    let realized = realize_document(
        &mut stage,
        &mut fixture.context(),
        &document,
        &default_config(),
    )
    .expect("realizes");
    let panel_entity = realized.entity_for(panel_id).expect("panel");
    let label_entity = realized.entity_for(label_id).expect("label");
    let panel_node = stage.find_ui_node(panel_entity).expect("panel node");
    let label_node = stage.find_ui_node(label_entity).expect("label node");

    let root = stage.ui().root();
    let parent_of = |stage: &Stage, node| {
        stage
            .ui()
            .world()
            .control(node)
            .and_then(|value| value.parent)
    };
    assert_eq!(parent_of(&stage, label_node), Some(root));
    stage.resolve_ui_hierarchy();
    assert_eq!(parent_of(&stage, label_node), Some(panel_node));
    assert_eq!(parent_of(&stage, panel_node), Some(root));

    stage.ui_mut().set_interactive(false);
    stage
        .ui_mut()
        .set_viewport_rect(Rect::new(Vec2::new(0.0, 0.0), Vec2::new(320.0, 240.0)));
    stage.ui_mut().enable_drawing(None);
    stage.ui_mut().draw();
    let list = stage.ui().draw_list().expect("drawing is enabled");
    assert!(list.with_data(|vertices, _, _| !vertices.is_empty()));

    stage.destroy_entity(panel_entity).expect("destroys");
    assert!(stage.ui().world().control(label_node).is_none());
}
