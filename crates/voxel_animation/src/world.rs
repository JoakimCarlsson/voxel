//! The world: the clips and players of a scene, advanced together.

use voxel_slot::{Handle, SlotMap};

use crate::advance::advance_player;
use crate::blend::Blend;
use crate::clip::Clip;
use crate::player::Player;
use crate::sample::Sample;

pub use crate::advance::Output;

/// A player with the output of its latest advance.
#[derive(Default)]
struct Entry {
    /// The player.
    player: Player,
    /// What the latest advance produced.
    output: Output,
}

/// Owns animation clips and players and advances them.
#[derive(Default)]
pub struct World {
    /// The clips.
    clips: SlotMap<Clip>,
    /// The players.
    players: SlotMap<Entry>,
    /// The players that finished in the latest advance.
    finished: Vec<Handle>,
    /// Scratch for blending the samples of one advance.
    scratch: Blend,
}

impl World {
    /// Creates an empty world.
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a clip.
    pub fn add_clip(&mut self, clip: Clip) -> Handle {
        self.clips.insert(clip)
    }

    /// A clip, if the handle is live.
    pub fn clip(&self, handle: Handle) -> Option<&Clip> {
        self.clips.get(handle)
    }

    /// Tells whether a clip handle is live.
    pub fn has_clip(&self, handle: Handle) -> bool {
        self.clips.contains(handle)
    }

    /// Destroys a clip; nothing happens for a stale handle.
    pub fn destroy_clip(&mut self, handle: Handle) {
        self.clips.remove(handle);
    }

    /// The live clip handles in the container's order.
    pub fn clips(&self) -> &[Handle] {
        self.clips.handles()
    }

    /// Creates a player.
    pub fn create_player(&mut self) -> Handle {
        self.players.insert(Entry::default())
    }

    /// Tells whether a player handle is live.
    pub fn has_player(&self, handle: Handle) -> bool {
        self.players.contains(handle)
    }

    /// A player, if the handle is live.
    pub fn player(&self, handle: Handle) -> Option<&Player> {
        self.players.get(handle).map(|entry| &entry.player)
    }

    /// A player for modification, if the handle is live.
    pub fn player_mut(&mut self, handle: Handle) -> Option<&mut Player> {
        self.players.get_mut(handle).map(|entry| &mut entry.player)
    }

    /// Destroys a player; nothing happens for a stale handle.
    pub fn destroy_player(&mut self, handle: Handle) {
        self.players.remove(handle);
    }

    /// The live player handles in the container's order.
    pub fn players(&self) -> &[Handle] {
        self.players.handles()
    }

    /// Advances one player and records whether it finished.
    pub fn advance(&mut self, handle: Handle, delta_seconds: f32) {
        self.finished.clear();
        if self.advance_one(handle, delta_seconds) {
            self.finished.push(handle);
        }
    }

    /// Advances every player and records which finished.
    pub fn advance_all(&mut self, delta_seconds: f32) {
        self.finished.clear();
        for index in 0..self.players.len() {
            let Some(handle) = self.players.handles().get(index).copied() else {
                break;
            };
            if self.advance_one(handle, delta_seconds) {
                self.finished.push(handle);
            }
        }
    }

    /// Advances a live player; reports whether it finished.
    fn advance_one(&mut self, handle: Handle, delta_seconds: f32) -> bool {
        let Some(entry) = self.players.get_mut(handle) else {
            return false;
        };
        advance_player(
            &self.clips,
            &mut self.scratch,
            &mut entry.player,
            &mut entry.output,
            delta_seconds,
        );
        entry.player.finished()
    }

    /// Supplies the pose a pending capture waits for.
    pub fn apply_capture(&mut self, handle: Handle, pose: Vec<Sample>) {
        if let Some(entry) = self.players.get_mut(handle) {
            entry.player.apply_capture(pose);
        }
    }

    /// What the latest advance produced for a player.
    pub fn output(&self, handle: Handle) -> Option<&Output> {
        self.players.get(handle).map(|entry| &entry.output)
    }

    /// The players that finished in the latest advance.
    pub fn finished(&self) -> &[Handle] {
        &self.finished
    }
}
