//! Realizing documents: entities, components, prefabs and failures.

use voxel_document::components::set_property;
use voxel_document::{
    ComponentRecord, ComponentSchema, ComponentSource, EntityAsset, EntityDocument,
    EntityReference, Guid, PrefabInstanceRecord, PropertyOverride, PropertySchema, PropertyType,
    PropertyValue,
};
use voxel_math::Vec3;
use voxel_render::frame::LightKind;
use voxel_scene::BodyKind;
use voxel_stage::{Stage, default_config, destroy_realization, realize_document, sync_node};

use crate::fixtures::{Fixture, entity, float};

/// A document with a crate that has a body and a flame child.
fn crate_document(fixture: &Fixture) -> EntityDocument {
    let crate_record = entity(
        "Crate",
        vec![fixture.model_component(), fixture.body_component("dynamic")],
    );
    let mut flame = entity("Flame", vec![fixture.component("voxel.point_light")]);
    flame.parent = crate_record.id;
    flame.transform.origin = Vec3::new(0.0, 1.0, 0.0);
    EntityDocument {
        entities: vec![crate_record, flame],
        instances: Vec::new(),
    }
}

#[test]
fn realizes_entities_components_and_isolated_grids() {
    let mut fixture = Fixture::new();
    let mut stage = Stage::new();
    let document = crate_document(&fixture);
    let mut config = default_config();
    config.name = "Level".to_owned();

    let first = realize_document(&mut stage, &mut fixture.context(), &document, &config)
        .expect("document realizes");
    assert!(first.root.is_valid());
    assert_eq!(first.entities.len(), 2);
    assert_eq!(stage.entities().len(), 3);

    let crate_entity = first.entity_for(document.entities[0].id).expect("crate");
    let flame = first.entity_for(document.entities[1].id).expect("flame");
    assert_eq!(stage.entity(flame).expect("flame").parent, crate_entity);
    let body = stage.find_voxel_body(crate_entity).expect("body");
    let grid = stage.find_voxel_grid(crate_entity).expect("grid");
    assert_eq!(stage.voxel_body_grid(body), Some(grid));
    assert_eq!(stage.voxel_grids().len(), 1);
    assert_eq!(stage.voxel_body_kind(body), Some(BodyKind::Dynamic));
    assert!(stage.find_light(LightKind::Point, flame).is_some());

    let second = realize_document(&mut stage, &mut fixture.context(), &document, &config)
        .expect("document realizes again");
    let other = second.entity_for(document.entities[0].id).expect("crate");
    assert_ne!(other, crate_entity);
    let other_grid = stage.find_voxel_grid(other).expect("grid");
    let mut cleared = stage.voxel_grid(grid).expect("grid").cells().to_vec();
    assert!(cleared.iter().any(|cell| *cell != 0));
    cleared.fill(0);
    stage
        .voxel_grid_mut(grid)
        .expect("grid")
        .set_cells(&cleared)
        .expect("cells");
    assert!(
        stage
            .voxel_grid(grid)
            .expect("grid")
            .cells()
            .iter()
            .all(|cell| *cell == 0)
    );
    assert!(
        stage
            .voxel_grid(other_grid)
            .expect("grid")
            .cells()
            .iter()
            .any(|cell| *cell != 0)
    );

    destroy_realization(&mut stage, &second);
    assert_eq!(stage.entities().len(), 3);
    assert_eq!(stage.voxel_grids().len(), 1);
}

#[test]
fn a_failed_realization_leaves_the_stage_unchanged() {
    let mut fixture = Fixture::new();
    let mut stage = Stage::new();
    let mut document = crate_document(&fixture);
    let before = stage.entities().len();
    set_property(
        &mut document.entities[0].components[0],
        "asset",
        voxel_document::components::asset_value(&voxel_document::AssetReference {
            asset: Guid::generate(),
            last_known_path: "missing".to_owned(),
        }),
    );
    let failure = realize_document(
        &mut stage,
        &mut fixture.context(),
        &document,
        &default_config(),
    );
    assert!(failure.is_err());
    assert_eq!(stage.entities().len(), before);
    assert!(stage.voxel_grids().is_empty());
}

