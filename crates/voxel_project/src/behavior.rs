//! Generating the source file of a game behaviour from the project crate's
//! template and recipes, and registering it in the game's behaviour module.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use voxel_document::write_file;

/// The behaviour source template.
const BEHAVIOR_TEMPLATE: &str = include_str!("../templates/behavior.rs.in");

/// The template of the module that lists the game's behaviours.
const MODULE_TEMPLATE: &str = include_str!("../templates/behaviors.rs.in");

/// The directory of a project's behaviour sources, relative to its root.
pub(crate) const BEHAVIOR_DIRECTORY: &str = "src/behaviors";

/// The file stem of the module that lists the behaviours.
const MODULE_STEM: &str = "mod";

/// The recipes with the key each is listed under, sorted by key.
const RECIPE_SOURCES: [(&str, &str); 5] = [
    ("audio", include_str!("../templates/recipes/audio.in")),
    ("input", include_str!("../templates/recipes/input.in")),
    ("ray-cast", include_str!("../templates/recipes/ray-cast.in")),
    (
        "rigid-body",
        include_str!("../templates/recipes/rigid-body.in"),
    ),
    (
        "transform",
        include_str!("../templates/recipes/transform.in"),
    ),
];

/// Words Rust reserves, which a module cannot be named.
const KEYWORDS: &[&str] = &[
    "abstract", "as", "async", "await", "become", "box", "break", "const", "continue", "crate",
    "do", "dyn", "else", "enum", "extern", "false", "final", "fn", "for", "gen", "if", "impl",
    "in", "let", "loop", "macro", "match", "mod", "move", "mut", "override", "priv", "pub", "ref",
    "return", "self", "static", "struct", "super", "trait", "true", "try", "type", "typeof",
    "unsafe", "unsized", "use", "virtual", "where", "while", "yield",
];

/// Parameters for generating a game behaviour source file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BehaviorRequest {
    /// The name the behaviour is given.
    pub name: String,
    /// The component type key; empty derives it from the name.
    pub type_key: String,
    /// The recipes that add features to the behaviour.
    pub recipes: Vec<String>,
}

/// A named template that adds a feature to a generated behaviour.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BehaviorRecipe {
    /// The recipe file's stem.
    pub key: String,
    /// The first line of the recipe's summary.
    pub summary: String,
}

/// The outcome of adding a behaviour to a project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BehaviorScaffold {
    /// Whether the source was written and registered.
    pub ok: bool,
    /// The relative source path on success, the reason on failure.
    pub message: String,
    /// The absolute source path once written.
    pub source: PathBuf,
}

impl BehaviorScaffold {
    /// A failure with no source written.
    fn failure(message: impl Into<String>) -> Self {
        Self {
            ok: false,
            message: message.into(),
            source: PathBuf::new(),
        }
    }
}

/// Named text sections of a recipe file, keyed by heading.
type Sections = BTreeMap<String, String>;

/// Strips spaces, tabs and carriage returns from both ends.
fn trim(value: &str) -> &str {
    value.trim_matches([' ', '\t', '\r'])
}

/// Splits a recipe into sections introduced by lines starting with `#`. Each
/// body is trimmed of trailing blank space and ends in one newline; empty
/// bodies stay empty.
fn read_sections(text: &str) -> Sections {
    let mut sections = Sections::new();
    let mut name = String::new();
    let mut body = String::new();
    for line in text.split('\n') {
        if let Some(heading) = line.strip_prefix('#') {
            if !name.is_empty() {
                sections
                    .entry(std::mem::take(&mut name))
                    .or_insert_with(|| std::mem::take(&mut body));
            }
            name = trim(heading).to_owned();
            body.clear();
            continue;
        }
        if name.is_empty() {
            continue;
        }
        body.push_str(line);
        body.push('\n');
    }
    if !name.is_empty() {
        sections.entry(name).or_insert(body);
    }
    for text in sections.values_mut() {
        let keep = text.trim_end_matches([' ', '\t', '\r', '\n']).len();
        text.truncate(keep);
        if !text.is_empty() {
            text.push('\n');
        }
    }
    sections
}

