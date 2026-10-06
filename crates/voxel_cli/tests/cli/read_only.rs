//! Commands that read a project, a scene, the component registry and assets.

use voxel_cli::output::{ExitCode, Shape};
use voxel_document::Guid;

use crate::common::{
    TempDirectory, TempProject, address_of, at, contains, count_at, find_row, flag_at, number_at,
    run_in, some, text_at,
};

/// Describes the project and fails outside one.
#[test]
fn project_info() {
    let project = TempProject::standard();
    let info = project.run(&["project", "info"]);
    assert!(info.result.ok());
    assert_eq!(text_at(&info.result.value, "name"), "Sample");
    assert_eq!(
        text_at(&info.result.value, "startup_scene"),
        "scenes/main.scene"
    );
    assert!(number_at(&info.result.value, "component_types") > 0);

    let bare = TempDirectory::new("bare");
    let nowhere = run_in(&["project", "info"], bare.path(), false);
    assert!(!nowhere.result.ok());
    assert_eq!(nowhere.result.code(), ExitCode::NoProject);
    assert_eq!(nowhere.result.error_key(), "no_project");
}

/// Shows scene trees, entities and documents and rejects bad addresses.
#[test]
fn scene_reads() {
    let project = TempProject::standard();
    let as_tree = project.run(&["scene", "tree", "scenes/main.scene"]);
    assert!(as_tree.result.ok());
    assert_eq!(as_tree.result.shape, Shape::Tree);
    assert_eq!(as_tree.result.value.items().len(), 1);
    let root = &as_tree.result.value.items()[0];
    assert_eq!(text_at(root, "label"), "Root");
    assert_eq!(count_at(root, "children"), 2);
    assert!(contains(&text_at(root, "address"), "scenes/main.scene#"));

    let light_address = address_of(project.sample().light);
    let shown = project.run(&["scene", "show", &light_address]);
    assert!(shown.result.ok());
    assert_eq!(text_at(&shown.result.value, "name"), "Key light");
    assert_eq!(count_at(&shown.result.value, "components"), 1);
    let components = at(&shown.result.value, "components");
    if components.items().len() == 1 {
        assert_eq!(text_at(&components.items()[0], "type"), "voxel.point_light");
    }

    let document = project.run(&["scene", "show", "scenes/main.scene"]);
    assert!(document.result.ok());
    assert_eq!(number_at(&document.result.value, "entities"), 3);
    assert_eq!(text_at(&document.result.value, "kind"), "scene");

    let missing = project.run(&["scene", "tree", "scenes/nothing.scene"]);
    assert!(!missing.result.ok());
    assert_eq!(missing.result.error_key(), "no_such_document");

    let not_a_document = project.run(&["scene", "tree", "project.voxel"]);
    assert!(!not_a_document.result.ok());
    assert_eq!(not_a_document.result.error_key(), "not_a_document");

    let bad = project.run(&["scene", "show", "scenes/main.scene#nonsense"]);
    assert!(!bad.result.ok());
    assert_eq!(bad.result.error_key(), "bad_address");

    let unknown_node = project.run(&["scene", "show", &address_of(Guid::generate())]);
    assert!(!unknown_node.result.ok());
    assert_eq!(unknown_node.result.error_key(), "unknown_entity");

    let validated = project.run(&["scene", "validate", "scenes/main.scene"]);
    assert!(validated.result.ok());
    assert!(validated.result.value.items().is_empty());
}

/// Lists component types with their properties and the components of an
/// entity.
#[test]
fn registry_reads() {
    let project = TempProject::standard();
    let types = project.run(&["component", "types"]);
    assert!(types.result.ok());
    assert_eq!(types.result.shape, Shape::Rows);
    let light = some(
        find_row(&types.result.value, "key", "voxel.point_light"),
        "the point light type",
    );
    assert_eq!(text_at(light, "source"), "engine");
    let properties = at(light, "properties");
    assert!(!properties.items().is_empty());
    let mut has_range = false;
    for property in properties.items() {
        if text_at(property, "key") == "range" {
            has_range = true;
            assert_eq!(text_at(property, "type"), "float");
            assert!(property.find("maximum").is_some());
        }
    }
    assert!(has_range);

    let filtered = project.run(&["component", "types", "--source", "game"]);
    assert!(filtered.result.ok());
    assert!(filtered.result.value.items().is_empty());

    let light_address = address_of(project.sample().light);
    let listed = project.run(&["component", "list", &light_address]);
    assert!(listed.result.ok());
    assert_eq!(listed.result.value.items().len(), 1);
}

/// Lists, finds and shows assets by path and by identity.
#[test]
fn asset_reads() {
    let project = TempProject::standard();
    let listed = project.run(&["asset", "list"]);
    assert!(listed.result.ok());
    assert!(find_row(&listed.result.value, "path", "scenes/main.scene").is_some());

    let found = project.run(&["asset", "find", "main"]);
    assert!(found.result.ok());
    assert_eq!(found.result.value.items().len(), 1);

    let nothing = project.run(&["asset", "find", "zzz"]);
    assert!(nothing.result.ok());
    assert!(nothing.result.value.items().is_empty());

    let shown = project.run(&["asset", "show", "scenes/main.scene"]);
    assert!(shown.result.ok());
    assert!(flag_at(&shown.result.value, "has_meta"));
    assert_eq!(text_at(&shown.result.value, "kind"), "scene");

    let identity = text_at(&shown.result.value, "asset");
    let by_guid = project.run(&["asset", "show", &identity]);
    assert!(by_guid.result.ok());
    assert_eq!(text_at(&by_guid.result.value, "path"), "scenes/main.scene");

    let unknown = project.run(&["asset", "show", "nope.vox"]);
    assert!(!unknown.result.ok());
    assert_eq!(unknown.result.error_key(), "unknown_asset");
}

/// Validates a project and runs the doctor checks.
#[test]
fn project_validate() {
    let project = TempProject::standard();
    let validated = project.run(&["validate"]);
    assert!(validated.result.ok());

    let doctored = project.run(&["doctor"]);
    assert!(find_row(&doctored.result.value, "check", "project").is_some());
    let identities = some(
        find_row(&doctored.result.value, "check", "asset identities"),
        "the asset identities check",
    );
    assert_eq!(text_at(identities, "state"), "ok");
}
