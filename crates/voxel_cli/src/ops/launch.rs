//! The commands that run other programs: building and publishing the project,
//! exporting its schema, opening the editor, running, rendering and testing
//! the game.

use std::path::{Path, PathBuf};

use voxel_authoring::session::{Request, ask_session, find_sessions};
use voxel_document::{executable_identity, read_game_schema, read_text_file};
use voxel_project::{
    BuildStep, build_steps, project_binary, project_schema_path, publish_project, publish_steps,
    published_files,
};

use super::describe::describe_component_type;
use super::numbers::stoull;
use super::process::{ProcessConfig, run_process, spawn_detached};
use crate::command::paths::{absolute, generic, lexically_normal};
use crate::command::{
    ArgumentType, CommandSpec, Context, Invocation, dry_run, flag_option, required, value_option,
};
use crate::output::{
    ExitCode, Failure, OpResult, Shape, Value, failed, failed_at, fields, rows, uncaught,
};

/// The commands of this module in no particular order.
pub fn commands() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new(
            "project",
            "build",
            "Run the project's build steps and stream their output",
            project_build,
        )
        .mutating()
        .streaming()
        .reporting_schema(),
        CommandSpec::new(
            "project",
            "publish",
            "Build the project and write the game and a pack of the assets it uses into a directory that runs on its own",
            project_publish,
        )
        .mutating()
        .streaming()
        .reporting_schema()
        .with_arguments(vec![required(
            "directory",
            ArgumentType::Path,
            "Where to publish",
        )])
        .with_options(vec![
            flag_option("no-build", "Publish the executable as it is built now"),
            flag_option("debug", "Publish the unoptimized debug build"),
        ]),
        CommandSpec::new(
            "schema",
            "export",
            "Run the game executable to write its component schema",
            schema_export,
        )
        .mutating()
        .streaming()
        .reporting_schema(),
        CommandSpec::new("schema", "show", "The exported game schema", schema_show)
            .reporting_schema(),
        CommandSpec::new(
            "schema",
            "diff",
            "Whether the schema matches the built executable",
            schema_diff,
        )
        .reporting_schema(),
        CommandSpec::new(
            "open",
            "",
            "Launch the editor on this project, or find the one on it",
            open_editor,
        )
        .reporting_schema(),
        CommandSpec::new(
            "run",
            "",
            "Launch the game as a separate process and stream it",
            run_game,
        )
        .streaming()
        .reporting_schema()
        .with_options(vec![
            value_option("scene", ArgumentType::Path, "The scene to start in"),
            value_option(
                "screenshot",
                ArgumentType::Path,
                "Write one rendered frame here and leave",
            ),
            value_option(
                "after",
                ArgumentType::Integer,
                "Frames to run before the screenshot",
            ),
            value_option(
                "frames",
                ArgumentType::Integer,
                "Frames to run before quitting",
            ),
        ]),
        CommandSpec::new(
            "render",
            "",
            "Render one frame offscreen, without opening a window",
            render_game,
        )
        .streaming()
        .reporting_schema()
        .with_arguments(vec![required(
            "output",
            ArgumentType::Path,
            "Where to write the PNG",
        )])
        .with_options(vec![
            value_option("scene", ArgumentType::Path, "The scene to render"),
            value_option(
                "after",
                ArgumentType::Integer,
                "Frames to simulate before the frame",
            ),
            value_option("width", ArgumentType::Integer, "Pixels across"),
            value_option("height", ArgumentType::Integer, "Pixels down"),
        ]),
        CommandSpec::new("test", "", "Run the project's tests", run_tests)
            .streaming()
            .reporting_schema()
            .with_options(vec![value_option(
                "filter",
                ArgumentType::String,
                "Only tests whose name contains this text",
            )]),
    ]
}

/// The editor executable's file name.
const EDITOR_NAME: &str = if cfg!(windows) {
    "voxel_editor.exe"
} else {
    "voxel_editor"
};

