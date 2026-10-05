//! The bookkeeping of the asset library's cache: which assets of which kind are
//! loaded, under which normalised path, and which prefabs are loading now.
//!
//! The loaded values stay with the caller. This module hands out a slot number
//! per cached path and kind, and the caller keeps its value in that slot.

use std::collections::{HashMap, HashSet};
use std::fmt;

use voxel_document::Guid;

/// The kinds of asset the library caches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssetKind {
    /// A `.vox` model.
    VoxModel = 0,
    /// A prefab or interface document.
    Prefab = 1,
    /// A decoded audio clip.
    AudioClip = 2,
    /// An audio resource document.
    AudioResource = 3,
    /// An animation clip document.
    AnimationClip = 4,
    /// A particle effect document.
    ParticleEffect = 5,
    /// The header information of an audio clip.
    AudioInfo = 6,
}

impl AssetKind {
    /// How many kinds there are.
    pub const COUNT: usize = 7;

    /// Every kind, in code order.
    const ALL: [Self; Self::COUNT] = [
        Self::VoxModel,
        Self::Prefab,
        Self::AudioClip,
        Self::AudioResource,
        Self::AnimationClip,
        Self::ParticleEffect,
        Self::AudioInfo,
    ];

    /// The kind a code names.
    pub fn from_code(code: u32) -> Option<Self> {
        Self::ALL.get(usize::try_from(code).ok()?).copied()
    }
}

/// Why a path cannot be a cache key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyError {
    /// Nothing is left of the path after normalising.
    Empty,
    /// The path contains `..`.
    Escapes,
}

impl fmt::Display for KeyError {
    /// Writes the description of the failure.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Empty => "asset path is empty",
            Self::Escapes => "asset path must stay inside the root",
        })
    }
}

impl std::error::Error for KeyError {}

/// Converts an asset path into a cache key relative to the root: backslashes
/// become slashes and leading slashes are removed.
///
/// # Errors
///
/// [`KeyError::Empty`] when the path is empty after that, and
/// [`KeyError::Escapes`] when it contains `..`.
pub fn normalize_key(path: &str) -> Result<String, KeyError> {
    let slashed = path.replace('\\', "/");
    let key = slashed.trim_start_matches('/');
    if key.is_empty() {
        return Err(KeyError::Empty);
    }
    if key.contains("..") {
        return Err(KeyError::Escapes);
    }
    Ok(key.to_owned())
}

/// Checks that an asset reference names an asset the index found and returns
/// the path.
///
/// `found` is the index's path for `id`, empty when it has none. `last_known`
/// is the path the reference was last seen at, empty when unknown.
///
/// # Errors
///
/// A description when the reference has no identifier or no asset has it.
pub fn resolve_reference(id: Guid, last_known: &str, found: &str) -> Result<String, String> {
    if !id.valid() {
        let shown = if last_known.is_empty() {
            "(empty)"
        } else {
            last_known
        };
        return Err(format!("asset reference {shown} has no asset identifier"));
    }
    if found.is_empty() {
        let known = if last_known.is_empty() {
            String::new()
        } else {
            format!(" (last known as {last_known})")
        };
        return Err(format!("no asset with identifier {}{known}", id.to_text()));
    }
    Ok(found.to_owned())
}

/// The slots of one kind.
#[derive(Debug, Default)]
struct KindSlots {
    /// The slot of every cached key.
    slots: HashMap<String, u32>,
    /// Slots that were freed and can be reused.
    free: Vec<u32>,
    /// The next slot never used.
    next: u32,
}

impl KindSlots {
    /// The slot of a key, if cached.
    fn find(&self, key: &str) -> Option<u32> {
        self.slots.get(key).copied()
    }

    /// The slot of a key, giving it one if it has none.
    fn claim(&mut self, key: &str) -> u32 {
        if let Some(slot) = self.find(key) {
            return slot;
        }
        let slot = self.free.pop().unwrap_or_else(|| {
            let slot = self.next;
            self.next += 1;
            slot
        });
        self.slots.insert(key.to_owned(), slot);
        slot
    }

    /// Frees the slot of a key and returns it.
    fn release(&mut self, key: &str) -> Option<u32> {
        let slot = self.slots.remove(key)?;
        self.free.push(slot);
        Some(slot)
    }

    /// Frees every slot.
    fn clear(&mut self) {
        self.slots.clear();
        self.free.clear();
        self.next = 0;
    }
}

/// Which assets a library has cached, and which prefabs it is loading.
#[derive(Debug, Default)]
pub struct AssetCache {
    /// The slots of each kind, in code order.
    kinds: [KindSlots; AssetKind::COUNT],
    /// The prefab keys being loaded, to catch a prefab that instances itself.
    loading: HashSet<String>,
}

impl AssetCache {
    /// Creates an empty cache.
    pub fn new() -> Self {
        Self::default()
    }

    /// The slots of one kind.
    fn kind(&self, kind: AssetKind) -> Option<&KindSlots> {
        self.kinds.get(kind as usize)
    }

    /// The slots of one kind, for change.
    fn kind_mut(&mut self, kind: AssetKind) -> Option<&mut KindSlots> {
        self.kinds.get_mut(kind as usize)
    }

    /// The slot holding the asset of `kind` cached under `key`.
    pub fn find(&self, kind: AssetKind, key: &str) -> Option<u32> {
        self.kind(kind)?.find(key)
    }

    /// The slot for the asset of `kind` under `key`: the one it holds, or a new
    /// one. The caller stores the value there, replacing what it held.
    pub fn claim(&mut self, kind: AssetKind, key: &str) -> Option<u32> {
        Some(self.kind_mut(kind)?.claim(key))
    }

    /// Drops every kind's asset under `key` and returns the freed slot of each
    /// kind, in code order.
    pub fn forget(&mut self, key: &str) -> [Option<u32>; AssetKind::COUNT] {
        self.kinds.each_mut().map(|slots| slots.release(key))
    }

    /// Drops every cached asset and every pending load.
    pub fn clear(&mut self) {
        for slots in &mut self.kinds {
            slots.clear();
        }
        self.loading.clear();
    }

    /// Marks a prefab as loading. Returns false when it already is, which means
    /// it instances itself.
    pub fn begin_load(&mut self, key: &str) -> bool {
        self.loading.insert(key.to_owned())
    }

    /// Marks a prefab as no longer loading.
    pub fn end_load(&mut self, key: &str) {
        self.loading.remove(key);
    }
}
