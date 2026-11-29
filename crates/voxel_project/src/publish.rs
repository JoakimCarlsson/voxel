//! Publishing a project: the built game, named after the project, and the
//! assets it uses packed into one file, in a directory that runs on its own.
//!
//! A published game is its executable, a `project.voxel` beside it and
//! `assets.pak`. The engine finds the settings file beside the running
//! executable, mounts the pack it names as the asset root and starts in its
//! startup scene, so the directory starts from anywhere without arguments.
//!
//! What ships is chosen from the scenes: the project's `publish_scenes`, or
//! every scene when it lists none, the startup scene, whatever those refer to
//! through any chain of asset references, and the files and folders of
//! `publish_include` for assets a game only loads by path.

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::{Component, Path, PathBuf};

use voxel_document::{
    Guid, PackFile, ProjectSettings, Value, load_asset_meta, meta_path, parse_json, read_text_file,
    write_pack,
};

use crate::kind::{
    ANIMATION_EXTENSION, AUDIO_RESOURCE_EXTENSION, PARTICLES_EXTENSION, is_asset_path,
    is_ignored_directory, lowered_extension,
};
use crate::project::{
    BuildStep, SETTINGS_NAME, build_steps, compile_step, load_project, project_binary,
    save_project, settings_path,
};

/// The file of a published game that holds its assets.
const PACK_NAME: &str = "assets.pak";

/// The directory Cargo writes release builds into.
const RELEASE_DIRECTORY: &str = "release";

/// The directory Cargo writes debug builds into.
const DEBUG_DIRECTORY: &str = "debug";

/// What publishing a project wrote.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Published {
    /// The directory the game was published into.
    pub destination: PathBuf,
    /// The published game executable.
    pub executable: PathBuf,
    /// The files packed, sidecars included.
    pub files: usize,
    /// The bytes written: the executable and the pack.
    pub bytes: u64,
    /// What was asked for or referred to but is not in the project.
    pub warnings: Vec<String>,
}

/// The assets a published game ships.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PublishContent {
    /// The assets and their sidecars, as sorted paths relative to the asset
    /// root with forward slashes.
    pub files: Vec<String>,
    /// What was asked for or referred to but is not in the project.
    pub warnings: Vec<String>,
}

/// A path made absolute against the current directory, or as it is when there
/// is none.
fn absolute(path: &Path) -> PathBuf {
    std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Adds the assets of one directory and of every directory below it that is
/// not ignored, hidden or a link.
fn collect_assets(directory: &Path, relative: &str, files: &mut Vec<String>) {
    let Ok(listing) = fs::read_dir(directory) else {
        return;
    };
    for entry in listing.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let path = entry.path();
        let Ok(metadata) = fs::metadata(&path) else {
            continue;
        };
        let child = if relative.is_empty() {
            name.clone()
        } else {
            format!("{relative}/{name}")
        };
        if metadata.is_dir() {
            let is_link = entry.file_type().is_ok_and(|kind| kind.is_symlink());
            if !is_link && !is_ignored_directory(&name) {
                collect_assets(&path, &child, files);
            }
        } else if metadata.is_file() && is_asset_path(&path) {
            files.push(child);
        }
    }
}

/// Whether an asset is a JSON document that can refer to other assets.
fn is_document(relative: &str) -> bool {
    let extension = lowered_extension(Path::new(relative));
    matches!(extension.as_str(), ".scene" | ".prefab" | ".ui")
        || extension == AUDIO_RESOURCE_EXTENSION
        || extension == ANIMATION_EXTENSION
        || extension == PARTICLES_EXTENSION
}

/// Adds every asset reference in a JSON value: the identity and the last
/// known path of each object that has an `asset` text member.
fn collect_references(value: &Value, found: &mut Vec<(Guid, String)>) {
    match value {
        Value::Object(members) => {
            if let Some(asset) = value.find("asset").and_then(Value::as_str) {
                let id = Guid::from_text(asset).unwrap_or(Guid::NONE);
                let path = value.string_or_empty("path");
                if id.valid() || !path.is_empty() {
                    found.push((id, path.to_owned()));
                }
            }
            for (_, member) in members {
                collect_references(member, found);
            }
        }
        Value::Array(items) => {
            for item in items {
                collect_references(item, found);
            }
        }
        _ => {}
    }
}

/// A path as the asset listing writes it: forward slashes, no leading `./` and
/// no trailing slash.
fn listed(path: &str) -> String {
    let generic = path.trim().replace('\\', "/");
    generic
        .trim_start_matches("./")
        .trim_end_matches('/')
        .to_owned()
}

