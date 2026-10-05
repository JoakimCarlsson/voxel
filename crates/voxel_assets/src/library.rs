//! The asset library: loads and caches the assets of a project directory.

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use voxel_audio::{Clip, ClipInfo};
use voxel_document::{
    AssetReference, AudioResource, ClipAsset, EntityAsset, FormatKind, Guid, ParticleEffect,
    load_asset_meta, read_audio_text, read_clip_text, read_entity_text, read_particle_text,
    read_text_file,
};
use voxel_grid::Grid;
use voxel_math::{Aabb, Vec3};
use voxel_project::{AssetCache, AssetIndex, AssetKind, normalize_key, resolve_reference};

use crate::audio::{load_clip, read_clip_info};
use crate::store::Store;
use crate::vox::{VoxModel, VoxObject, local_bounds};

/// What happened to a particle effect the library holds.
#[derive(Clone, Copy, Debug)]
pub enum ParticleEvent<'a> {
    /// An effect was loaded from disk or added under a path.
    Loaded {
        /// The normalised path relative to the root.
        path: &'a str,
        /// The effect as authored.
        effect: &'a Arc<ParticleEffect>,
    },
    /// The effect under a path was dropped.
    Forgotten {
        /// The normalised path relative to the root.
        path: &'a str,
    },
}

/// A callback told of every particle effect the library gains or loses, so a
/// host can keep a runtime form of each effect beside the authored one.
pub type ParticleHook = Box<dyn FnMut(ParticleEvent<'_>) + Send>;

/// Loads and caches the assets of a project directory.
pub struct AssetLibrary {
    /// The identities of the assets under the root.
    index: AssetIndex,
    /// Which asset of which kind is cached in which slot.
    cache: AssetCache,
    /// The loaded vox models.
    vox_models: Store<VoxModel>,
    /// The loaded prefab and interface documents.
    prefabs: Store<EntityAsset>,
    /// The decoded audio clips.
    audio_clips: Store<Clip>,
    /// The loaded audio resources.
    audio_resources: Store<AudioResource>,
    /// The loaded animation clips.
    animation_clips: Store<ClipAsset>,
    /// The loaded particle effects.
    particle_effects: Store<ParticleEffect>,
    /// The read audio clip information.
    audio_infos: Store<ClipInfo>,
    /// Told of every particle effect gained or lost.
    particle_hook: Option<ParticleHook>,
}

impl fmt::Debug for AssetLibrary {
    /// Names the root; the stores hold too much to print.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("AssetLibrary")
            .field("root", &self.index.root())
            .finish_non_exhaustive()
    }
}

/// The cache key of a path.
fn key_of(path: &str) -> Result<String, String> {
    normalize_key(path).map_err(|error| error.to_string())
}

/// The slot an asset of a kind has under a key, giving it one when it has none.
fn claim(cache: &mut AssetCache, kind: AssetKind, key: &str) -> Result<u32, String> {
    cache
        .claim(kind, key)
        .ok_or_else(|| "asset cache gave no slot".to_owned())
}

/// Returns the cached asset of a kind, loading it from `file` on a miss.
fn cached<T>(
    cache: &mut AssetCache,
    store: &mut Store<T>,
    kind: AssetKind,
    key: &str,
    file: &Path,
    load: impl FnOnce(&Path) -> Result<T, String>,
) -> Result<Arc<T>, String> {
    if let Some(found) = cache.find(kind, key).and_then(|slot| store.get(slot)) {
        return Ok(found);
    }
    let loaded = load(file)?;
    let slot = claim(cache, kind, key)?;
    Ok(store.put(slot, key, loaded))
}

/// Reads a document's text and the identity of its sidecar, unset when it has
/// none.
fn read_document(path: &Path) -> Result<(String, Guid), String> {
    let text = read_text_file(path)?;
    let id = load_asset_meta(path)?.map_or(Guid::NONE, |meta| meta.id);
    Ok((text, id))
}

/// Loads a prefab or interface document.
fn load_entity_asset(path: &Path, kind: FormatKind) -> Result<EntityAsset, String> {
    let (text, id) = read_document(path)?;
    let mut asset = read_entity_text(kind, &text)?;
    asset.id = id;
    Ok(asset)
}