/// Finds the editor executable beside the running one or in a sibling build
/// directory; the bare name for a `PATH` lookup otherwise.
fn find_editor() -> PathBuf {
    let directory = std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(Path::to_path_buf))
        .unwrap_or_default();
    if !directory.as_os_str().is_empty() {
        let sibling = directory
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default();
        let candidates = [
            directory.join(EDITOR_NAME),
            sibling.join("debug").join(EDITOR_NAME),
            sibling.join("release").join(EDITOR_NAME),
        ];
        for candidate in candidates {
            if candidate.exists() {
                return candidate;
            }
        }
    }
    PathBuf::from(EDITOR_NAME)
}

/// Emits a chunk of child output as an event.
fn stream(context: &Context, stage: &str, chunk: &str) {
    let mut event = Value::object();
    event.set("event", stage);
    event.set("message", chunk);
    context.emit(&event);
}

/// Checks that the project's game executable exists; the failure result when it
/// is not named or not built.
fn unbuilt_game(binary: &Path) -> Option<OpResult> {
    if binary.as_os_str().is_empty() {
        return Some(failed(
            ExitCode::Operation,
            "no_game_executable",
            "This project names no game_executable",
        ));
    }
    if !binary.exists() {
        return Some(failed_at(
            ExitCode::Operation,
            "not_built",
            format!(
                "{} does not exist; run voxel project build",
                generic(binary)
            ),
            generic(binary),
            "",
        ));
    }
    None
}

/// Maps a child process exit code to a voxel exit code.
const fn code_for(exit_code: i32) -> ExitCode {
    match exit_code {
        0 => ExitCode::Success,
        130 => ExitCode::Interrupted,
        143 => ExitCode::Terminated,
        _ => ExitCode::Operation,
    }
}

/// The descriptions of build steps, in order.
fn described(steps: &[BuildStep]) -> Value {
    let mut listed = Value::array();
    for step in steps {
        listed.push(Value::text(step.description.as_str()));
    }
    listed
}

/// Runs build steps in order, streaming their output and recording an event
/// for each in the result; the failure result of the first step that fails.
fn run_build_steps(
    context: &Context,
    steps: &[BuildStep],
    result: &mut OpResult,
) -> Option<OpResult> {
    for step in steps {
        let mut started = Value::object();
        started.set("event", "step");
        started.set("message", step.description.as_str());
        context.emit(&started);
        result.events.push(started);
        let config = ProcessConfig {
            executable: PathBuf::from(&step.executable),
            arguments: step.arguments.clone(),
            working_directory: step.working_directory.clone(),
        };
        let ran = run_process(&config, &mut |chunk| stream(context, "output", chunk));
        if !ran.ok() {
            let reason = if ran.started {
                String::new()
            } else {
                format!(": {}", ran.output)
            };
            return Some(failed(
                ExitCode::Operation,
                "build_failed",
                format!("{}{reason}", step.failure_message),
            ));
        }
    }
    None
}

/// Runs the project's build steps and streams their output.
fn project_build(context: &mut Context, _call: &Invocation) -> OpResult {
    if let Some(missing) = missing_manifest(context, "build") {
        return missing;
    }
    let steps = build_steps(context.root(), context.settings());
    if context.options().dry_run {
        let mut out = Value::object();
        out.set("steps", described(&steps));
        return dry_run(out, "Build");
    }
    let mut result = OpResult::default();
    if let Some(failure) = run_build_steps(context, &steps, &mut result) {
        return failure;
    }
    let mut out = Value::object();
    out.set("root", generic(context.root()));
    out.set("steps", Value::count(steps.len()));
    out.set("command", "Build");
    result.shape = Shape::Fields;
    result.value = out;
    result
}

