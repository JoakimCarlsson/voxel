//! The library: loading, caching, forgetting, references and hooks.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use voxel_assets::{AssetLibrary, ParticleEvent, VoxModel};
use voxel_audio::{Format, Tone, tone};
use voxel_document::{
    AssetReference, AudioResource, ClipAsset, EntityAsset, FormatKind, Guid, ParticleEffect,
    PrefabInstanceRecord, ensure_asset_meta, write_clip_text, write_entity_text,
    write_particle_text,
};

use crate::bytes::{Bytes, put_palette_ramp, put_size, put_voxels, wrap_default};

/// Distinguishes the directories of tests that run at the same time.
static NEXT_DIRECTORY: AtomicU64 = AtomicU64::new(0);

/// A directory under the cargo target directory that is removed when dropped.
struct Project {
    /// The directory.
    path: PathBuf,
}

impl Project {
    /// Creates an empty project directory.
    fn new(label: &str) -> Self {
        let serial = NEXT_DIRECTORY.fetch_add(1, Ordering::SeqCst);
        let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
            "voxel-assets-{label}-{}-{serial}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&path);
        let _ = fs::create_dir_all(&path);
        Self { path }
    }

    /// Writes a file under the project and gives it a sidecar; returns the identity.
    fn write(&self, relative: &str, content: &[u8]) -> Result<Guid, String> {
        let file = self.path.join(relative);
        fs::write(&file, content).map_err(|error| error.to_string())?;
        Ok(ensure_asset_meta(&file, false)?.id)
    }
}