/// Loads an animation clip, naming it after the file when it has no name.
fn load_animation_clip(path: &Path) -> Result<ClipAsset, String> {
    let (text, id) = read_document(path)?;
    let mut asset = read_clip_text(&text)?;
    asset.id = id;
    if asset.name.is_empty() {
        asset.name = path
            .file_stem()
            .map_or_else(String::new, |stem| stem.to_string_lossy().into_owned());
    }
    Ok(asset)
}

/// Loads an audio resource document.
fn load_audio_resource(path: &Path) -> Result<AudioResource, String> {
    let (text, id) = read_document(path)?;
    let mut asset = read_audio_text(&text)?;
    asset.id = id;
    Ok(asset)
}

/// Loads a particle effect document.
fn load_particle_effect(path: &Path) -> Result<ParticleEffect, String> {
    let (text, id) = read_document(path)?;
    let mut asset = read_particle_text(&text)?;
    asset.id = id;
    Ok(asset)
}

impl AssetLibrary {
    /// Creates a library over an asset root and scans it.
    pub fn new(root: PathBuf) -> Self {
        let mut index = AssetIndex::new();
        index.set_root(root);
        index.scan();
        Self {
            index,
            cache: AssetCache::new(),
            vox_models: Store::default(),
            prefabs: Store::default(),
            audio_clips: Store::default(),
            audio_resources: Store::default(),
            animation_clips: Store::default(),
            particle_effects: Store::default(),
            audio_infos: Store::default(),
            particle_hook: None,
        }
    }

    /// The asset root.
    pub fn root(&self) -> &Path {
        self.index.root()
    }

    /// The asset index.
    pub fn index(&self) -> &AssetIndex {
        &self.index
    }

    /// The asset index, for modification.
    pub fn index_mut(&mut self) -> &mut AssetIndex {
        &mut self.index
    }

    /// Rescans the root and rebuilds the index.
    pub fn rescan(&mut self) {
        self.index.scan();
    }

    /// Sets the callback told of every particle effect the library gains or
    /// loses, replacing the previous one.
    pub fn set_particle_hook(&mut self, hook: Option<ParticleHook>) {
        self.particle_hook = hook;
    }

    /// Tells the particle hook about an effect.
    fn announce_particle(&mut self, event: ParticleEvent<'_>) {
        if let Some(hook) = self.particle_hook.as_mut() {
            hook(event);
        }
    }

    /// Resolves a reference to a path relative to the root.
    ///
    /// # Errors
    ///
    /// A description when the reference has no identifier or no asset has it.
    pub fn resolve(&self, reference: &AssetReference) -> Result<String, String> {
        let found = if reference.asset.valid() {
            self.index.path_for(reference.asset)
        } else {
            ""
        };
        resolve_reference(reference.asset, &reference.last_known_path, found)
    }

    /// The file a key names under the root.
    fn file_of(&self, key: &str) -> PathBuf {
        self.index.root().join(key)
    }

    /// Loads or returns a cached vox model.
    ///
    /// # Errors
    ///
    /// A description when the path is not a key or the file cannot be loaded.
    pub fn vox_model(&mut self, path: &str) -> Result<Arc<VoxModel>, String> {
        let key = key_of(path)?;
        let file = self.file_of(&key);
        cached(
            &mut self.cache,
            &mut self.vox_models,
            AssetKind::VoxModel,
            &key,
            &file,
            VoxModel::load,
        )
    }

    /// Loads or returns the cached vox model a reference names.
    ///
    /// # Errors
    ///
    /// A description when the reference does not resolve or the model cannot be
    /// loaded.
    pub fn vox_model_of(&mut self, reference: &AssetReference) -> Result<Arc<VoxModel>, String> {
        let path = self.resolve(reference)?;
        self.vox_model(&path)
    }

    /// Loads or returns a cached prefab; an interface document (`.ui`) loads
    /// the same way. Prefabs it instances are loaded too.
    ///
    /// # Errors
    ///
    /// A description when the path is not a key, the file cannot be loaded, or
    /// the prefab instances itself.
    pub fn prefab(&mut self, path: &str) -> Result<Arc<EntityAsset>, String> {
        let key = key_of(path)?;
        if let Some(found) = self
            .cache
            .find(AssetKind::Prefab, &key)
            .and_then(|slot| self.prefabs.get(slot))
        {
            return Ok(found);
        }
        if !self.cache.begin_load(&key) {
            return Err(format!("prefab {key} instances itself"));
        }
        let loaded = self.load_prefab_tree(&key);
        self.cache.end_load(&key);
        loaded
    }

