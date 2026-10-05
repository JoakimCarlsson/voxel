//! The `doctor` command: whether the project, the schema and the tools are in
//! order.

use std::path::Path;

use voxel_authoring::session::find_sessions;
use voxel_project::project_binary;

use super::process::{ProcessConfig, run_process};
use crate::command::paths::generic;
use crate::command::{CommandSpec, Context, Invocation, SchemaPolicy};
use crate::output::{ExitCode, Failure, OpResult, Value, rows};

/// The tools a project build and test run need on the `PATH`.
const TOOLS: [&str; 4] = ["cmake", "ninja", "ctest", "git"];

/// The commands of this module in no particular order.
pub fn commands() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new(
            "doctor",
            "",
            "Check the project, the schema and the tools",
            run_doctor,
        )
        .without_project(),
    ]
}

/// Appends one health check row.
fn check(out: &mut Value, name: &str, ok: bool, detail: impl Into<String>) {
    let mut row = Value::object();
    row.set("check", name);
    row.set("state", if ok { "ok" } else { "problem" });
    row.set("detail", detail.into());
    out.push(row);
}

/// Checks that a tool answers `--version` in the project directory.
fn check_tool(out: &mut Value, tool: &str, root: &Path) {
    let config = ProcessConfig::new(tool, &["--version"], root);
    let ran = run_process(&config, &mut |_| {});
    check(
        out,
        tool,
        ran.ok(),
        if ran.ok() {
            "on the PATH"
        } else {
            "not on the PATH"
        },
    );
}

/// Checks the project, the schema and the tools.
fn run_doctor(context: &mut Context, _call: &Invocation) -> OpResult {
    let mut out = Value::array();
    if let Some(opened) = context.open(SchemaPolicy::Report) {
        check(&mut out, "project", false, opened.message);
        return rows(out);
    }
    check(&mut out, "project", true, generic(context.root()));

    let assets = context.asset_root();
    check(&mut out, "asset root", assets.is_dir(), generic(&assets));

    let binary = project_binary(context.root(), context.settings());
    check(
        &mut out,
        "game executable",
        !binary.as_os_str().is_empty() && binary.exists(),
        if binary.as_os_str().is_empty() {
            "The project names no game_executable".to_owned()
        } else {
            generic(&binary)
        },
    );

    check(
        &mut out,
        "game schema",
        context.schema().is_some() && !context.schema_stale(),
        context.schema_message(),
    );

    let duplicates = context.assets().duplicates().len();
    check(
        &mut out,
        "asset identities",
        duplicates == 0,
        if duplicates == 0 {
            "No duplicate identities".to_owned()
        } else {
            format!("{duplicates} assets share an identity")
        },
    );

    for tool in TOOLS {
        check_tool(&mut out, tool, context.root());
    }

    let sessions = find_sessions(context.root());
    check(
        &mut out,
        "editor session",
        true,
        match sessions.first() {
            Some(session) => format!("{} at {}", session.name, session.endpoint),
            None => "no editor is open on this project".to_owned(),
        },
    );

    let startup = if context.settings().startup_scene.is_empty() {
        None
    } else {
        Some(context.absolute(Path::new(&context.settings().startup_scene)))
    };
    check(
        &mut out,
        "startup scene",
        startup.as_ref().is_some_and(|path| path.exists()),
        startup.as_ref().map_or_else(
            || "The project names no startup_scene".to_owned(),
            |path| generic(path),
        ),
    );

    let problem = out.items().iter().any(|row| {
        row.find("state")
            .is_some_and(|state| state.as_text() == "problem")
    });
    let mut result = rows(out);
    if problem {
        result.failure = Some(Failure::new(
            ExitCode::General,
            "doctor_problem",
            "This project has problems",
        ));
    }
    result
}