/// Builds the project, unless told not to, and writes the game executable and
/// a pack of the assets it uses into a directory that runs on its own.
fn project_publish(context: &mut Context, call: &Invocation) -> OpResult {
    let binary = project_binary(context.root(), context.settings());
    if binary.as_os_str().is_empty() {
        return failed(
            ExitCode::Operation,
            "no_game_executable",
            "This project names no game_executable",
        );
    }
    let debug = call.flag("debug");
    let destination = lexically_normal(&absolute(
        &context.working_directory().join(call.argument(0)),
    ));
    let steps = if call.flag("no-build") {
        Vec::new()
    } else {
        if let Some(missing) = missing_manifest(context, "publish") {
            return missing;
        }
        publish_steps(context.root(), context.settings(), debug)
    };
    if context.options().dry_run {
        let content = published_files(&context.asset_root(), context.settings());
        let mut out = Value::object();
        out.set("destination", generic(&destination));
        out.set("steps", described(&steps));
        out.set("files", Value::count(content.files.len()));
        out.set("warnings", Value::count(content.warnings.len()));
        return dry_run(out, "Publish");
    }
    let mut result = OpResult::default();
    if let Some(failure) = run_build_steps(context, &steps, &mut result) {
        return failure;
    }
    if !debug && let Some(missing) = unbuilt_game(&binary) {
        return missing;
    }
    let published = match publish_project(context.root(), context.settings(), &destination, debug) {
        Ok(published) => published,
        Err(reason) => {
            return failed_at(
                ExitCode::Operation,
                "publish_failed",
                reason,
                generic(&destination),
                "",
            );
        }
    };
    for warning in &published.warnings {
        let mut event = Value::object();
        event.set("event", "warning");
        event.set("message", warning.as_str());
        context.emit(&event);
        result.events.push(event);
    }
    let mut out = Value::object();
    out.set("destination", generic(&published.destination));
    out.set("executable", generic(&published.executable));
    out.set("files", Value::count(published.files));
    out.set("bytes", i64::try_from(published.bytes).unwrap_or(i64::MAX));
    out.set("warnings", Value::count(published.warnings.len()));
    out.set("command", "Publish");
    result.shape = Shape::Fields;
    result.value = out;
    result
}

/// Runs the game executable to write its component schema.
fn schema_export(context: &mut Context, _call: &Invocation) -> OpResult {
    let binary = project_binary(context.root(), context.settings());
    let schema = project_schema_path(context.root(), context.settings());
    if binary.as_os_str().is_empty() || schema.as_os_str().is_empty() {
        return failed(
            ExitCode::Operation,
            "no_game_executable",
            "This project names no game_executable",
        );
    }
    if !binary.exists() {
        return failed_at(
            ExitCode::Operation,
            "not_built",
            format!(
                "{} does not exist; run voxel project build",
                generic(&binary)
            ),
            generic(&binary),
            "",
        );
    }
    let mut out = Value::object();
    out.set("executable", generic(&binary));
    out.set("schema", generic(&schema));
    if context.options().dry_run {
        return dry_run(out, "Export Schema");
    }
    let schema_text = generic(&schema);
    let config = ProcessConfig {
        executable: binary,
        arguments: vec!["--voxel-export-schema".to_owned(), schema_text],
        working_directory: context.root().to_path_buf(),
    };
    let ran = run_process(&config, &mut |chunk| stream(context, "output", chunk));
    if !ran.ok() {
        return failed(
            ExitCode::Operation,
            "export_failed",
            if ran.output.is_empty() {
                "Exporting the game schema failed".to_owned()
            } else {
                ran.output
            },
        );
    }
    match read_text_file(&schema).and_then(|text| read_game_schema(&text)) {
        Ok(exported) => {
            out.set("build", exported.build_id.as_str());
            out.set("types", Value::count(exported.types.len()));
        }
        Err(reason) => {
            return failed_at(
                ExitCode::Document,
                "schema_unreadable",
                reason,
                generic(&schema),
                "",
            );
        }
    }
    out.set("command", "Export Schema");
    fields(out)
}

/// Lists the exported game schema.
fn schema_show(context: &mut Context, _call: &Invocation) -> OpResult {
    let Some(schema) = context.schema() else {
        return failed(ExitCode::Operation, "no_schema", context.schema_message());
    };
    let mut out = Value::array();
    for entry in &schema.types {
        out.push(describe_component_type(entry));
    }
    rows(out)
}

/// Reports whether the schema matches the built executable.
fn schema_diff(context: &mut Context, _call: &Invocation) -> OpResult {
    let binary = project_binary(context.root(), context.settings());
    let identity = executable_identity(&binary);
    let mut out = Value::object();
    out.set("executable", generic(&binary));
    out.set("executable_build", identity);
    out.set(
        "schema_build",
        context
            .schema()
            .map_or(String::new(), |schema| schema.build_id.clone()),
    );
    out.set(
        "fingerprint",
        context
            .schema()
            .map_or(String::new(), |schema| schema.fingerprint.clone()),
    );
    out.set("stale", context.schema_stale());
    out.set("message", context.schema_message());
    let mut result = fields(out);
    if context.schema_stale() || context.schema().is_none() {
        result.failure = Some(Failure::new(
            ExitCode::Document,
            "schema_stale",
            context.schema_message(),
        ));
    }
    result
}