/// The body of a section, empty when absent.
fn section_of<'a>(sections: &'a Sections, name: &str) -> &'a str {
    sections.get(name).map_or("", String::as_str)
}

/// The trimmed first line of a text.
fn first_line(text: &str) -> &str {
    trim(text.split('\n').next().unwrap_or(""))
}

/// Appends a block to an accumulated text, separated by a blank line; an empty
/// block is ignored.
fn spaced(all: &mut String, body: &str) {
    if body.is_empty() {
        return;
    }
    if !all.is_empty() {
        all.push('\n');
    }
    all.push_str(body);
}

/// The widest a line of generated code gets before it is wrapped.
const LINE_WIDTH: usize = 100;

/// Renders a trait method of the behaviour around a body. A parameter the body
/// never names is prefixed with an underscore; the signature wraps one
/// parameter per line when it is too wide.
fn hook(name: &str, documentation: &str, parameters: &[(&str, &str)], body: &str) -> String {
    let mut listed = vec!["&mut self".to_owned()];
    for (parameter, kind) in parameters {
        let prefix = if body.contains(parameter) { "" } else { "_" };
        listed.push(format!("{prefix}{parameter}: {kind}"));
    }
    let single = format!("    fn {name}({}) -> EngineResult {{", listed.join(", "));
    let signature = if single.len() <= LINE_WIDTH {
        single
    } else {
        let lines: String = listed
            .iter()
            .map(|entry| format!("        {entry},\n"))
            .collect();
        format!("    fn {name}(\n{lines}    ) -> EngineResult {{")
    };
    format!("    /// {documentation}\n{signature}\n{body}        Ok(())\n    }}\n")
}

/// Splits a name into words at non-alphanumeric characters and lower-to-upper
/// case boundaries, keeping the original casing.
fn split_words(name: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut current = String::new();
    let mut previous = '\0';
    for character in name.chars() {
        if !character.is_ascii_alphanumeric() {
            if !current.is_empty() {
                words.push(std::mem::take(&mut current));
            }
            previous = '\0';
            continue;
        }
        let boundary = character.is_ascii_uppercase()
            && (previous.is_ascii_lowercase() || previous.is_ascii_digit());
        if boundary && !current.is_empty() {
            words.push(std::mem::take(&mut current));
        }
        current.push(character);
        previous = character;
    }
    if !current.is_empty() {
        words.push(current);
    }
    words
}

/// The PascalCase class name of a behaviour name.
pub fn class_name(name: &str) -> String {
    let mut result = String::new();
    for word in split_words(name) {
        let lower = word.to_ascii_lowercase();
        let mut characters = lower.chars();
        if let Some(first) = characters.next() {
            result.push(first.to_ascii_uppercase());
            result.push_str(characters.as_str());
        }
    }
    if result
        .chars()
        .next()
        .is_none_or(|first| first.is_ascii_digit())
    {
        result.insert(0, 'B');
    }
    result
}

/// The snake_case file stem of a behaviour name.
pub fn file_stem(name: &str) -> String {
    let mut result = String::new();
    for word in split_words(name) {
        if !result.is_empty() {
            result.push('_');
        }
        result.push_str(&word.to_ascii_lowercase());
    }
    if result
        .chars()
        .next()
        .is_none_or(|first| first.is_ascii_digit())
    {
        result.insert(0, 'b');
    }
    result
}

/// The component type key of a behaviour name: `game.` plus the file stem.
pub fn type_key(name: &str) -> String {
    format!("game.{}", file_stem(name))
}

/// The recipes the project crate ships, sorted by key.
pub fn recipes() -> Vec<BehaviorRecipe> {
    RECIPE_SOURCES
        .iter()
        .map(|(key, text)| BehaviorRecipe {
            key: (*key).to_owned(),
            summary: first_line(section_of(&read_sections(text), "summary")).to_owned(),
        })
        .collect()
}

/// The text a recipe's sections add to a behaviour.
#[derive(Default)]
struct Parts {
    /// The `use` declarations, sorted.
    imports: BTreeSet<String>,
    /// Free items before the struct.
    helpers: String,
    /// Extra methods.
    members: String,
    /// Field declarations.
    fields: String,
    /// Field initializers of the default value.
    defaults: String,
    /// Property schema entries.
    properties: String,
    /// The body of `apply_property`.
    apply_property: String,
    /// The body of `initialize`.
    initialize: String,
    /// The body of `update`.
    update: String,
    /// The body of `fixed_update`.
    fixed_update: String,
}

