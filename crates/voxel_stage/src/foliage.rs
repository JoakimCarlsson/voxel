//! Foliage: patches of small upright boxes the renderer draws over the voxel
//! grids and bends in the wind.
//!
//! A game owns what grows where. It builds the blades of a patch, hands them
//! to the [`FoliageWorld`] of the stage and replaces or destroys the patch
//! when the ground under it changes. Foliage is drawn and nothing more: it
//! has no collider, casts no shadow and is not authored or saved.

use voxel_math::Vec3;
use voxel_render::frame::{FoliageBlade, FoliageKey, FoliagePatch, FoliageSettings};
use voxel_slot::{Handle, SlotMap};

/// The blades of one patch and the box around them.
#[derive(Clone, Debug)]
struct Patch {
    /// The blades, in drawing order.
    blades: Vec<FoliageBlade>,
    /// Changes whenever the blades do.
    version: u64,
    /// Minimum corner of the box around the blades.
    low: Vec3,
    /// Maximum corner of the box around the blades.
    high: Vec3,
}

/// The box around blades at rest, their lean included, or an empty box at
/// the origin for none.
fn bounds(blades: &[FoliageBlade]) -> (Vec3, Vec3) {
    let mut corners: Option<(Vec3, Vec3)> = None;
    for blade in blades {
        let half = blade.width.abs() * 0.5;
        let low = Vec3::new(
            blade.position.x - half + blade.lean_x.min(0.0),
            blade.position.y,
            blade.position.z - half + blade.lean_z.min(0.0),
        );
        let high = Vec3::new(
            blade.position.x + half + blade.lean_x.max(0.0),
            blade.position.y + blade.height.max(0.0),
            blade.position.z + half + blade.lean_z.max(0.0),
        );
        corners = Some(match corners {
            None => (low, high),
            Some((least, most)) => (
                Vec3::new(least.x.min(low.x), least.y.min(low.y), least.z.min(low.z)),
                Vec3::new(most.x.max(high.x), most.y.max(high.y), most.z.max(high.z)),
            ),
        });
    }
    corners.unwrap_or((Vec3::ZERO, Vec3::ZERO))
}

/// The foliage patches of a stage and how they are drawn.
#[derive(Default)]
pub struct FoliageWorld {
    /// The patches.
    patches: SlotMap<Patch>,
    /// How foliage is drawn.
    settings: FoliageSettings,
    /// The version the next change of a patch takes.
    next_version: u64,
}

impl FoliageWorld {
    /// Creates a world with no patches and the default settings.
    pub fn new() -> Self {
        Self::default()
    }

    /// The next patch version; every change of any patch takes a new one, so a
    /// slot reused by another patch never repeats a version.
    fn bump(&mut self) -> u64 {
        self.next_version += 1;
        self.next_version
    }

    /// Creates a patch from its blades and returns its handle.
    ///
    /// Blades are drawn in order, and a patch far from the camera draws only
    /// the first share of them, so shuffle blades that should thin evenly.
    pub fn create_patch(&mut self, blades: Vec<FoliageBlade>) -> Handle {
        let version = self.bump();
        let (low, high) = bounds(&blades);
        self.patches.insert(Patch {
            blades,
            version,
            low,
            high,
        })
    }

    /// Replaces the blades of a patch. Returns false, changing nothing, for a
    /// handle that names no live patch.
    pub fn set_patch(&mut self, handle: Handle, blades: Vec<FoliageBlade>) -> bool {
        if !self.patches.contains(handle) {
            return false;
        }
        let version = self.bump();
        let (low, high) = bounds(&blades);
        if let Some(patch) = self.patches.get_mut(handle) {
            *patch = Patch {
                blades,
                version,
                low,
                high,
            };
        }
        true
    }

    /// Destroys a patch. Destroying a stale handle does nothing.
    pub fn destroy_patch(&mut self, handle: Handle) {
        self.patches.remove(handle);
    }

    /// Whether a handle names a live patch.
    pub fn has_patch(&self, handle: Handle) -> bool {
        self.patches.contains(handle)
    }

    /// The blades of a patch.
    pub fn patch(&self, handle: Handle) -> Option<&[FoliageBlade]> {
        self.patches
            .get(handle)
            .map(|patch| patch.blades.as_slice())
    }

    /// The live patches, unordered.
    pub fn patches(&self) -> &[Handle] {
        self.patches.handles()
    }

    /// The blades of every patch together.
    pub fn blade_count(&self) -> usize {
        self.patches
            .handles()
            .iter()
            .filter_map(|handle| self.patches.get(*handle))
            .map(|patch| patch.blades.len())
            .sum()
    }

    /// How foliage is drawn.
    pub const fn settings(&self) -> &FoliageSettings {
        &self.settings
    }

    /// How foliage is drawn, mutably.
    pub const fn settings_mut(&mut self) -> &mut FoliageSettings {
        &mut self.settings
    }

    /// The patches as a frame borrows them.
    pub(crate) fn frame(&self) -> Vec<FoliagePatch<'_>> {
        self.patches
            .handles()
            .iter()
            .filter_map(|handle| {
                let patch = self.patches.get(*handle)?;
                Some(FoliagePatch {
                    key: FoliageKey {
                        index: handle.index,
                        generation: handle.generation,
                    },
                    version: patch.version,
                    blades: &patch.blades,
                    low: patch.low,
                    high: patch.high,
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A blade at a position with the default shape.
    fn blade(x: f32, y: f32, z: f32) -> FoliageBlade {
        FoliageBlade {
            position: Vec3::new(x, y, z),
            ..FoliageBlade::default()
        }
    }

    #[test]
    fn patch_bounds_cover_every_blade() {
        let mut world = FoliageWorld::new();
        let leaning = FoliageBlade {
            lean_x: -0.5,
            lean_z: 0.25,
            width: 0.04,
            ..blade(-4.0, 0.5, 6.0)
        };
        let upright = FoliageBlade {
            width: 0.04,
            ..blade(1.0, 2.0, 3.0)
        };
        world.create_patch(vec![upright, leaning]);
        let frame = world.frame();
        assert_eq!(frame.len(), 1);
        assert_eq!(frame[0].low, Vec3::new(-4.52, 0.5, 2.98));
        assert_eq!(frame[0].high, Vec3::new(1.02, 2.3, 6.27));
    }

    #[test]
    fn replacing_a_patch_changes_its_version() {
        let mut world = FoliageWorld::new();
        let handle = world.create_patch(vec![blade(0.0, 0.0, 0.0)]);
        let before = world.frame()[0].version;
        assert!(world.set_patch(handle, vec![blade(1.0, 0.0, 0.0); 3]));
        assert_ne!(world.frame()[0].version, before);
        assert_eq!(world.blade_count(), 3);
    }

    #[test]
    fn destroyed_patch_is_gone_and_stale() {
        let mut world = FoliageWorld::new();
        let handle = world.create_patch(vec![blade(0.0, 0.0, 0.0)]);
        world.destroy_patch(handle);
        assert!(!world.has_patch(handle));
        assert!(!world.set_patch(handle, Vec::new()));
        assert!(world.frame().is_empty());
        let reused = world.create_patch(vec![blade(0.0, 0.0, 0.0)]);
        assert_ne!(reused, handle);
    }
}
