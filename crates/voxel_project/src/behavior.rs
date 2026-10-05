//! Generating the source file of a game behaviour from the engine's template
//! and recipes, and listing it in the project's build.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use voxel_document::write_file;

/// Parameters for generating a game behaviour source file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BehaviorRequest {
    /// The name the behaviour is given.
    pub name: String,
    /// The component type key; empty derives it from the name.
    pub type_key: String,
    /// The directory the source goes in, relative to the project; empty means
    /// `src`.
    pub directory: String,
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
    /// Whether the source was written and listed.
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

/// The behaviour source template of an engine source tree; empty without one.
pub fn template_path(engine_dir: &Path) -> PathBuf {
    if engine_dir.as_os_str().is_empty() {
        return PathBuf::new();
    }
    engine_dir.join("templates").join("behavior.cpp.in")
}

/// The directory of behaviour recipe files; empty without an engine tree.
fn recipe_directory(engine_dir: &Path) -> PathBuf {
    if engine_dir.as_os_str().is_empty() {
        return PathBuf::new();
    }
    engine_dir.join("templates").join("recipes")
}

/// Reads a whole file as text; empty when it cannot be read.
pub fn read_file(path: &Path) -> String {
    fs::read(path).map_or_else(
        |_| String::new(),
        |bytes| String::from_utf8_lossy(&bytes).into_owned(),
    )
}