#[test]
fn bodies_attach_and_detach_keeping_voxels() {
    let mut fixture = Fixture::new();
    let mut stage = Stage::new();
    let document = EntityDocument {
        entities: vec![entity("Model", vec![fixture.model_component()])],
        instances: Vec::new(),
    };
    let realized = realize_document(
        &mut stage,
        &mut fixture.context(),
        &document,
        &default_config(),
    )
    .expect("realizes");
    let model = realized.entity_for(document.entities[0].id).expect("model");
    assert!(stage.find_voxel_grid(model).is_some());
    assert!(stage.find_voxel_body(model).is_none());

    let grid = stage.find_voxel_grid(model).expect("grid");
    stage
        .voxel_grid_mut(grid)
        .expect("grid")
        .set(voxel_grid::Coord { x: 1, y: 1, z: 1 }, 7)
        .expect("set");
    stage
        .attach_voxel_body(model, BodyKind::Static, -1, false)
        .expect("attach");
    let body = stage.find_voxel_body(model).expect("body");
    let body_grid = stage.voxel_body_grid(body).expect("grid");
    assert_eq!(
        stage
            .voxel_grid(body_grid)
            .expect("grid")
            .get(voxel_grid::Coord { x: 1, y: 1, z: 1 }),
        Ok(7)
    );
    stage.detach_voxel_body(model).expect("detach");
    assert!(stage.find_voxel_body(model).is_none());
    let grid = stage.find_voxel_grid(model).expect("grid");
    assert_eq!(
        stage
            .voxel_grid(grid)
            .expect("grid")
            .get(voxel_grid::Coord { x: 1, y: 1, z: 1 }),
        Ok(7)
    );
}

/// Registers a game type with an open speed and a panel reference.
fn register_door(fixture: &mut Fixture) {
    fixture.registry.add(ComponentSchema {
        key: "game.door".to_owned(),
        label: "Door".to_owned(),
        source: ComponentSource::Game,
        properties: vec![
            PropertySchema {
                key: "open_speed".to_owned(),
                label: "Open speed".to_owned(),
                kind: PropertyType::Float,
                default_value: float(1.5),
                ..PropertySchema::default()
            },
            PropertySchema {
                key: "panel".to_owned(),
                label: "Panel".to_owned(),
                kind: PropertyType::EntityRef,
                default_value: PropertyValue::of_kind(PropertyType::EntityRef),
                ..PropertySchema::default()
            },
        ],
        ..ComponentSchema::default()
    });
}

#[test]
fn prefab_instances_realize_under_their_own_paths() {
    let mut fixture = Fixture::new();
    register_door(&mut fixture);
    let panel = entity("Panel", vec![fixture.model_component()]);
    let mut opener = fixture.component("game.door");
    set_property(&mut opener, "open_speed", float(1.5));
    set_property(
        &mut opener,
        "panel",
        PropertyValue {
            kind: PropertyType::EntityRef,
            entity: EntityReference {
                instances: Vec::new(),
                entity: panel.id,
            },
            ..PropertyValue::default()
        },
    );
    let behaviour_id = opener.id;
    let mut door = entity("Door", vec![fixture.model_component(), opener]);
    let (door_id, panel_id) = (door.id, panel.id);
    let mut panel = panel;
    panel.parent = door.id;
    panel.transform.origin = Vec3::new(0.0, 0.5, 0.0);
    door.parent = Guid::NONE;
    let prefab_asset = Guid::generate();
    fixture
        .assets
        .add_prefab(
            "prefabs/door.prefab",
            EntityAsset {
                id: prefab_asset,
                content: EntityDocument {
                    entities: vec![door, panel],
                    instances: Vec::new(),
                },
            },
        )
        .expect("prefab added");
    fixture
        .assets
        .index_mut()
        .add(prefab_asset, "prefabs/door.prefab".to_owned());
    let reference = voxel_document::AssetReference {
        asset: prefab_asset,
        last_known_path: "prefabs/door.prefab".to_owned(),
    };

    let first = PrefabInstanceRecord {
        id: Guid::generate(),
        name: "Door A".to_owned(),
        prefab: reference.clone(),
        ..PrefabInstanceRecord::default()
    };
    let mut second = PrefabInstanceRecord {
        id: Guid::generate(),
        name: "Door B".to_owned(),
        prefab: reference.clone(),
        ..PrefabInstanceRecord::default()
    };
    second.transform.origin = Vec3::new(4.0, 0.0, 0.0);
    second.overrides.push(PropertyOverride {
        entity: door_id,
        component: behaviour_id,
        property: "open_speed".to_owned(),
        value: float(0.8),
    });
    let level = EntityDocument {
        entities: Vec::new(),
        instances: vec![first.clone(), second.clone()],
    };
    let mut config = default_config();
    config.create_root = false;

    let mut stage = Stage::new();
    let realization =
        realize_document(&mut stage, &mut fixture.context(), &level, &config).expect("realizes");
    let first_door = realization
        .realized_entity(&[first.id], door_id)
        .expect("door a");
    let second_door = realization
        .realized_entity(&[second.id], door_id)
        .expect("door b");
    assert_ne!(first_door, second_door);
    assert_ne!(
        realization.realized_entity(&[first.id], panel_id),
        realization.realized_entity(&[second.id], panel_id)
    );

    assert_eq!(realization.behaviors.len(), 2);
    for behaviour in &realization.behaviors {
        let reference = match &behaviour
            .record
            .properties
            .iter()
            .find(|entry| entry.key == "panel")
        {
            Some(entry) => entry.value.entity.clone(),
            None => panic!("panel property"),
        };
        let target = realization
            .resolve_entity_reference(&behaviour.instances, &reference)
            .expect("panel resolves");
        assert_eq!(
            stage.entity(target).expect("panel").parent,
            behaviour.handle
        );
        let speed = behaviour
            .record
            .properties
            .iter()
            .find(|entry| entry.key == "open_speed")
            .map(|entry| entry.value.number)
            .expect("speed");
        let expected = if behaviour.handle == first_door {
            1.5
        } else {
            0.8
        };
        assert!((speed - expected).abs() < 1e-6);
    }
    let origin = stage.entity_global_transform(second_door).origin;
    assert!((origin.x - 4.0).abs() < 1e-6);

    let missing = EntityDocument {
        entities: Vec::new(),
        instances: vec![PrefabInstanceRecord {
            id: Guid::generate(),
            name: "Gone".to_owned(),
            prefab: voxel_document::AssetReference {
                asset: Guid::generate(),
                last_known_path: "prefabs/gone.prefab".to_owned(),
            },
            ..PrefabInstanceRecord::default()
        }],
    };
    let before = stage.entities().len();
    assert!(realize_document(&mut stage, &mut fixture.context(), &missing, &config).is_err());
    assert_eq!(stage.entities().len(), before);
}

