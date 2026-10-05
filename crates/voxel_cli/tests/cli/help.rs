//! The help command, usage errors and option parsing.

use voxel_cli::command::{Execution, commands_for, execute, global_options};
use voxel_cli::output::{ExitCode, Format, Shape, Value, render};

use crate::common::{at, contains, count_at, flag_at, run_in, some, text_at};

/// Runs a command line in the current directory as if piped.
fn run(arguments: &[&str]) -> Execution {
    run_in(
        arguments,
        &std::env::current_dir().unwrap_or_default(),
        false,
    )
}

/// The help row of a command.
fn row_named<'a>(table: &'a Value, name: &str) -> Option<&'a Value> {
    table.items().iter().find(|row| {
        row.find("command")
            .is_some_and(|found| found.as_text() == name)
    })
}

/// Lists commands, describes one, lists a family and reports unknown names.
#[test]
fn help_listings() {
    let all = run(&["help"]);
    assert!(all.result.ok());
    assert_eq!(all.result.shape, Shape::Rows);
    assert!(row_named(&all.result.value, "scene tree").is_some());
    assert!(row_named(&all.result.value, "component types").is_some());
    assert!(row_named(&all.result.value, "validate").is_some());
    assert!(row_named(&all.result.value, "(global options)").is_some());

    let globals = some(
        row_named(&all.result.value, "(global options)"),
        "the global options row",
    );
    assert_eq!(count_at(globals, "options"), global_options().len());

    let table = render(&all.result, Format::Tsv, false);
    assert!(contains(&table, "command\tsummary\tmutating"));

    let one = run(&["help", "scene", "tree"]);
    assert!(one.result.ok());
    assert_eq!(one.result.shape, Shape::Fields);
    assert_eq!(text_at(&one.result.value, "command"), "scene tree");
    let arguments = at(&one.result.value, "arguments");
    assert_eq!(arguments.items().len(), 1);
    if arguments.items().len() == 1 {
        assert_eq!(text_at(&arguments.items()[0], "type"), "address");
        assert!(flag_at(&arguments.items()[0], "required"));
    }

    let family = run(&["help", "asset"]);
    assert!(family.result.ok());
    assert_eq!(
        family.result.value.items().len(),
        commands_for("asset").len()
    );

    let missing = run(&["help", "nonsense"]);
    assert!(!missing.result.ok());
    assert_eq!(missing.result.code(), ExitCode::Usage);
    assert_eq!(missing.result.error_key(), "unknown_command");

    let empty = run(&[]);
    assert!(empty.result.ok());
    assert_eq!(empty.result.shape, Shape::Rows);

    let version = run(&["--version"]);
    assert!(version.result.ok());
    assert!(!text_at(&version.result.value, "version").is_empty());

    let flagged = run(&["scene", "tree", "--help"]);
    assert!(flagged.result.ok());
    assert_eq!(text_at(&flagged.result.value, "command"), "scene tree");
}

/// Reports unknown commands, verbs and options and chooses the format.
#[test]
fn usage_errors() {
    let unknown = run(&["nonsense"]);
    assert!(!unknown.result.ok());
    assert_eq!(unknown.result.code(), ExitCode::Usage);

    let verbless = run(&["scene"]);
    assert!(!verbless.result.ok());
    assert_eq!(verbless.result.code(), ExitCode::Usage);
    assert!(contains(verbless.result.error_message(), "tree"));

    let bad_option = run(&["help", "--nonsense"]);
    assert!(!bad_option.result.ok());
    assert_eq!(bad_option.result.error_key(), "unknown_option");

    let bad_format = run(&["help", "--format", "yaml"]);
    assert!(!bad_format.result.ok());
    assert_eq!(bad_format.result.error_key(), "bad_option_value");

    let no_value = run(&["help", "--format"]);
    assert!(!no_value.result.ok());
    assert_eq!(no_value.result.error_key(), "missing_option_value");

    let chosen = run(&["help", "--format", "json"]);
    assert!(chosen.result.ok());
    assert_eq!(chosen.options.format, Format::Json);

    let piped = run(&["help"]);
    assert_eq!(piped.options.format, Format::Tsv);
    let terminal = execute(
        &["help".to_owned()],
        &std::env::current_dir().unwrap_or_default(),
        true,
        None,
    );
    assert_eq!(terminal.options.format, Format::Human);
}