/// Launches the editor on this project, or finds the one already on it.
fn open_editor(context: &mut Context, _call: &Invocation) -> OpResult {
    let sessions = find_sessions(context.root());
    let mut out = Value::object();
    out.set("project", generic(context.root()));
    if let Some(session) = sessions.first() {
        out.set("session", session.name.as_str());
        out.set("endpoint", session.endpoint.as_str());
        let reply = ask_session(session, &Request::Focus);
        out.set("focused", reply.ok);
        if !reply.ok {
            out.set("message", reply.error);
        }
        return fields(out);
    }
    let editor = find_editor();
    out.set("editor", generic(&editor));
    if context.options().dry_run {
        return dry_run(out, "Open");
    }
    let config = ProcessConfig {
        executable: editor.clone(),
        arguments: vec![generic(context.root())],
        working_directory: context.root().to_path_buf(),
    };
    match spawn_detached(&config) {
        Ok(pid) => {
            out.set("pid", i64::from(pid));
            out.set("command", "Open");
            fields(out)
        }
        Err(reason) => failed(
            ExitCode::Operation,
            "launch_failed",
            format!("Could not start {}: {reason}", generic(&editor)),
        ),
    }
}

/// Runs the game process and reports its exit code.
fn game_process(
    context: &mut Context,
    config: &ProcessConfig,
    mut out: Value,
    label: &str,
) -> OpResult {
    if context.options().dry_run {
        return dry_run(out, label);
    }
    let ran = run_process(config, &mut |chunk| stream(context, "output", chunk));
    if !ran.started {
        return failed(ExitCode::Operation, "launch_failed", ran.output);
    }
    out.set("exit_code", i64::from(ran.exit_code));
    let mut result = fields(out);
    if ran.exit_code != 0 {
        result.failure = Some(Failure::new(
            code_for(ran.exit_code),
            "game_failed",
            format!("The game exited with {}", ran.exit_code),
        ));
    }
    result
}

/// The scene named by `--scene`, or the project's startup scene.
fn scene_of(context: &Context, call: &Invocation) -> String {
    call.option_or("scene", &context.settings().startup_scene)
}

/// Renders one frame offscreen, without opening a window.
fn render_game(context: &mut Context, call: &Invocation) -> OpResult {
    let binary = project_binary(context.root(), context.settings());
    if let Some(missing) = unbuilt_game(&binary) {
        return missing;
    }
    let output = context.absolute(Path::new(call.argument(0)));
    let scene = scene_of(context, call);
    let mut arguments = vec!["--headless".to_owned()];
    if !scene.is_empty() {
        arguments.push("--scene".to_owned());
        arguments.push(scene.clone());
    }
    arguments.extend([
        "--screenshot".to_owned(),
        generic(&output),
        "--after".to_owned(),
        call.option_or("after", "1"),
        "--width".to_owned(),
        call.option_or("width", "1280"),
        "--height".to_owned(),
        call.option_or("height", "720"),
    ]);
    let config = ProcessConfig {
        executable: binary.clone(),
        arguments,
        working_directory: context.asset_root(),
    };
    let mut out = Value::object();
    out.set("executable", generic(&binary));
    out.set("scene", scene);
    out.set("output", generic(&output));
    game_process(context, &config, out, "Render")
}

