//! The document call: one entry point over the authored data, selected by an
//! operation code.
//!
//! The request is a byte stream in the layout of `document_layout` and `wire`,
//! the answer is written into a caller-owned buffer, and a failure is a message
//! the caller raises as `std::runtime_error`.

#![allow(
    unsafe_code,
    reason = "this module is where the caller's raw pointers become slices"
)]

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::slice;

use voxel_document::{
    AssetMeta, AudioPolicy, AudioResource, ClipAsset, EntityAsset, FormatKind, GameSchema, Guid,
    ParticleEffect, SceneAsset, SchemaSet, duplicate_asset, ensure_asset_meta, executable_identity,
    load_asset_meta, move_asset, parse_json, read_audio_text, read_clip_text, read_entity_text,
    read_game_schema, read_particle_text, read_project_text, read_scene_text, read_text_file,
    recover_asset_moves, replace_file, save_asset_meta, scan_assets, validate_audio, validate_clip,
    validate_document, validate_particle, write_audio_text, write_clip_text, write_entity_text,
    write_file, write_game_schema, write_json, write_particle_text, write_project_text,
    write_scene_text,
};

use super::buffer::Buffer;
use super::document_layout::{
    get_audio, get_clip, get_document, get_entity_asset, get_game_schema, get_instance, get_json,
    get_particle, get_project, get_scene, get_schemas, put_audio, put_clip, put_diagnostics,
    put_document, put_entity_asset, put_game_schema, put_json, put_particle, put_project,
    put_scene, put_strings,
};
use super::status::Status;
use super::wire::{Reader, Writer};

/// Parses JSON text into the layout of a JSON value.
const OP_JSON_PARSE: u32 = 0;
/// Writes a JSON value as indented text.
const OP_JSON_WRITE: u32 = 1;
/// Parses the text of an asset file.
const OP_READ_TEXT: u32 = 2;
/// Serialises an asset file to text.
const OP_WRITE_TEXT: u32 = 3;
/// Loads an asset file with its sidecar identity.
const OP_LOAD: u32 = 4;
/// Saves an asset file and its sidecar.
const OP_SAVE: u32 = 5;
/// Inserts a fragment under a parent with fresh identifiers.
const OP_INSERT: u32 = 6;
/// Applies a prefab instance's overrides to its prefab's entities.
const OP_EFFECTIVE: u32 = 7;
/// Checks a document against component schemas.
const OP_VALIDATE: u32 = 8;
/// Writes a file.
const OP_WRITE_FILE: u32 = 10;
/// Replaces a file atomically.
const OP_REPLACE_FILE: u32 = 11;
/// Reads an asset's sidecar.
const OP_META_LOAD: u32 = 12;
/// Writes an asset's sidecar.
const OP_META_SAVE: u32 = 13;
/// Reads an asset's sidecar, creating it when absent.
const OP_META_ENSURE: u32 = 14;
/// Scans a project for assets.
const OP_SCAN: u32 = 15;
/// Moves an asset and its sidecar.
const OP_MOVE: u32 = 16;
/// Copies an asset under a new identity.
const OP_DUPLICATE: u32 = 17;
/// Finishes interrupted asset moves.
const OP_RECOVER: u32 = 18;
/// Lists the problems of a clip or audio resource.
const OP_VALIDATE_ASSET: u32 = 19;
/// Parses a game schema.
const OP_SCHEMA_READ: u32 = 20;
/// Serialises a game schema.
const OP_SCHEMA_WRITE: u32 = 21;
/// Digests component types.
const OP_FINGERPRINT: u32 = 22;
/// Digests an executable's size and modification time.
const OP_EXECUTABLE_IDENTITY: u32 = 23;

/// Parses a project file.
const OP_PROJECT_READ: u32 = 24;
/// Serialises a project file.
const OP_PROJECT_WRITE: u32 = 25;

/// The wire code of a clip file.
const KIND_CLIP: u8 = 3;
/// The wire code of an audio resource file.
const KIND_AUDIO: u8 = 4;
/// The wire code of a particle effect file.
const KIND_PARTICLES: u8 = 5;

/// A path from the request; empty means none.
fn optional_path(text: &str) -> Option<&Path> {
    (!text.is_empty()).then(|| Path::new(text))
}

/// The text of a request's document, which must be UTF-8.
fn document_text<'a>(input: &mut Reader<'a>) -> Result<&'a str, String> {
    let bytes = input.bytes()?;
    std::str::from_utf8(bytes)
        .map_err(|problem| format!("json at byte {}: invalid UTF-8", problem.valid_up_to()))
}

