//! Clips and resources: registering them, looking them up and destroying them.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::{ClipSlot, ResourceSlot, SELECTOR_SEED, World};
use crate::clip::{Clip, ClipInfo, StreamPolicy};
use crate::error::Error;
use crate::handle::Handle;
use crate::selector::{EntryShape, Range, ResourceShape, Selection, SelectionMode, Selector};

impl World {
    /// Registers a decoded clip.
    pub fn add_clip(&mut self, clip: Clip) -> Handle {
        let info = *clip.info();
        self.clips.insert(ClipSlot {
            clip: Some(Arc::new(clip)),
            info,
            path: PathBuf::new(),
            streaming: false,
            outstanding: 0,
            doomed: false,
        })
    }

    /// Registers a clip that is decoded from a file while it plays. The file is
    /// opened once to read its shape.
    pub fn add_streaming_clip(&mut self, path: &Path) -> Result<Handle, Error> {
        let stream = self.opener.open(path)?;
        let mut info = *stream.info();
        info.policy = StreamPolicy::Stream;
        Ok(self.clips.insert(ClipSlot {
            clip: None,
            info,
            path: path.to_path_buf(),
            streaming: true,
            outstanding: 0,
            doomed: false,
        }))
    }

    /// Reports whether the clip streams.
    pub fn clip_streams(&self, handle: Handle) -> bool {
        self.clips.get(handle).is_some_and(|slot| slot.streaming)
    }

    /// Reports whether the clip exists and has not been destroyed.
    pub fn has_clip(&self, handle: Handle) -> bool {
        self.clips.get(handle).is_some_and(|slot| !slot.doomed)
    }

    /// Reports whether the handle still names a slot, destroyed or not.
    pub fn clip_exists(&self, handle: Handle) -> bool {
        self.clips.contains(handle)
    }

    /// The shape of a clip, even one destroyed but still playing.
    pub fn clip_info(&self, handle: Handle) -> Option<ClipInfo> {
        self.clips.get(handle).map(|slot| slot.info)
    }

    /// Stops the clip's playbacks and destroys it, once no voice holds it.
    pub fn destroy_clip(&mut self, handle: Handle) {
        let Some(slot) = self.clips.get_mut(handle) else {
            return;
        };
        slot.doomed = true;
        let outstanding = slot.outstanding;
        let playing: Vec<Handle> = self
            .playbacks
            .handles()
            .iter()
            .copied()
            .filter(|&playback| {
                self.playbacks
                    .get(playback)
                    .is_some_and(|found| found.clip == handle)
            })
            .collect();
        for playback in playing {
            self.stop(playback);
        }
        if outstanding == 0 {
            self.clips.remove(handle);
        }
    }

    /// The live clips.
    pub fn clip_handles(&self) -> &[Handle] {
        self.clips.handles()
    }

    /// Registers a selection resource over clips, one per entry.
    pub fn add_resource(&mut self, shape: ResourceShape, clips: &[Handle]) -> Handle {
        let mut behind = clips.to_vec();
        behind.resize(shape.entries.len(), Handle::default());
        self.resources.insert(ResourceSlot {
            shape,
            clips: behind,
            selector: Selector::new(SELECTOR_SEED),
            single: false,
        })
    }

    /// Registers a resource that plays one clip as is.
    pub fn add_clip_resource(&mut self, clip: Handle) -> Handle {
        let shape = ResourceShape {
            mode: SelectionMode::Random,
            avoid_recent: 1,
            gain: Range::default(),
            pitch: Range::default(),
            entries: vec![EntryShape {
                weight: 1.0,
                gain: 1.0,
            }],
        };
        self.resources.insert(ResourceSlot {
            shape,
            clips: vec![clip],
            selector: Selector::default(),
            single: true,
        })
    }

    /// Reports whether the resource exists.
    pub fn has_resource(&self, handle: Handle) -> bool {
        self.resources.contains(handle)
    }

    /// Destroys a resource.
    pub fn destroy_resource(&mut self, handle: Handle) {
        self.resources.remove(handle);
    }

    /// The live resources.
    pub fn resource_handles(&self) -> &[Handle] {
        self.resources.handles()
    }

    /// The first clip of a resource, or the invalid handle.
    pub fn resource_clip(&self, handle: Handle) -> Handle {
        self.resources
            .get(handle)
            .and_then(|slot| slot.clips.first().copied())
            .unwrap_or_default()
    }

    /// Chooses the clip a resource plays now, and the variation to play it with.
    pub(super) fn clip_of(&mut self, handle: Handle) -> (Handle, Selection) {
        let Some(slot) = self.resources.get_mut(handle) else {
            return (Handle::default(), Selection::default());
        };
        if slot.clips.is_empty() {
            return (Handle::default(), Selection::default());
        }
        if slot.single {
            let clip = slot.clips.first().copied().unwrap_or_default();
            return (clip, Selection::default());
        }
        let selection = slot.selector.select(&slot.shape);
        if !selection.is_valid() {
            return (Handle::default(), selection);
        }
        let clip = slot.clips.get(selection.entry).copied().unwrap_or_default();
        (clip, selection)
    }

    /// Counts one more playback using the clip.
    pub(super) fn retain(&mut self, handle: Handle) {
        if let Some(slot) = self.clips.get_mut(handle) {
            slot.outstanding += 1;
        }
    }

    /// Drops one playback's hold on the clip, erasing a destroyed clip nothing
    /// holds any more.
    pub(super) fn release(&mut self, handle: Handle) {
        let Some(slot) = self.clips.get_mut(handle) else {
            return;
        };
        if slot.outstanding > 0 {
            slot.outstanding -= 1;
        }
        if slot.doomed && slot.outstanding == 0 {
            self.clips.remove(handle);
        }
    }
}