/// The assets a walk starts from: the scenes to ship, the startup scene and
/// the included files and folders. What names no asset becomes a warning.
fn starting_assets(
    all: &[String],
    settings: &ProjectSettings,
    warnings: &mut Vec<String>,
) -> Vec<String> {
    let mut start = Vec::new();
    let scenes: Vec<String> = if settings.publish_scenes.is_empty() {
        all.iter()
            .filter(|path| lowered_extension(Path::new(path)) == ".scene")
            .cloned()
            .collect()
    } else {
        settings
            .publish_scenes
            .iter()
            .map(|path| listed(path))
            .collect()
    };
    let startup = listed(&settings.startup_scene);
    for scene in scenes
        .into_iter()
        .chain((!startup.is_empty()).then_some(startup))
    {
        if all.contains(&scene) {
            start.push(scene);
        } else {
            warnings.push(format!("{scene} is not a scene of the project"));
        }
    }
    for entry in &settings.publish_include {
        let wanted = listed(entry);
        let before = start.len();
        start.extend(
            all.iter()
                .filter(|path| {
                    path.strip_prefix(wanted.as_str())
                        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
                })
                .cloned(),
        );
        if start.len() == before {
            warnings.push(format!("{entry} is included but matches no asset"));
        }
    }
    start
}

/// The files a published game ships: the scenes to ship, what they refer to
/// through any chain of asset references, and the included files and folders,
/// each with its sidecar. Ignored and hidden directories are skipped, as the
/// project tree skips them.
pub fn published_files(asset_root: &Path, settings: &ProjectSettings) -> PublishContent {
    let mut all = Vec::new();
    collect_assets(asset_root, "", &mut all);
    all.sort();
    let identities: HashMap<Guid, &str> = all
        .iter()
        .filter_map(|path| {
            let meta = load_asset_meta(&asset_root.join(path)).ok().flatten()?;
            Some((meta.id, path.as_str()))
        })
        .collect();
    let mut warnings = Vec::new();
    let mut pending = starting_assets(&all, settings, &mut warnings);
    let mut chosen = BTreeSet::new();
    while let Some(path) = pending.pop() {
        if !chosen.insert(path.clone()) || !is_document(&path) {
            continue;
        }
        let Ok(value) = read_text_file(&asset_root.join(&path)).and_then(|text| parse_json(&text))
        else {
            warnings.push(format!(
                "{path} could not be read, so what it refers to is not followed"
            ));
            continue;
        };
        let mut references = Vec::new();
        collect_references(&value, &mut references);
        for (id, last_known) in references {
            let target = identities.get(&id).copied().or_else(|| {
                all.iter()
                    .find(|known| **known == last_known)
                    .map(String::as_str)
            });
            match target {
                Some(target) => pending.push(target.to_owned()),
                None => warnings.push(format!(
                    "{path} refers to {}, which is not in the project",
                    if last_known.is_empty() {
                        id.to_text()
                    } else {
                        last_known
                    }
                )),
            }
        }
    }
    let mut files = Vec::with_capacity(chosen.len() * 2);
    for path in chosen {
        if meta_path(&asset_root.join(&path)).is_file() {
            files.push(format!("{path}.meta"));
        }
        files.push(path);
    }
    files.sort();
    warnings.sort();
    warnings.dedup();
    PublishContent { files, warnings }
}

/// The steps that build the game a publish ships: the project's build steps,
/// or for a debug publish one unoptimized compile that leaves the exported
/// schema, which belongs to the release build, alone.
pub fn publish_steps(root: &Path, settings: &ProjectSettings, debug: bool) -> Vec<BuildStep> {
    if debug {
        vec![compile_step(root, false)]
    } else {
        build_steps(root, settings)
    }
}

/// The built game a publish ships: the project's game executable, or for a
/// debug publish the same path with Cargo's `release` directory replaced by
/// `debug`.
///
/// # Errors
///
/// When the project names no game executable, and for a debug publish when
/// its path has no `release` directory to find the debug build beside.
fn publish_binary(root: &Path, settings: &ProjectSettings, debug: bool) -> Result<PathBuf, String> {
    let binary = project_binary(root, settings);
    if binary.as_os_str().is_empty() {
        return Err("This project names no game_executable".to_owned());
    }
    if !debug {
        return Ok(binary);
    }
    let parts: Vec<Component<'_>> = binary.components().collect();
    let release = parts
        .iter()
        .rposition(|part| part.as_os_str() == RELEASE_DIRECTORY)
        .ok_or_else(|| {
            format!(
                "{} is not in a release directory, so its debug build cannot be found",
                binary.display()
            )
        })?;
    Ok(parts
        .iter()
        .enumerate()
        .map(|(index, part)| {
            if index == release {
                Path::new(DEBUG_DIRECTORY).as_os_str()
            } else {
                part.as_os_str()
            }
        })
        .collect())
}