impl Drop for Project {
    /// Removes the directory.
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

/// A file of one 2x2x2 model with a single voxel.
fn small_vox() -> Bytes {
    let mut children = Bytes::new();
    put_size(&mut children, [2, 2, 2]);
    put_voxels(&mut children, &[[0, 0, 0, 3]]);
    put_palette_ramp(&mut children);
    wrap_default(&children)
}

/// A reference to an asset by identity.
fn reference(id: Guid) -> AssetReference {
    AssetReference {
        asset: id,
        last_known_path: String::new(),
    }
}

/// A mono 16-bit PCM WAV file of a tone.
fn wav_bytes(frames: u32, rate: u32) -> Bytes {
    let data = frames * 2;
    let mut file = Bytes::new();
    file.extend_from_slice(b"RIFF");
    file.extend_from_slice(&(36 + data).to_le_bytes());
    file.extend_from_slice(b"WAVEfmt ");
    file.extend_from_slice(&16_u32.to_le_bytes());
    file.extend_from_slice(&1_u16.to_le_bytes());
    file.extend_from_slice(&1_u16.to_le_bytes());
    file.extend_from_slice(&rate.to_le_bytes());
    file.extend_from_slice(&(rate * 2).to_le_bytes());
    file.extend_from_slice(&2_u16.to_le_bytes());
    file.extend_from_slice(&16_u16.to_le_bytes());
    file.extend_from_slice(b"data");
    file.extend_from_slice(&data.to_le_bytes());
    file.resize(file.len() + data as usize, 0);
    file
}

/// A model loads once, resolves by identity, and is dropped by `forget`.
#[test]
fn vox_models_cache_resolve_and_forget() -> Result<(), String> {
    let project = Project::new("vox");
    let id = project.write("crate.vox", &small_vox())?;
    let mut library = AssetLibrary::new(project.path.clone());

    let first = library.vox_model("crate.vox")?;
    let second = library.vox_model("\\crate.vox")?;
    assert!(Arc::ptr_eq(&first, &second));
    assert_eq!(library.resolve(&reference(id))?, "crate.vox");
    let by_reference = library.vox_model_of(&reference(id))?;
    assert!(Arc::ptr_eq(&first, &by_reference));

    library.forget("crate.vox");
    let reloaded = library.vox_model("crate.vox")?;
    assert!(!Arc::ptr_eq(&first, &reloaded));
    assert_eq!(*first, *reloaded);

    library.clear();
    assert!(!Arc::ptr_eq(&reloaded, &library.vox_model("crate.vox")?));
    Ok(())
}

/// Unknown references, escaping paths and missing files fail with a description.
#[test]
fn failures_describe_themselves() -> Result<(), String> {
    let project = Project::new("failures");
    let mut library = AssetLibrary::new(project.path.clone());
    assert!(library.vox_model("../outside.vox").is_err());
    assert!(library.vox_model("").is_err());
    assert!(library.vox_model("missing.vox").is_err());
    assert!(library.resolve(&AssetReference::default()).is_err());
    let unknown = AssetReference {
        asset: Guid::generate(),
        last_known_path: "old/place.vox".to_owned(),
    };
    let message = library.resolve(&unknown).err().ok_or("resolved")?;
    assert!(message.contains("old/place.vox"));
    library.forget("../outside.vox");
    Ok(())
}

/// Added models need no disk, and the object lookup and bounds follow them.
#[test]
fn added_models_select_objects_and_measure_bounds() -> Result<(), String> {
    let project = Project::new("added");
    let mut library = AssetLibrary::new(project.path.clone());
    let model = VoxModel::read(&small_vox())?;
    library.add_vox_model("virtual/box.vox", model)?;
    let cached = library.vox_model("virtual/box.vox")?;
    assert_eq!(cached.objects().len(), 1);

    let id = Guid::generate();
    library.index_mut().add(id, "virtual/box.vox".to_owned());
    let bounds = library.vox_local_bounds(&reference(id), "")?;
    assert!((bounds.max.x - 0.2).abs() < 1e-5);
    assert!(library.vox_local_bounds(&reference(id), "absent").is_err());
    let grid = library.vox_grid(&reference(id), "", voxel_math::Vec3::new(0.0, 0.0, 0.0))?;
    assert_eq!(grid.cells().iter().filter(|cell| **cell == 3).count(), 1);
    Ok(())
}

/// A prefab loads with the prefabs it instances; one that instances itself fails.
#[test]
fn prefabs_load_instances_and_reject_cycles() -> Result<(), String> {
    let project = Project::new("prefab");
    let leaf = EntityAsset::default();
    let leaf_id = project.write(
        "leaf.prefab",
        write_entity_text(FormatKind::Prefab, &leaf).as_bytes(),
    )?;
    let mut parent = EntityAsset::default();
    parent.content.instances.push(PrefabInstanceRecord {
        id: Guid::generate(),
        prefab: reference(leaf_id),
        ..PrefabInstanceRecord::default()
    });
    let parent_id = project.write(
        "parent.prefab",
        write_entity_text(FormatKind::Prefab, &parent).as_bytes(),
    )?;
    let mut library = AssetLibrary::new(project.path.clone());
    let loaded = library.prefab("parent.prefab")?;
    assert_eq!(loaded.id, parent_id);
    assert_eq!(loaded.content.instances.len(), 1);
    assert!(Arc::ptr_eq(
        &library.prefab_of(&reference(leaf_id))?,
        &library.prefab("leaf.prefab")?
    ));

    let mut looping = EntityAsset::default();
    let loop_id = Guid::generate();
    looping.content.instances.push(PrefabInstanceRecord {
        id: Guid::generate(),
        prefab: reference(loop_id),
        ..PrefabInstanceRecord::default()
    });
    let file = project.path.join("loop.prefab");
    fs::write(&file, write_entity_text(FormatKind::Prefab, &looping))
        .map_err(|error| error.to_string())?;
    voxel_document::save_asset_meta(
        &file,
        &voxel_document::AssetMeta {
            id: loop_id,
            audio_policy: voxel_document::AudioPolicy::Automatic,
        },
        false,
    )?;
    library.rescan();
    let message = library.prefab("loop.prefab").err().ok_or("loaded")?;
    assert!(message.contains("instances itself"));
    assert!(library.prefab("loop.prefab").is_err());
    Ok(())
}

/// Audio information comes from the header, and a decoded clip supplies its own.
#[test]
fn audio_clips_and_their_information() -> Result<(), String> {
    let project = Project::new("audio");
    project.write("beep.wav", &wav_bytes(4410, 44100))?;
    project.write("notes.txt", b"not audio")?;
    let mut library = AssetLibrary::new(project.path.clone());

    let info = library.audio_clip_info("beep.wav")?;
    assert_eq!(info.frames, 4410);
    assert_eq!(info.sample_rate, 44100);
    assert_eq!(info.format, Format::Wav);
    let clip = library.audio_clip("beep.wav")?;
    assert_eq!(clip.frames(), 4410);
    assert!(Arc::ptr_eq(&clip, &library.audio_clip("beep.wav")?));
    assert!(library.audio_clip("notes.txt").is_err());
    assert!(library.audio_clip_info("notes.txt").is_err());

    let synthesized = tone(&Tone {
        frequency_hz: 440.0,
        seconds: 0.5,
        sample_rate: 8000,
        channels: 1,
    });
    library.add_audio_clip("made.wav", synthesized)?;
    assert_eq!(library.audio_clip_info("made.wav")?.frames, 4000);
    library.forget("made.wav");
    assert!(library.audio_clip_info("made.wav").is_err());
    Ok(())
}

/// Animation clips take their name from the file, and added assets enter the index.
#[test]
fn clips_and_resources_are_indexed() -> Result<(), String> {
    let project = Project::new("clips");
    let id = project.write(
        "spin.anim",
        write_clip_text(&ClipAsset::default()).as_bytes(),
    )?;
    let mut library = AssetLibrary::new(project.path.clone());
    let clip = library.animation_clip("spin.anim")?;
    assert_eq!(clip.name, "spin");
    assert_eq!(clip.id, id);
    assert!(Arc::ptr_eq(
        &clip,
        &library.animation_clip_of(&reference(id))?
    ));

    let resource = AudioResource {
        id: Guid::generate(),
        ..AudioResource::default()
    };
    let resource_id = resource.id;
    library.add_audio_resource("sounds/step.audio", resource)?;
    assert_eq!(
        library.resolve(&reference(resource_id))?,
        "sounds/step.audio"
    );
    assert_eq!(
        library.audio_resource_of(&reference(resource_id))?.id,
        resource_id
    );

    let named = ClipAsset {
        id: Guid::generate(),
        ..ClipAsset::default()
    };
    let named_id = named.id;
    library.add_animation_clip("anim/walk.anim", named)?;
    assert_eq!(library.resolve(&reference(named_id))?, "anim/walk.anim");

    let prefab = EntityAsset {
        id: Guid::generate(),
        ..EntityAsset::default()
    };
    let prefab_id = prefab.id;
    library.add_prefab("things/door.prefab", prefab)?;
    assert_eq!(
        library.resolve(&reference(prefab_id))?,
        "things/door.prefab"
    );
    assert!(library.prefab_of(&reference(prefab_id)).is_ok());
    Ok(())
}

/// The particle hook sees loads, additions, forgets and clears.
#[test]
fn particle_effects_notify_the_hook() -> Result<(), String> {
    let project = Project::new("particles");
    let id = project.write(
        "smoke.particles",
        write_particle_text(&ParticleEffect::default()).as_bytes(),
    )?;
    let mut library = AssetLibrary::new(project.path.clone());
    let events: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&events);
    library.set_particle_hook(Some(Box::new(move |event| {
        if let Ok(mut log) = sink.lock() {
            log.push(match event {
                ParticleEvent::Loaded { path, .. } => format!("loaded {path}"),
                ParticleEvent::Forgotten { path } => format!("forgotten {path}"),
            });
        }
    })));

    let effect = library.particle_effect("smoke.particles")?;
    assert_eq!(effect.id, id);
    library.particle_effect("smoke.particles")?;
    library.add_particle_effect("fx/spark.particles", ParticleEffect::default())?;
    library.forget("smoke.particles");
    library.clear();

    let log = events.lock().map_err(|error| error.to_string())?.clone();
    assert_eq!(log[0], "loaded smoke.particles");
    assert_eq!(log[1], "loaded fx/spark.particles");
    assert_eq!(log[2], "forgotten smoke.particles");
    assert_eq!(log[3], "forgotten fx/spark.particles");
    assert_eq!(log.len(), 4);
    Ok(())
}