/// Appends a sidecar identity and audio policy.
fn put_meta(out: &mut Writer, meta: &AssetMeta) {
    out.guid(meta.id);
    out.u8(meta.audio_policy as u8);
}

/// A file of one of the asset formats.
enum Asset {
    /// A `.scene` file.
    Scene(Box<SceneAsset>),
    /// A `.prefab` or `.ui` file.
    Entities(FormatKind, EntityAsset),
    /// A `.anim` file.
    Clip(ClipAsset),
    /// A `.audio` file.
    Audio(AudioResource),
    /// A `.particles` file.
    Particles(Box<ParticleEffect>),
}

impl Asset {
    /// Parses the text of a file of the format a wire code names.
    fn parse(code: u8, text: &str) -> Result<Self, String> {
        match code {
            KIND_CLIP => read_clip_text(text).map(Self::Clip),
            KIND_AUDIO => read_audio_text(text).map(Self::Audio),
            KIND_PARTICLES => {
                read_particle_text(text).map(|effect| Self::Particles(Box::new(effect)))
            }
            _ => match FormatKind::from_code(code) {
                Some(FormatKind::Scene) => {
                    read_scene_text(text).map(|scene| Self::Scene(Box::new(scene)))
                }
                Some(kind) => read_entity_text(kind, text).map(|asset| Self::Entities(kind, asset)),
                None => Err(format!("unknown asset format {code}")),
            },
        }
    }

    /// Reads an asset of the format a wire code names from a request.
    fn get(code: u8, input: &mut Reader<'_>) -> Result<Self, String> {
        match code {
            KIND_CLIP => get_clip(input).map(Self::Clip),
            KIND_AUDIO => get_audio(input).map(Self::Audio),
            KIND_PARTICLES => get_particle(input).map(|effect| Self::Particles(Box::new(effect))),
            _ => match FormatKind::from_code(code) {
                Some(FormatKind::Scene) => {
                    get_scene(input).map(|scene| Self::Scene(Box::new(scene)))
                }
                Some(kind) => get_entity_asset(input).map(|asset| Self::Entities(kind, asset)),
                None => Err(format!("unknown asset format {code}")),
            },
        }
    }

    /// Appends the asset to an answer.
    fn put(&self, out: &mut Writer) -> Result<(), String> {
        match self {
            Self::Scene(scene) => put_scene(out, scene),
            Self::Entities(_, asset) => put_entity_asset(out, asset),
            Self::Clip(clip) => put_clip(out, clip),
            Self::Audio(audio) => put_audio(out, audio),
            Self::Particles(effect) => put_particle(out, effect),
        }
    }

    /// The file text of the asset.
    fn text(&self) -> String {
        match self {
            Self::Scene(scene) => write_scene_text(scene),
            Self::Entities(kind, asset) => write_entity_text(*kind, asset),
            Self::Clip(clip) => write_clip_text(clip),
            Self::Audio(audio) => write_audio_text(audio),
            Self::Particles(effect) => write_particle_text(effect),
        }
    }

    /// The identity from the sidecar.
    const fn id(&self) -> Guid {
        match self {
            Self::Scene(scene) => scene.id,
            Self::Entities(_, asset) => asset.id,
            Self::Clip(clip) => clip.id,
            Self::Audio(audio) => audio.id,
            Self::Particles(effect) => effect.id,
        }
    }

    /// Sets the identity.
    const fn set_id(&mut self, id: Guid) {
        match self {
            Self::Scene(scene) => scene.id = id,
            Self::Entities(_, asset) => asset.id = id,
            Self::Clip(clip) => clip.id = id,
            Self::Audio(audio) => audio.id = id,
            Self::Particles(effect) => effect.id = id,
        }
    }
}

