//! Prefabs: creating, instantiating, overriding, applying, unpacking and
//! reverting.

use voxel_cli::command::parse_address;

use crate::common::{
    TempProject, address_of, count_at, load_prefab, load_scene, number_at, property_float, some,
    text_at,
};

/// The override count of an instance in the saved scene.
fn saved_override_count(project: &TempProject, instance: &str) -> usize {
    let parsed = some(parse_address(instance), "the instance address");
    let scene = load_scene(&project.scene_path());
    some(scene.content.find_instance(parsed.entity), "the instance")
        .overrides
        .len()
}

/// The first entity of the light prefab as saved.
fn prefab_range(project: &TempProject) -> f32 {
    let source = load_prefab(&project.root().join("prefabs").join("light.prefab"));
    let component = some(
        source.content.entities[0].find_component("voxel.point_light"),
        "the prefab light component",
    );
    property_float(component, "range")
}

/// Extracts a prefab, places it, overrides it, applies it, unpacks it and
/// rejects repeats.
#[test]
fn prefab_round_trip() {
    let project = TempProject::standard();
    let light = address_of(project.sample().light);

    let made = project.run(&["prefab", "new", "prefabs/light.prefab", "--from", &light]);
    assert!(made.result.ok());
    assert_eq!(number_at(&made.result.value, "entities"), 1);
    assert!(!text_at(&made.result.value, "asset").is_empty());

    let placed = project.run(&[
        "entity",
        "create",
        "scenes/main.scene",
        "--asset",
        "prefabs/light.prefab",
        "--name",
        "Placed light",
    ]);
    assert!(placed.result.ok());
    let instance = text_at(&placed.result.value, "address");
    let parsed = some(parse_address(&instance), "the instance address");

    let source = load_prefab(&project.root().join("prefabs").join("light.prefab"));
    assert_eq!(source.content.entities.len(), 1);
    let inner = source.content.entities[0].id;
    assert!(
        source.content.entities[0]
            .find_component("voxel.point_light")
            .is_some()
    );

    let target = format!("{instance}@{}", inner.to_text());
    let overridden = project.run(&[
        "instance",
        "override",
        &target,
        "voxel.point_light.range=12",
    ]);
    assert!(overridden.result.ok());
    let scene = load_scene(&project.scene_path());
    let record = some(scene.content.find_instance(parsed.entity), "the instance");
    assert_eq!(record.overrides.len(), 1);

    let shown = project.run(&["scene", "show", &instance]);
    assert!(shown.result.ok());
    assert_eq!(text_at(&shown.result.value, "kind"), "instance");
    assert_eq!(count_at(&shown.result.value, "overrides"), 1);

    let unknown = project.run(&["instance", "override", &target, "voxel.point_light.nope=1"]);
    assert!(!unknown.result.ok());
    assert_eq!(unknown.result.error_key(), "unknown_property");

    let applied = project.run(&["prefab", "apply", &instance]);
    assert!(applied.result.ok());
    assert_eq!(prefab_range(&project), 12.0);
    assert_eq!(saved_override_count(&project, &instance), 0);

    let unpacked = project.run(&["prefab", "unpack", &instance]);
    assert!(unpacked.result.ok());
    let scene = load_scene(&project.scene_path());
    assert!(scene.content.instances.is_empty());
    assert_eq!(scene.content.entities.len(), 4);

    let again = project.run(&["prefab", "unpack", &instance]);
    assert!(!again.result.ok());
    assert_eq!(again.result.error_key(), "unknown_entity");

    let clash = project.run(&["prefab", "new", "prefabs/light.prefab"]);
    assert!(!clash.result.ok());
    assert_eq!(clash.result.error_key(), "already_exists");

    let validated = project.run(&["validate"]);
    assert!(validated.result.ok());
}

/// Reverts one override and then every override of an instance.
#[test]
fn instance_revert() {
    let project = TempProject::standard();
    let light = address_of(project.sample().light);
    assert!(
        project
            .run(&["prefab", "new", "prefabs/light.prefab", "--from", &light])
            .result
            .ok()
    );
    let placed = project.run(&[
        "entity",
        "create",
        "scenes/main.scene",
        "--asset",
        "prefabs/light.prefab",
    ]);
    assert!(placed.result.ok());
    let instance = text_at(&placed.result.value, "address");
    let source = load_prefab(&project.root().join("prefabs").join("light.prefab"));
    let target = format!("{instance}@{}", source.content.entities[0].id.to_text());

    assert!(
        project
            .run(&[
                "instance",
                "override",
                &target,
                "voxel.point_light.range=12"
            ])
            .result
            .ok()
    );
    let reverted = project.run(&["instance", "revert", &target, "voxel.point_light.range"]);
    assert!(reverted.result.ok());
    assert_eq!(saved_override_count(&project, &instance), 0);

    let nothing = project.run(&["instance", "revert", &target, "voxel.point_light.range"]);
    assert!(!nothing.result.ok());
    assert_eq!(nothing.result.error_key(), "no_such_override");

    assert!(
        project
            .run(&[
                "instance",
                "override",
                &target,
                "voxel.point_light.range=12"
            ])
            .result
            .ok()
    );
    let all = project.run(&["instance", "revert", &instance]);
    assert!(all.result.ok());
    assert_eq!(number_at(&all.result.value, "reverted"), 1);
    assert_eq!(saved_override_count(&project, &instance), 0);
}