#[test]
fn sync_node_reapplies_values_without_rebuilding() {
    let mut fixture = Fixture::new();
    let mut stage = Stage::new();
    let mut document = EntityDocument {
        entities: vec![entity("Lamp", vec![fixture.component("voxel.point_light")])],
        instances: Vec::new(),
    };
    let realized = realize_document(
        &mut stage,
        &mut fixture.context(),
        &document,
        &default_config(),
    )
    .expect("realizes");
    let id = document.entities[0].id;
    let lamp = realized.entity_for(id).expect("lamp");
    let light = stage.find_light(LightKind::Point, lamp).expect("light");

    document.entities[0].name = "Torch".to_owned();
    document.entities[0].transform.origin = Vec3::new(1.0, 2.0, 3.0);
    document.entities[0].active = false;
    set_property(
        &mut document.entities[0].components[0],
        "energy",
        float(7.0),
    );
    sync_node(&mut stage, &mut fixture.context(), &realized, &document, id).expect("syncs");

    assert_eq!(stage.find_light(LightKind::Point, lamp), Some(light));
    assert_eq!(stage.entity(lamp).expect("lamp").name, "Torch");
    assert!(!stage.entity(lamp).expect("lamp").active);
    assert!(
        (stage
            .light(LightKind::Point, light)
            .expect("light")
            .energy()
            - 7.0)
            .abs()
            < 1e-6
    );
    assert!((stage.entity_global_transform(lamp).origin.y - 2.0).abs() < 1e-6);
    stage.resolve_transforms();
    assert!(
        (stage
            .light(LightKind::Point, light)
            .expect("light")
            .transform
            .origin
            .z
            - 3.0)
            .abs()
            < 1e-6
    );
}

#[test]
fn unavailable_types_become_diagnostics_and_disabled_ones_are_skipped() {
    let mut fixture = Fixture::new();
    let unknown = ComponentRecord {
        id: Guid::generate(),
        kind: "game.unknown".to_owned(),
        ..ComponentRecord::default()
    };
    let mut disabled = fixture.component("voxel.point_light");
    disabled.enabled = false;
    let document = EntityDocument {
        entities: vec![entity("Thing", vec![unknown, disabled])],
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
    assert_eq!(realized.diagnostics.len(), 1);
    let thing = realized.entity_for(document.entities[0].id).expect("thing");
    assert!(stage.find_light(LightKind::Point, thing).is_none());
}

/// The authored side anchor reaches the voxel body, and a body component
/// saved without the property is not held at its sides.
#[test]
fn the_authored_side_anchor_reaches_the_body() {
    let mut fixture = Fixture::new();
    let mut stage = Stage::new();
    let mut held = fixture.body_component("static");
    set_property(
        &mut held,
        "anchor_sides",
        PropertyValue {
            kind: PropertyType::Bool,
            boolean: true,
            ..PropertyValue::default()
        },
    );
    let mut plain = fixture.body_component("static");
    plain.properties.retain(|entry| entry.key != "anchor_sides");
    let document = EntityDocument {
        entities: vec![
            entity("Held", vec![fixture.model_component(), held]),
            entity("Plain", vec![fixture.model_component(), plain]),
        ],
        instances: Vec::new(),
    };
    let realized = realize_document(
        &mut stage,
        &mut fixture.context(),
        &document,
        &default_config(),
    )
    .expect("realizes");
    let sides = |index: usize| {
        let owner = realized
            .entity_for(document.entities[index].id)
            .expect("entity");
        let body = stage.find_voxel_body(owner).expect("body");
        stage.voxel_body(body).expect("body").anchor_sides
    };
    assert!(sides(0));
    assert!(!sides(1));
}