    /// Loads a prefab and every prefab it instances, then caches it.
    fn load_prefab_tree(&mut self, key: &str) -> Result<Arc<EntityAsset>, String> {
        let kind = if key.ends_with(".ui") {
            FormatKind::Ui
        } else {
            FormatKind::Prefab
        };
        let loaded = load_entity_asset(&self.file_of(key), kind)?;
        for instance in &loaded.content.instances {
            self.prefab_of(&instance.prefab)?;
        }
        let slot = claim(&mut self.cache, AssetKind::Prefab, key)?;
        Ok(self.prefabs.put(slot, key, loaded))
    }

    /// Loads or returns the cached prefab a reference names.
    ///
    /// # Errors
    ///
    /// A description when the reference does not resolve or the prefab cannot be
    /// loaded.
    pub fn prefab_of(&mut self, reference: &AssetReference) -> Result<Arc<EntityAsset>, String> {
        let path = self.resolve(reference)?;
        self.prefab(&path)
    }

    /// Loads or returns a cached audio clip.
    ///
    /// # Errors
    ///
    /// A description when the path is not a key or the file cannot be decoded.
    pub fn audio_clip(&mut self, path: &str) -> Result<Arc<Clip>, String> {
        let key = key_of(path)?;
        let file = self.file_of(&key);
        cached(
            &mut self.cache,
            &mut self.audio_clips,
            AssetKind::AudioClip,
            &key,
            &file,
            load_clip,
        )
    }

    /// Loads or returns the cached audio clip a reference names.
    ///
    /// # Errors
    ///
    /// A description when the reference does not resolve or the clip cannot be
    /// decoded.
    pub fn audio_clip_of(&mut self, reference: &AssetReference) -> Result<Arc<Clip>, String> {
        let path = self.resolve(reference)?;
        self.audio_clip(&path)
    }

    /// Reads or returns cached audio clip information, taking it from the
    /// decoded clip when that is cached and from the file header otherwise.
    ///
    /// # Errors
    ///
    /// A description when the path is not a key or the file cannot be read.
    pub fn audio_clip_info(&mut self, path: &str) -> Result<ClipInfo, String> {
        let key = key_of(path)?;
        if let Some(found) = self
            .cache
            .find(AssetKind::AudioInfo, &key)
            .and_then(|slot| self.audio_infos.get(slot))
        {
            return Ok(*found);
        }
        let decoded = self
            .cache
            .find(AssetKind::AudioClip, &key)
            .and_then(|slot| self.audio_clips.get(slot));
        let info = match decoded {
            Some(clip) => *clip.info(),
            None => read_clip_info(&self.file_of(&key))?,
        };
        let slot = claim(&mut self.cache, AssetKind::AudioInfo, &key)?;
        self.audio_infos.put(slot, &key, info);
        Ok(info)
    }

    /// Reads or returns the cached information of the audio clip a reference
    /// names.
    ///
    /// # Errors
    ///
    /// A description when the reference does not resolve or the file cannot be
    /// read.
    pub fn audio_clip_info_of(&mut self, reference: &AssetReference) -> Result<ClipInfo, String> {
        let path = self.resolve(reference)?;
        self.audio_clip_info(&path)
    }

    /// Loads or returns a cached audio resource.
    ///
    /// # Errors
    ///
    /// A description when the path is not a key or the file cannot be loaded.
    pub fn audio_resource(&mut self, path: &str) -> Result<Arc<AudioResource>, String> {
        let key = key_of(path)?;
        let file = self.file_of(&key);
        cached(
            &mut self.cache,
            &mut self.audio_resources,
            AssetKind::AudioResource,
            &key,
            &file,
            load_audio_resource,
        )
    }

    /// Loads or returns the cached audio resource a reference names.
    ///
    /// # Errors
    ///
    /// A description when the reference does not resolve or the resource cannot
    /// be loaded.
    pub fn audio_resource_of(
        &mut self,
        reference: &AssetReference,
    ) -> Result<Arc<AudioResource>, String> {
        let path = self.resolve(reference)?;
        self.audio_resource(&path)
    }

    /// Loads or returns a cached animation clip.
    ///
    /// # Errors
    ///
    /// A description when the path is not a key or the file cannot be loaded.
    pub fn animation_clip(&mut self, path: &str) -> Result<Arc<ClipAsset>, String> {
        let key = key_of(path)?;
        let file = self.file_of(&key);
        cached(
            &mut self.cache,
            &mut self.animation_clips,
            AssetKind::AnimationClip,
            &key,
            &file,
            load_animation_clip,
        )
    }