/// Runs one operation over its request.
fn dispatch(op: u32, request: &[u8]) -> Result<Vec<u8>, String> {
    let mut input = Reader::new(request);
    let mut out = Writer::default();
    match op {
        OP_JSON_PARSE => put_json(&mut out, &parse_json(document_text(&mut input)?)?)?,
        OP_JSON_WRITE => out
            .bytes
            .extend_from_slice(write_json(&get_json(&mut input)?).as_bytes()),
        OP_READ_TEXT => {
            let code = input.u8()?;
            Asset::parse(code, document_text(&mut input)?)?.put(&mut out)?;
        }
        OP_WRITE_TEXT => {
            let code = input.u8()?;
            out.bytes
                .extend_from_slice(Asset::get(code, &mut input)?.text().as_bytes());
        }
        OP_LOAD => {
            let code = input.u8()?;
            let path = input.str()?;
            let text = read_text_file(Path::new(&path))?;
            let mut asset = Asset::parse(code, &text)?;
            asset.set_id(load_asset_meta(Path::new(&path))?.map_or(Guid::NONE, |meta| meta.id));
            if let Asset::Clip(clip) = &mut asset
                && clip.name.is_empty()
            {
                clip.name = Path::new(&path)
                    .file_stem()
                    .map_or_else(String::new, |stem| stem.to_string_lossy().into_owned());
            }
            asset.put(&mut out)?;
        }
        OP_SAVE => {
            let code = input.u8()?;
            let asset = Asset::get(code, &mut input)?;
            let path = input.str()?;
            let backup = input.str()?;
            replace_file(
                Path::new(&path),
                asset.text().as_bytes(),
                optional_path(&backup),
            )?;
            let stored = if asset.id().valid() {
                save_asset_meta(
                    Path::new(&path),
                    &AssetMeta {
                        id: asset.id(),
                        audio_policy: AudioPolicy::Automatic,
                    },
                    false,
                )?;
                asset.id()
            } else {
                ensure_asset_meta(Path::new(&path), false)?.id
            };
            out.guid(stored);
        }
        OP_INSERT => {
            let mut document = get_document(&mut input)?;
            let fragment = get_document(&mut input)?;
            let parent = input.guid()?;
            let roots = document.insert_fragment(&fragment, parent);
            put_document(&mut out, &document)?;
            out.len(roots.len())?;
            for root in roots {
                out.guid(root);
            }
        }
        OP_EFFECTIVE => {
            let document = get_document(&mut input)?;
            let instance = get_instance(&mut input)?;
            put_document(&mut out, &document.effective_document(&instance))?;
        }
        OP_VALIDATE => {
            let document = get_document(&mut input)?;
            let schemas = SchemaSet {
                types: get_schemas(&mut input)?,
            };
            put_diagnostics(&mut out, &validate_document(&document, &schemas))?;
        }
        OP_WRITE_FILE => {
            let path = input.str()?;
            write_file(Path::new(&path), input.bytes()?)?;
        }
        OP_REPLACE_FILE => {
            let path = input.str()?;
            let content = input.bytes()?;
            let backup = input.str()?;
            replace_file(Path::new(&path), content, optional_path(&backup))?;
        }
        OP_META_LOAD => match load_asset_meta(Path::new(&input.str()?))? {
            Some(meta) => {
                out.bool(true);
                put_meta(&mut out, &meta);
            }
            None => out.bool(false),
        },
        OP_META_SAVE => {
            let path = input.str()?;
            let id = input.guid()?;
            let code = input.u8()?;
            let audio_policy = AudioPolicy::from_code(code)
                .ok_or_else(|| format!("unknown audio policy {code}"))?;
            let is_audio = input.bool()?;
            save_asset_meta(Path::new(&path), &AssetMeta { id, audio_policy }, is_audio)?;
        }
        OP_META_ENSURE => {
            let path = input.str()?;
            let is_audio = input.bool()?;
            put_meta(&mut out, &ensure_asset_meta(Path::new(&path), is_audio)?);
        }
        OP_SCAN => {
            let root = input.str()?;
            let count = input.count()?;
            let mut extensions = Vec::with_capacity(count);
            for _ in 0..count {
                extensions.push(input.str()?);
            }
            let scan = scan_assets(Path::new(&root), &extensions);
            out.len(scan.entries.len())?;
            for entry in &scan.entries {
                out.guid(entry.id);
                out.str(&entry.relative)?;
            }
            out.len(scan.duplicates.len())?;
            for duplicate in &scan.duplicates {
                out.str(duplicate)?;
            }
        }
        OP_MOVE => {
            let from = input.str()?;
            let to = input.str()?;
            let journal = input.str()?;
            move_asset(Path::new(&from), Path::new(&to), optional_path(&journal))?;
        }
        OP_DUPLICATE => {
            let from = input.str()?;
            let to = input.str()?;
            let is_audio = input.bool()?;
            out.guid(duplicate_asset(Path::new(&from), Path::new(&to), is_audio)?);
        }
        OP_RECOVER => recover_asset_moves(Path::new(&input.str()?)),
        OP_VALIDATE_ASSET => {
            let code = input.u8()?;
            let problems = match Asset::get(code, &mut input)? {
                Asset::Clip(clip) => validate_clip(&clip),
                Asset::Audio(audio) => validate_audio(&audio),
                Asset::Particles(effect) => validate_particle(&effect),
                Asset::Scene(_) | Asset::Entities(..) => {
                    return Err(format!("asset format {code} has no validation"));
                }
            };
            put_strings(&mut out, &problems)?;
        }
        OP_SCHEMA_READ => {
            put_game_schema(&mut out, &read_game_schema(document_text(&mut input)?)?)?
        }
        OP_SCHEMA_WRITE => {
            let schema: GameSchema = get_game_schema(&mut input)?;
            out.bytes
                .extend_from_slice(write_game_schema(&schema).as_bytes());
        }
        OP_FINGERPRINT => {
            let set = SchemaSet {
                types: get_schemas(&mut input)?,
            };
            out.bytes.extend_from_slice(set.fingerprint().as_bytes());
        }
        OP_EXECUTABLE_IDENTITY => out
            .bytes
            .extend_from_slice(executable_identity(Path::new(&input.str()?)).as_bytes()),
        OP_PROJECT_READ => {
            let directory = input.str()?;
            let settings = read_project_text(input.bytes()?, &directory);
            put_project(&mut out, &settings)?;
        }
        OP_PROJECT_WRITE => {
            let settings = get_project(&mut input)?;
            out.bytes
                .extend_from_slice(write_project_text(&settings).as_bytes());
        }
        _ => return Err(format!("unknown document operation {op}")),
    }
    if !input.finished() {
        return Err("document request has trailing bytes".to_owned());
    }
    Ok(out.bytes)
}