/// The file name of the published executable: the project's name with what a
/// file name cannot hold replaced, or the built binary's own name when nothing
/// is left, with the built binary's extension.
fn executable_name(product: &str, binary: &Path) -> String {
    let cleaned: String = product
        .chars()
        .map(|letter| {
            if letter.is_control()
                || matches!(letter, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
            {
                '_'
            } else {
                letter
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches(['.', ' ']);
    let stem = if trimmed.is_empty() {
        binary
            .file_stem()
            .map_or_else(String::new, |stem| stem.to_string_lossy().into_owned())
    } else {
        trimmed.to_owned()
    };
    match binary.extension() {
        Some(extension) => format!("{stem}.{}", extension.to_string_lossy()),
        None => stem,
    }
}

/// Checks that publishing into a directory cannot overwrite the project or put
/// a copy of the game among its assets.
///
/// # Errors
///
/// When the directory is the project root or holds it, or lies inside the
/// asset root other than below a hidden directory.
fn check_destination(root: &Path, asset_root: &Path, destination: &Path) -> Result<(), String> {
    if root.starts_with(destination) {
        return Err(format!(
            "{} holds the project itself",
            destination.display()
        ));
    }
    let Ok(inside) = destination.strip_prefix(asset_root) else {
        return Ok(());
    };
    let hidden = inside
        .components()
        .any(|part| part.as_os_str().to_string_lossy().starts_with('.'));
    if hidden {
        Ok(())
    } else {
        Err(format!(
            "{} is inside the project's assets; publish outside the asset root or below a hidden directory",
            destination.display()
        ))
    }
}

/// Checks that a directory is free to publish into: missing, empty, or holding
/// an earlier publish, whose executable name is returned.
///
/// # Errors
///
/// When the directory holds anything else.
fn check_reusable(destination: &Path) -> Result<Option<String>, String> {
    let empty = fs::read_dir(destination).map_or(true, |mut listing| listing.next().is_none());
    if empty {
        return Ok(None);
    }
    let earlier = load_project(destination);
    if settings_path(destination).is_file()
        && earlier.asset_root == PACK_NAME
        && destination.join(PACK_NAME).is_file()
    {
        Ok(Some(earlier.game_executable))
    } else {
        Err(format!(
            "{} is not empty and not an earlier publish",
            destination.display()
        ))
    }
}

/// Publishes a built project into a directory: the game executable named
/// after the project, `assets.pak` holding the assets [`published_files`]
/// chooses, and a `project.voxel` naming both, the startup scene and the
/// version. Publishing again into the same directory replaces the earlier
/// publish.
///
/// Only the asset kinds the project tree knows are packed; a file of another
/// kind that the game reads itself is not.
///
/// # Errors
///
/// When the project names no game executable or it is not built, when the
/// destination holds the project, lies among its assets or holds something
/// other than an earlier publish, and when a file cannot be read or written.
pub fn publish_project(
    root: &Path,
    settings: &ProjectSettings,
    destination: &Path,
    debug: bool,
) -> Result<Published, String> {
    let binary = publish_binary(root, settings, debug)?;
    if !binary.is_file() {
        return Err(format!(
            "{} does not exist; build the project first",
            binary.display()
        ));
    }
    let name = executable_name(&settings.name, &binary);
    if name == PACK_NAME || name == SETTINGS_NAME {
        return Err(format!("The game cannot be named {name}"));
    }
    let root = absolute(root);
    let asset_root = root.join(&settings.asset_root);
    let destination = absolute(destination);
    check_destination(&root, &asset_root, &destination)?;
    let earlier = check_reusable(&destination)?;
    fs::create_dir_all(&destination)
        .map_err(|problem| format!("Could not create {}: {problem}", destination.display()))?;
    if let Some(earlier) = earlier.filter(|earlier| *earlier != name && !earlier.is_empty())
        && Path::new(&earlier).components().count() == 1
    {
        let _ = fs::remove_file(destination.join(earlier));
    }

    let executable = destination.join(&name);
    let copied = fs::copy(&binary, &executable).map_err(|problem| {
        format!(
            "Could not copy {} to {}: {problem}",
            binary.display(),
            executable.display()
        )
    })?;
    let content = published_files(&asset_root, settings);
    let packed: Vec<PackFile> = content
        .files
        .iter()
        .map(|relative| PackFile {
            relative: relative.clone(),
            source: asset_root.join(relative),
        })
        .collect();
    let pack_size = write_pack(&destination.join(PACK_NAME), &packed)?;
    let shipped = ProjectSettings {
        asset_root: PACK_NAME.to_owned(),
        game_executable: name,
        game_arguments: String::new(),
        publish_scenes: Vec::new(),
        publish_include: Vec::new(),
        ..settings.clone()
    };
    if !save_project(&destination, &shipped) {
        return Err(format!(
            "Could not write {}",
            settings_path(&destination).display()
        ));
    }
    Ok(Published {
        destination,
        executable,
        files: content.files.len(),
        bytes: copied + pack_size,
        warnings: content.warnings,
    })
}