    /// Loads or returns the cached animation clip a reference names.
    ///
    /// # Errors
    ///
    /// A description when the reference does not resolve or the clip cannot be
    /// loaded.
    pub fn animation_clip_of(
        &mut self,
        reference: &AssetReference,
    ) -> Result<Arc<ClipAsset>, String> {
        let path = self.resolve(reference)?;
        self.animation_clip(&path)
    }

    /// Loads or returns a cached particle effect.
    ///
    /// # Errors
    ///
    /// A description when the path is not a key or the file cannot be loaded.
    pub fn particle_effect(&mut self, path: &str) -> Result<Arc<ParticleEffect>, String> {
        let key = key_of(path)?;
        let known = self
            .cache
            .find(AssetKind::ParticleEffect, &key)
            .and_then(|slot| self.particle_effects.get(slot));
        if let Some(found) = known {
            return Ok(found);
        }
        let loaded = load_particle_effect(&self.file_of(&key))?;
        self.store_particle_effect(&key, loaded)
    }

    /// Loads or returns the cached particle effect a reference names.
    ///
    /// # Errors
    ///
    /// A description when the reference does not resolve or the effect cannot be
    /// loaded.
    pub fn particle_effect_of(
        &mut self,
        reference: &AssetReference,
    ) -> Result<Arc<ParticleEffect>, String> {
        let path = self.resolve(reference)?;
        self.particle_effect(&path)
    }

    /// Caches a particle effect under a key and tells the hook.
    fn store_particle_effect(
        &mut self,
        key: &str,
        value: ParticleEffect,
    ) -> Result<Arc<ParticleEffect>, String> {
        let slot = claim(&mut self.cache, AssetKind::ParticleEffect, key)?;
        let stored = self.particle_effects.put(slot, key, value);
        self.announce_particle(ParticleEvent::Loaded {
            path: key,
            effect: &stored,
        });
        Ok(stored)
    }

    /// Caches a vox model under a path without reading the disk.
    ///
    /// # Errors
    ///
    /// A description when the path is not a key.
    pub fn add_vox_model(&mut self, path: &str, model: VoxModel) -> Result<(), String> {
        let key = key_of(path)?;
        let slot = claim(&mut self.cache, AssetKind::VoxModel, &key)?;
        self.vox_models.put(slot, &key, model);
        Ok(())
    }

    /// Caches a prefab under a path, indexing its identity when it has one.
    ///
    /// # Errors
    ///
    /// A description when the path is not a key.
    pub fn add_prefab(&mut self, path: &str, value: EntityAsset) -> Result<(), String> {
        let key = key_of(path)?;
        let slot = claim(&mut self.cache, AssetKind::Prefab, &key)?;
        self.index.add(value.id, key.clone());
        self.prefabs.put(slot, &key, value);
        Ok(())
    }

    /// Caches an audio clip, and its information, under a path.
    ///
    /// # Errors
    ///
    /// A description when the path is not a key.
    pub fn add_audio_clip(&mut self, path: &str, value: Clip) -> Result<(), String> {
        let key = key_of(path)?;
        let clip_slot = claim(&mut self.cache, AssetKind::AudioClip, &key)?;
        let info_slot = claim(&mut self.cache, AssetKind::AudioInfo, &key)?;
        self.audio_infos.put(info_slot, &key, *value.info());
        self.audio_clips.put(clip_slot, &key, value);
        Ok(())
    }

    /// Caches an audio resource under a path, indexing its identity when it has
    /// one.
    ///
    /// # Errors
    ///
    /// A description when the path is not a key.
    pub fn add_audio_resource(&mut self, path: &str, value: AudioResource) -> Result<(), String> {
        let key = key_of(path)?;
        let slot = claim(&mut self.cache, AssetKind::AudioResource, &key)?;
        self.index.add(value.id, key.clone());
        self.audio_resources.put(slot, &key, value);
        Ok(())
    }

    /// Caches an animation clip under a path, indexing its identity when it has
    /// one.
    ///
    /// # Errors
    ///
    /// A description when the path is not a key.
    pub fn add_animation_clip(&mut self, path: &str, value: ClipAsset) -> Result<(), String> {
        let key = key_of(path)?;
        let slot = claim(&mut self.cache, AssetKind::AnimationClip, &key)?;
        self.index.add(value.id, key.clone());
        self.animation_clips.put(slot, &key, value);
        Ok(())
    }