impl Parts {
    /// Adds the sections of one recipe.
    fn add(&mut self, sections: &Sections) {
        for line in section_of(sections, "imports").split('\n') {
            let line = trim(line);
            if !line.is_empty() {
                self.imports.insert(line.to_owned());
            }
        }
        spaced(&mut self.helpers, section_of(sections, "helpers"));
        spaced(&mut self.members, section_of(sections, "members"));
        self.fields.push_str(section_of(sections, "fields"));
        self.defaults.push_str(section_of(sections, "defaults"));
        self.properties.push_str(section_of(sections, "properties"));
        self.apply_property
            .push_str(section_of(sections, "apply_property"));
        self.initialize.push_str(section_of(sections, "initialize"));
        self.update.push_str(section_of(sections, "update"));
        self.fixed_update
            .push_str(section_of(sections, "fixed_update"));
    }

    /// The struct and its default value.
    fn definition(&self, type_name: &str) -> String {
        if self.fields.is_empty() {
            return format!("#[derive(Default)]\npub struct {type_name} {{}}\n");
        }
        format!(
            "pub struct {type_name} {{\n{}}}\n\nimpl Default for {type_name} {{\n    /// A new component starts with its default values.\n    fn default() -> Self {{\n        Self {{\n{}        }}\n    }}\n}}\n",
            self.fields, self.defaults
        )
    }

    /// The methods of the `Behavior` implementation; an empty `update` when no
    /// recipe supplies any.
    fn hooks(&self) -> String {
        let context = ("context", "&mut BehaviorContext<'_>");
        let mut hooks = Vec::new();
        if !self.apply_property.is_empty() {
            hooks.push(hook(
                "apply_property",
                "Receives an authored property value.",
                &[context, ("key", "&str"), ("value", "&PropertyValue")],
                &self.apply_property,
            ));
        }
        if !self.initialize.is_empty() {
            hooks.push(hook(
                "initialize",
                "Called once before the behaviour is first enabled.",
                &[context],
                &self.initialize,
            ));
        }
        if !self.update.is_empty() {
            hooks.push(hook(
                "update",
                "Called once per rendered frame.",
                &[context, ("frame", "&FrameInfo")],
                &self.update,
            ));
        }
        if !self.fixed_update.is_empty() {
            hooks.push(hook(
                "fixed_update",
                "Called once per fixed physics step.",
                &[context, ("frame", "&FixedFrameInfo")],
                &self.fixed_update,
            ));
        }
        if hooks.is_empty() {
            hooks.push(hook(
                "update",
                "Called once per rendered frame.",
                &[context, ("frame", "&FrameInfo")],
                "",
            ));
        }
        hooks.join("\n")
    }

    /// The `impl` block of the extra methods, with the blank line after it.
    fn members_block(&self, type_name: &str) -> String {
        if self.members.is_empty() {
            return String::new();
        }
        format!(
            "#[allow(dead_code, reason = \"a starting point for the behaviour's own code\")]\nimpl {type_name} {{\n{}}}\n\n",
            self.members
        )
    }

    /// The value of the schema's `properties` field.
    fn properties_value(&self) -> String {
        if self.properties.is_empty() {
            return "Vec::new()".to_owned();
        }
        format!("vec![\n{}        ]", self.properties)
    }

    /// The free items with the blank line after them.
    fn helpers_block(&self) -> String {
        if self.helpers.is_empty() {
            return String::new();
        }
        format!("{}\n", self.helpers)
    }
}

/// A text as the contents of a Rust string literal.
fn literal(text: &str) -> String {
    text.escape_default().to_string()
}

