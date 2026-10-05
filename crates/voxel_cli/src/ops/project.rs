//! The `project`, `scene new`, `ui new` and `behavior` commands: creating and
//! describing a project and scaffolding what goes in it.

use std::path::{Path, PathBuf};

use voxel_project::{
    BehaviorRequest, DocumentKind, add_behavior, create_document, create_project, load_project,
    project_binary, recipes as behavior_recipes, type_key,
};

use crate::command::paths::{generic, lexically_normal};
use crate::command::{
    ArgumentType, CommandSpec, Context, Invocation, dry_run, is_project, optional_argument,
    required, value_option,
};
use crate::output::{ExitCode, OpResult, Value, failed, failed_at, fields, rows};

/// The commands of this module in no particular order.
pub fn commands() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new(
            "project",
            "init",
            "Create a project with its CMake project and startup scene",
            project_init,
        )
        .mutating()
        .without_project()
        .with_arguments(vec![optional_argument(
            "directory",
            ArgumentType::Path,
            "Where to create it",
        )]),
        CommandSpec::new(
            "project",
            "info",
            "Report settings, asset root, startup scene and game executable",
            project_info,
        ),
        CommandSpec::new("scene", "new", "Create an empty scene", scene_new)
            .mutating()
            .with_arguments(vec![required(
                "path",
                ArgumentType::Path,
                "Where to create it",
            )]),
        CommandSpec::new("ui", "new", "Create an empty interface document", ui_new)
            .mutating()
            .with_arguments(vec![required(
                "path",
                ArgumentType::Path,
                "Where to create it",
            )]),
        CommandSpec::new(
            "behavior",
            "new",
            "Scaffold a C++ behaviour and list it in CMakeLists.txt",
            behavior_new,
        )
        .mutating()
        .with_arguments(vec![required(
            "name",
            ArgumentType::String,
            "The behaviour's name",
        )])
        .with_options(vec![
            value_option("key", ArgumentType::String, "Its component type key"),
            value_option(
                "with",
                ArgumentType::String,
                "Recipes to scaffold, comma separated",
            ),
            value_option("directory", ArgumentType::Path, "Where to write the source"),
        ]),
        CommandSpec::new(
            "behavior",
            "recipes",
            "The engine capabilities a new behaviour can start from",
            behavior_recipe_list,
        )
        .without_project(),
    ]
}

/// The engine source directory this build was made from.
pub fn engine_directory() -> PathBuf {
    lexically_normal(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("cpp")
            .join("engine"),
    )
}

/// Reports settings, asset root, startup scene and game executable.
fn project_info(context: &mut Context, _call: &Invocation) -> OpResult {
    let settings = context.settings().clone();
    let mut out = Value::object();
    out.set("name", settings.name.as_str());
    out.set("root", generic(context.root()));
    out.set("asset_root", generic(&context.asset_root()));
    out.set("startup_scene", settings.startup_scene.as_str());
    out.set("game_executable", settings.game_executable.as_str());
    out.set("game_arguments", settings.game_arguments.as_str());
    let binary = project_binary(context.root(), &settings);
    out.set(
        "game_built",
        !binary.as_os_str().is_empty() && binary.exists(),
    );
    out.set("schema", context.schema_message());
    out.set("schema_stale", context.schema_stale());
    out.set(
        "component_types",
        Value::count(context.registry().types().len()),
    );
    fields(out)
}