    /// Caches a particle effect under a path, indexing its identity when it has
    /// one.
    ///
    /// # Errors
    ///
    /// A description when the path is not a key.
    pub fn add_particle_effect(&mut self, path: &str, value: ParticleEffect) -> Result<(), String> {
        let key = key_of(path)?;
        self.index.add(value.id, key.clone());
        self.store_particle_effect(&key, value)?;
        Ok(())
    }

    /// Drops every cached asset at a path; a path that cannot be a key is
    /// ignored.
    pub fn forget(&mut self, path: &str) {
        let Ok(key) = key_of(path) else {
            return;
        };
        let freed = self.cache.forget(&key);
        let slot_of = |kind: AssetKind| freed.get(kind as usize).copied().flatten();
        if let Some(slot) = slot_of(AssetKind::VoxModel) {
            self.vox_models.drop_slot(slot);
        }
        if let Some(slot) = slot_of(AssetKind::Prefab) {
            self.prefabs.drop_slot(slot);
        }
        if let Some(slot) = slot_of(AssetKind::AudioClip) {
            self.audio_clips.drop_slot(slot);
        }
        if let Some(slot) = slot_of(AssetKind::AudioResource) {
            self.audio_resources.drop_slot(slot);
        }
        if let Some(slot) = slot_of(AssetKind::AnimationClip) {
            self.animation_clips.drop_slot(slot);
        }
        if let Some(slot) = slot_of(AssetKind::AudioInfo) {
            self.audio_infos.drop_slot(slot);
        }
        if let Some(slot) = slot_of(AssetKind::ParticleEffect)
            && self.particle_effects.drop_slot(slot).is_some()
        {
            self.announce_particle(ParticleEvent::Forgotten { path: &key });
        }
    }

    /// Drops every cached asset.
    pub fn clear(&mut self) {
        self.cache.clear();
        self.vox_models.clear();
        self.prefabs.clear();
        self.audio_clips.clear();
        self.audio_resources.clear();
        self.animation_clips.clear();
        self.audio_infos.clear();
        for key in self.particle_effects.clear() {
            self.announce_particle(ParticleEvent::Forgotten { path: &key });
        }
    }

    /// Loads the vox model a reference names and picks one of its objects: the
    /// named one, or the first when the name is empty.
    ///
    /// # Errors
    ///
    /// A description when the model cannot be loaded, the named object is
    /// missing, or the model has no objects.
    pub fn vox_object(
        &mut self,
        reference: &AssetReference,
        object: &str,
    ) -> Result<(Arc<VoxModel>, usize), String> {
        let model = self.vox_model_of(reference)?;
        let shown = || {
            self.resolve(reference)
                .unwrap_or_else(|_| reference.last_known_path.clone())
        };
        let index = if object.is_empty() {
            if model.objects().is_empty() {
                return Err(format!("voxel model {} has no objects", shown()));
            }
            0
        } else {
            model
                .objects()
                .iter()
                .position(|candidate| candidate.name == object)
                .ok_or_else(|| format!("voxel model {} has no object named {object}", shown()))?
        };
        Ok((model, index))
    }

    /// The box in its own space of the object a voxel model reference selects,
    /// from the origin by its extent in meters.
    ///
    /// # Errors
    ///
    /// The errors of [`AssetLibrary::vox_object`].
    pub fn vox_local_bounds(
        &mut self,
        reference: &AssetReference,
        object: &str,
    ) -> Result<Aabb, String> {
        let (model, index) = self.vox_object(reference, object)?;
        model
            .objects()
            .get(index)
            .map(local_bounds)
            .ok_or_else(|| "voxel model object is missing".to_owned())
    }

    /// Creates a grid painted with the object a voxel model reference selects.
    ///
    /// # Errors
    ///
    /// The errors of [`AssetLibrary::vox_object`], and a description when the
    /// object's extent is outside what a grid holds.
    pub fn vox_grid(
        &mut self,
        reference: &AssetReference,
        object: &str,
        origin: Vec3,
    ) -> Result<Grid, String> {
        let (model, index) = self.vox_object(reference, object)?;
        let selected: &VoxObject = model
            .objects()
            .get(index)
            .ok_or_else(|| "voxel model object is missing".to_owned())?;
        model.new_grid(selected, origin)
    }
}