/// Generates the source text of a behaviour.
pub fn source(request: &BehaviorRequest) -> String {
    let type_name = class_name(&request.name);
    let key = if request.type_key.is_empty() {
        type_key(&request.name)
    } else {
        request.type_key.clone()
    };
    let label = if request.name.is_empty() {
        type_name.clone()
    } else {
        request.name.clone()
    };
    let mut parts = Parts::default();
    parts
        .imports
        .insert("use voxel_engine::prelude::*;".to_owned());
    for wanted in &request.recipes {
        if let Some((_, text)) = RECIPE_SOURCES.iter().find(|(key, _)| key == wanted) {
            parts.add(&read_sections(text));
        }
    }
    let imports = parts
        .imports
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join("\n");
    let mut text = BEHAVIOR_TEMPLATE.to_owned();
    text = text.replace("@IMPORTS@", &imports);
    text = text.replace("@HELPERS@", &parts.helpers_block());
    text = text.replace("@DEFINITION@", &parts.definition(&type_name));
    text = text.replace("@HOOKS@", &parts.hooks());
    text = text.replace("@MEMBERS@", &parts.members_block(&type_name));
    text = text.replace("@PROPERTIES@", &parts.properties_value());
    text = text.replace("@TYPE@", &type_name);
    text = text.replace("@KEY@", &literal(&key));
    text.replace("@LABEL@", &literal(&label))
}

/// The module names of the behaviour sources in a directory, sorted; the
/// module list itself is not one.
fn module_stems(directory: &Path) -> Vec<String> {
    let Ok(listing) = fs::read_dir(directory) else {
        return Vec::new();
    };
    let mut stems: Vec<String> = listing
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_file() && path.extension().is_some_and(|ext| ext == "rs"))
        .filter_map(|path| {
            path.file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
        })
        .filter(|stem| stem != MODULE_STEM)
        .collect();
    stems.sort();
    stems
}

/// The text of the module that declares and registers the given behaviour
/// modules, in the order given.
pub(crate) fn module_source(stems: &[String]) -> String {
    let modules: String = stems.iter().map(|stem| format!("mod {stem};\n")).collect();
    let modules = if modules.is_empty() {
        modules
    } else {
        format!("\n{modules}")
    };
    let registrations: String = stems
        .iter()
        .map(|stem| format!("\n    {stem}::register(registry);"))
        .collect();
    let registrations = if registrations.is_empty() {
        registrations
    } else {
        format!("{registrations}\n")
    };
    let registry = if stems.is_empty() {
        "_registry"
    } else {
        "registry"
    };
    MODULE_TEMPLATE
        .replace("@MODULES@", &modules)
        .replace("@REGISTRY@", registry)
        .replace("@REGISTRATIONS@", &registrations)
}

/// Rewrites the module list of a project from the behaviour sources in its
/// behaviour directory.
fn write_module_list(root: &Path) -> Result<(), String> {
    let directory = root.join(BEHAVIOR_DIRECTORY);
    let text = module_source(&module_stems(&directory));
    write_file(
        &directory.join(format!("{MODULE_STEM}.rs")),
        text.as_bytes(),
    )
}

/// Writes the behaviour source into `src/behaviors` and registers it in the
/// module list there.
pub fn add_behavior(root: &Path, request: &BehaviorRequest) -> BehaviorScaffold {
    if split_words(&request.name).is_empty() {
        return BehaviorScaffold::failure("The behaviour needs a name");
    }
    if !root.join("Cargo.toml").exists() {
        return BehaviorScaffold::failure("This project has no Cargo.toml");
    }
    let stem = file_stem(&request.name);
    if KEYWORDS.contains(&stem.as_str()) {
        return BehaviorScaffold::failure(format!(
            "{stem} is a Rust keyword and cannot name a module"
        ));
    }
    let relative = format!("{BEHAVIOR_DIRECTORY}/{stem}.rs");
    let source_path = root.join(&relative);
    if source_path.exists() {
        return BehaviorScaffold::failure(format!("{relative} already exists"));
    }
    if write_file(&source_path, source(request).as_bytes()).is_err() {
        return BehaviorScaffold::failure(format!("Could not write {relative}"));
    }
    if write_module_list(root).is_err() {
        return BehaviorScaffold {
            ok: false,
            message: format!(
                "Wrote {relative} but could not register it in {BEHAVIOR_DIRECTORY}/mod.rs"
            ),
            source: source_path,
        };
    }
    BehaviorScaffold {
        ok: true,
        message: relative,
        source: source_path,
    }
}