/// Creates a project with its CMake project and startup scene.
fn project_init(context: &mut Context, call: &Invocation) -> OpResult {
    let wanted = call.argument(0);
    let root = if wanted.is_empty() {
        context.working_directory().to_path_buf()
    } else {
        lexically_normal(&context.working_directory().join(wanted))
    };
    if is_project(&root) {
        return failed_at(
            ExitCode::Usage,
            "already_a_project",
            format!("{} already has a project.voxel", generic(&root)),
            generic(&root),
            "",
        );
    }
    let mut out = Value::object();
    out.set("root", generic(&root));
    if context.options().dry_run {
        return dry_run(out, "New Project");
    }
    let made = create_project(&root, &engine_directory());
    if !made.ok {
        return failed_at(
            ExitCode::Operation,
            "create_failed",
            made.message,
            generic(&root),
            "",
        );
    }
    let settings = load_project(&root);
    out.set("name", settings.name.as_str());
    out.set("startup_scene", settings.startup_scene.as_str());
    out.set("game_executable", settings.game_executable.as_str());
    out.set("command", "New Project");
    fields(out)
}

/// Creates a new document asset at the path in the first argument.
fn new_document(
    context: &mut Context,
    call: &Invocation,
    kind: DocumentKind,
    command: &str,
) -> OpResult {
    let relative = call.argument(0);
    let path = context.absolute(Path::new(relative));
    if path.exists() {
        return failed_at(
            ExitCode::Usage,
            "already_exists",
            format!("{relative} already exists"),
            relative,
            "",
        );
    }
    let mut out = Value::object();
    out.set("path", relative);
    if context.options().dry_run {
        return dry_run(out, command);
    }
    let made = create_document(&path, kind);
    if !made.ok {
        return failed_at(
            ExitCode::Operation,
            "create_failed",
            made.message,
            relative,
            "",
        );
    }
    context.assets().scan();
    let identity = context.assets().id_for(relative);
    out.set("asset", identity.to_text());
    out.set("command", command);
    fields(out)
}

/// Creates an empty scene.
fn scene_new(context: &mut Context, call: &Invocation) -> OpResult {
    new_document(context, call, DocumentKind::Scene, "New Scene")
}

/// Creates an empty interface document.
fn ui_new(context: &mut Context, call: &Invocation) -> OpResult {
    new_document(context, call, DocumentKind::Ui, "New Interface")
}

/// Lists the engine capabilities a new behaviour can start from.
fn behavior_recipe_list(_context: &mut Context, _call: &Invocation) -> OpResult {
    let mut out = Value::array();
    for recipe in behavior_recipes(&engine_directory()) {
        let mut row = Value::object();
        row.set("recipe", recipe.key);
        row.set("summary", recipe.summary);
        out.push(row);
    }
    rows(out)
}

/// Scaffolds a C++ behaviour and lists it in `CMakeLists.txt`.
fn behavior_new(context: &mut Context, call: &Invocation) -> OpResult {
    let engine = engine_directory();
    let mut request = BehaviorRequest {
        name: call.argument(0).to_owned(),
        type_key: call.option_or("key", ""),
        ..BehaviorRequest::default()
    };
    for one in call.option_or("with", "").split(',') {
        if one.is_empty() {
            continue;
        }
        let known = behavior_recipes(&engine);
        if !known.iter().any(|recipe| recipe.key == one) {
            let named = known
                .iter()
                .map(|recipe| recipe.key.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            return failed_at(
                ExitCode::Usage,
                "unknown_recipe",
                format!("No behaviour recipe is named {one}; voxel behavior recipes lists {named}"),
                "",
                one,
            );
        }
        request.recipes.push(one.to_owned());
    }
    request.directory = call.option_or("directory", "");
    if request.name.is_empty() {
        return failed(
            ExitCode::Usage,
            "missing_argument",
            "behavior new needs a name",
        );
    }
    let mut out = Value::object();
    out.set("name", request.name.as_str());
    out.set(
        "type",
        if request.type_key.is_empty() {
            type_key(&request.name)
        } else {
            request.type_key.clone()
        },
    );
    if context.options().dry_run {
        return dry_run(out, "New Behaviour");
    }
    let made = add_behavior(context.root(), &engine, &request);
    if !made.ok {
        return failed(ExitCode::Operation, "create_failed", made.message);
    }
    out.set("source", generic(&made.source));
    out.set("command", "New Behaviour");
    fields(out)
}