/// Runs a document operation.
///
/// Returns a [`Status`] as an `int32_t`. On `Ok`, `output.length` is the number
/// of bytes written. On `BufferTooSmall`, `output.length` is the number needed
/// and the caller repeats the call with a buffer that large; every operation
/// with side effects answers in at most a few bytes, so a caller that starts
/// with a buffer of 64 bytes or more never repeats one. On any other status,
/// `message` holds a UTF-8 description, truncated to its capacity, and
/// `message.length` is its full length.
///
/// # Safety
///
/// - `input` must be valid for reads of `length` bytes, or `length` must be
///   zero, in which case `input` may be null.
/// - `output` and `message` must point to valid `Buffer` values whose `data` is
///   valid for writes of `capacity` bytes, or whose `capacity` is zero.
/// - None of the memory may be accessed by another thread during the call, and
///   the buffers must not overlap `input` or each other.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_document_call(
    op: u32,
    input: *const u8,
    length: usize,
    output: *mut Buffer,
    message: *mut Buffer,
) -> i32 {
    // SAFETY: the caller guarantees both pointers are valid and unaliased.
    let (Some(output), Some(message)) = (unsafe { output.as_mut() }, unsafe { message.as_mut() })
    else {
        return Status::Internal as i32;
    };
    let request: &[u8] = if length == 0 {
        &[]
    } else if input.is_null() {
        // SAFETY: the caller guarantees `message` is writable for its capacity.
        return unsafe { fail(message, Status::Internal, "document input pointer is null") };
    } else {
        // SAFETY: the caller guarantees `input` is readable for `length` bytes.
        unsafe { slice::from_raw_parts(input, length) }
    };
    match catch_unwind(AssertUnwindSafe(|| dispatch(op, request))) {
        Ok(Ok(answer)) => {
            // SAFETY: the caller guarantees `output` is writable for its capacity.
            if unsafe { output.fill(&answer) } {
                Status::Ok as i32
            } else {
                Status::BufferTooSmall as i32
            }
        }
        // SAFETY: the caller guarantees `message` is writable for its capacity.
        Ok(Err(text)) => unsafe { fail(message, Status::Runtime, &text) },
        // SAFETY: the caller guarantees `message` is writable for its capacity.
        Err(_) => unsafe { fail(message, Status::Internal, "document call panicked") },
    }
}

/// Reports a failure: writes its message, truncated, and returns its status.
///
/// # Safety
///
/// `message` must satisfy the contract of [`Buffer::fill`].
unsafe fn fail(message: &mut Buffer, status: Status, text: &str) -> i32 {
    // SAFETY: the caller guarantees `message` is writable for its capacity.
    unsafe { message.fill(text.as_bytes()) };
    status as i32
}