/// Runs the game and records a frame profile of every zone.
pub fn profile_capture(context: &mut Context, call: &Invocation) -> OpResult {
    let binary = project_binary(context.root(), context.settings());
    if let Some(missing) = unbuilt_game(&binary) {
        return missing;
    }
    let output = lexically_normal(&absolute(
        &context.working_directory().join(call.argument(0)),
    ));
    let scene = scene_of(context, call);
    let (warmup, frames) = match (
        stoull(&call.option_or("warmup", "60")),
        stoull(&call.option_or("frames", "600")),
    ) {
        (Ok(warmup), Ok(frames)) => (warmup, frames),
        (Err(reason), _) | (_, Err(reason)) => return uncaught(reason),
    };
    let mut arguments = Vec::new();
    if !call.flag("window") {
        arguments.push("--headless".to_owned());
    }
    if !scene.is_empty() {
        arguments.push("--scene".to_owned());
        arguments.push(scene.clone());
    }
    arguments.extend([
        "--frames".to_owned(),
        warmup.wrapping_add(frames).to_string(),
        "--profile".to_owned(),
        generic(&output),
        "--profile-warmup".to_owned(),
        warmup.to_string(),
        "--width".to_owned(),
        call.option_or("width", "1280"),
        "--height".to_owned(),
        call.option_or("height", "720"),
    ]);
    let config = ProcessConfig {
        executable: binary.clone(),
        arguments,
        working_directory: context.asset_root(),
    };
    let mut out = Value::object();
    out.set("executable", generic(&binary));
    out.set("scene", scene);
    out.set("output", generic(&output));
    out.set("warmup", i64::try_from(warmup).unwrap_or(i64::MAX));
    out.set("frames", i64::try_from(frames).unwrap_or(i64::MAX));
    game_process(context, &config, out, "Profile")
}

/// Launches the game as a separate process and streams its output.
fn run_game(context: &mut Context, call: &Invocation) -> OpResult {
    let binary = project_binary(context.root(), context.settings());
    if let Some(missing) = unbuilt_game(&binary) {
        return missing;
    }
    let scene = scene_of(context, call);
    let mut arguments = Vec::new();
    if !scene.is_empty() {
        arguments.push("--scene".to_owned());
        arguments.push(scene.clone());
    }
    let screenshot = call.option_or("screenshot", "");
    if !screenshot.is_empty() {
        arguments.push("--screenshot".to_owned());
        arguments.push(generic(&context.absolute(Path::new(&screenshot))));
        arguments.push("--after".to_owned());
        arguments.push(call.option_or("after", "60"));
    }
    let frames = call.option_or("frames", "");
    if !frames.is_empty() {
        arguments.push("--frames".to_owned());
        arguments.push(frames);
    }
    let config = ProcessConfig {
        executable: binary.clone(),
        arguments,
        working_directory: context.asset_root(),
    };
    let mut out = Value::object();
    out.set("executable", generic(&binary));
    out.set("scene", scene);
    if !screenshot.is_empty() {
        out.set(
            "screenshot",
            generic(&context.absolute(Path::new(&screenshot))),
        );
    }
    game_process(context, &config, out, "Run")
}

/// Fails when the project has no `Cargo.toml`, naming what could not be done.
fn missing_manifest(context: &Context, action: &str) -> Option<OpResult> {
    if context.root().join("Cargo.toml").exists() {
        return None;
    }
    Some(failed(
        ExitCode::Operation,
        "no_cargo_project",
        format!("This project has no Cargo.toml to {action}"),
    ))
}

/// Runs the project's tests.
fn run_tests(context: &mut Context, call: &Invocation) -> OpResult {
    if let Some(missing) = missing_manifest(context, "test") {
        return missing;
    }
    let mut arguments = vec!["test".to_owned()];
    let filter = call.option_or("filter", "");
    if !filter.is_empty() {
        arguments.push(filter);
    }
    let config = ProcessConfig {
        executable: PathBuf::from("cargo"),
        arguments,
        working_directory: context.root().to_path_buf(),
    };
    let mut out = Value::object();
    out.set("root", generic(context.root()));
    if context.options().dry_run {
        return dry_run(out, "Test");
    }
    let ran = run_process(&config, &mut |chunk| stream(context, "output", chunk));
    if !ran.started {
        return failed(
            ExitCode::Operation,
            "launch_failed",
            if ran.output.is_empty() {
                "Could not start cargo".to_owned()
            } else {
                ran.output
            },
        );
    }
    out.set("exit_code", i64::from(ran.exit_code));
    let mut result = fields(out);
    if ran.exit_code != 0 {
        result.failure = Some(Failure::new(
            ExitCode::TestsFailed,
            "tests_failed",
            "The project's tests failed",
        ));
    }
    result
}