/// Splits a recipe file into sections introduced by lines starting with `#`.
/// Each body is trimmed of trailing blank space and ends in one newline; empty
/// bodies stay empty.
fn read_sections(path: &Path) -> Sections {
    let text = read_file(path);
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

/// Renders a member function definition around a body; empty when the body is.
fn hook(signature: &str, body: &str) -> String {
    if body.is_empty() {
        return String::new();
    }
    format!("    {signature} {{\n{body}    }}\n\n")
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

/// The recipes an engine source tree offers, sorted by key.
pub fn recipes(engine_dir: &Path) -> Vec<BehaviorRecipe> {
    let directory = recipe_directory(engine_dir);
    let mut found = Vec::new();
    if directory.as_os_str().is_empty() || !directory.is_dir() {
        return found;
    }
    let Ok(listing) = fs::read_dir(&directory) else {
        return found;
    };
    for entry in listing.flatten() {
        let path = entry.path();
        if path.extension().is_none_or(|extension| extension != "in") {
            continue;
        }
        let sections = read_sections(&path);
        found.push(BehaviorRecipe {
            key: path
                .file_stem()
                .map_or_else(String::new, |stem| stem.to_string_lossy().into_owned()),
            summary: first_line(section_of(&sections, "summary")).to_owned(),
        });
    }
    found.sort_by(|a, b| a.key.cmp(&b.key));
    found
}

/// Replaces every occurrence of a token in a text; the replacement is not
/// rescanned for the token.
fn substitute(text: &mut String, token: &str, value: &str) {
    *text = text.replace(token, value);
}

/// The text a recipe's sections add to a behaviour.
#[derive(Default)]
struct Parts {
    /// The `#include` operands, sorted.
    includes: BTreeSet<String>,
    /// Free functions before the class.
    helpers: String,
    /// Extra member functions.
    members: String,
    /// Private data members.
    fields: String,
    /// Property declarations.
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
        for line in section_of(sections, "includes").split('\n') {
            let line = trim(line);
            if !line.is_empty() {
                self.includes.insert(line.to_owned());
            }
        }
        spaced(&mut self.helpers, section_of(sections, "helpers"));
        spaced(&mut self.members, section_of(sections, "members"));
        self.fields.push_str(section_of(sections, "fields"));
        spaced(&mut self.properties, section_of(sections, "properties"));
        self.apply_property
            .push_str(section_of(sections, "apply_property"));
        self.initialize.push_str(section_of(sections, "initialize"));
        self.update.push_str(section_of(sections, "update"));
        self.fixed_update
            .push_str(section_of(sections, "fixed_update"));
    }
}

/// Generates the source text of a behaviour; empty when the template cannot be
/// read.
pub fn source(engine_dir: &Path, request: &BehaviorRequest) -> String {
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
    let mut text = read_file(&template_path(engine_dir));
    if text.is_empty() {
        return String::new();
    }
    let mut parts = Parts::default();
    for include in [
        "<memory>",
        "<voxel/app.hpp>",
        "<voxel/behavior.hpp>",
        "<voxel/component_type.hpp>",
        "<voxel/scene.hpp>",
    ] {
        parts.includes.insert(include.to_owned());
    }
    let directory = recipe_directory(engine_dir);
    for wanted in &request.recipes {
        let path = directory.join(format!("{wanted}.in"));
        if path.exists() {
            parts.add(&read_sections(&path));
        }
    }
    if !parts.apply_property.is_empty() {
        for include in ["<string>", "<string_view>", "<utility>"] {
            parts.includes.insert(include.to_owned());
        }
    }
    let include_text: String = parts
        .includes
        .iter()
        .map(|entry| format!("#include {entry}\n"))
        .collect();
    let mut body = String::new();
    body.push_str(&hook(
        "void apply_property(std::string_view key,\n                        const voxel::PropertyValue& value) override",
        &parts.apply_property,
    ));
    body.push_str(&hook("void initialize() override", &parts.initialize));
    body.push_str(&hook(
        if parts.update.contains("frame") {
            "void update(const voxel::FrameInfo& frame) override"
        } else {
            "void update(const voxel::FrameInfo&) override"
        },
        &parts.update,
    ));
    body.push_str(&hook(
        if parts.fixed_update.contains("frame") {
            "void fixed_update(const voxel::FixedFrameInfo& frame) override"
        } else {
            "void fixed_update(const voxel::FixedFrameInfo&) override"
        },
        &parts.fixed_update,
    ));
    if !parts.members.is_empty() {
        body.push_str(&parts.members);
        body.push('\n');
    }
    if body.is_empty() {
        body = "    void initialize() override {}\n\n    void update(const voxel::FrameInfo&) override {}\n"
            .to_owned();
    }
    substitute(&mut text, "@INCLUDES@", &include_text);
    let helpers = if parts.helpers.is_empty() {
        String::new()
    } else {
        format!("\n{}\n", parts.helpers)
    };
    substitute(&mut text, "@HELPERS@", &helpers);
    substitute(&mut text, "@MEMBERS@", &body);
    let fields = if parts.fields.is_empty() {
        String::new()
    } else {
        format!("  private:\n{}", parts.fields)
    };
    substitute(&mut text, "@FIELDS@", &fields);
    if !parts.properties.is_empty() {
        parts.properties.push('\n');
    }
    substitute(&mut text, "@PROPERTIES@", &parts.properties);
    substitute(&mut text, "@TYPE@", &type_name);
    substitute(&mut text, "@KEY@", &key);
    substitute(&mut text, "@LABEL@", &label);
    text
}

/// Makes sure a source file is part of the project's executable. True when a
/// glob or listing already covers it or it was added to `add_executable`; false
/// when the list cannot be read, edited or written.
fn ensure_source_listed(root: &Path, relative: &str) -> bool {
    let lists = root.join("CMakeLists.txt");
    let mut text = read_file(&lists);
    if text.is_empty() {
        return false;
    }
    if text.contains("VOXEL_GAME_SOURCES") || text.contains(relative) {
        return true;
    }
    let Some(start) = text.find("add_executable(") else {
        return false;
    };
    let Some(close) = text.get(start..).and_then(|tail| tail.find(')')) else {
        return false;
    };
    let close = start + close;
    let own_line = close > 0 && text.as_bytes().get(close - 1) == Some(&b'\n');
    let listing = if own_line {
        format!("    {relative}\n")
    } else {
        format!("\n    {relative}\n")
    };
    text.insert_str(close, &listing);
    write_file(&lists, text.as_bytes()).is_ok()
}

/// Writes the behaviour source and lists it in the project's `CMakeLists.txt`.
pub fn add_behavior(root: &Path, engine_dir: &Path, request: &BehaviorRequest) -> BehaviorScaffold {
    if split_words(&request.name).is_empty() {
        return BehaviorScaffold::failure("The behaviour needs a name");
    }
    if !root.join("CMakeLists.txt").exists() {
        return BehaviorScaffold::failure("This project has no CMakeLists.txt");
    }
    let directory = if request.directory.is_empty() {
        "src"
    } else {
        request.directory.as_str()
    };
    let relative = Path::new(directory)
        .join(format!("{}.cpp", file_stem(&request.name)))
        .components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/");
    let source_path = root.join(&relative);
    if source_path.exists() {
        return BehaviorScaffold::failure(format!("{relative} already exists"));
    }
    let generated = source(engine_dir, request);
    if generated.is_empty() {
        return BehaviorScaffold::failure(format!(
            "Could not read the behaviour template at {}",
            template_path(engine_dir).display()
        ));
    }
    if write_file(&source_path, generated.as_bytes()).is_err() {
        return BehaviorScaffold::failure(format!("Could not write {relative}"));
    }
    if !ensure_source_listed(root, &relative) {
        return BehaviorScaffold {
            ok: false,
            message: format!("Wrote {relative} but could not add it to CMakeLists.txt"),
            source: source_path,
        };
    }
    BehaviorScaffold {
        ok: true,
        message: relative,
        source: source_path,
    }
}
