//! Binding playbacks to mixer voices, streaming their decoders into rings, and
//! reacting to what the mixer reports.

use std::sync::Arc;

use super::{PlaybackSlot, World};
use crate::handle::Handle;
use crate::mixer::{Command, EventKind, Start, VoiceSource};
use crate::stream::StreamRing;

impl World {
    /// Reserves a free stream ring; the ring count when none is free.
    fn claim_ring(&mut self) -> usize {
        match self.ring_busy.iter().position(|&busy| !busy) {
            Some(index) => {
                self.ring_busy[index] = true;
                index
            }
            None => self.ring_busy.len(),
        }
    }

    /// Frees the stream ring of a given slot.
    fn return_ring(&mut self, slot: usize) {
        if let Some(busy) = self.ring_busy.get_mut(slot) {
            *busy = false;
        }
    }

    /// The mixer voice of a playback, or none, stopped and freed.
    pub(super) fn stop_voice(&mut self, handle: Handle) {
        let Some(playback) = self.playbacks.get_mut(handle) else {
            return;
        };
        if !playback.has_voice {
            return;
        }
        playback.has_voice = false;
        let (voice, generation) = (playback.voice, playback.generation);
        self.push(Command::Stop { voice, generation });
        if let Some(slot) = self.voices.get_mut(voice as usize) {
            slot.used = false;
            slot.owner = Handle::default();
        }
    }

    /// Fills the playback's ring from its decoder, wrapping a looping stream
    /// and marking the ring exhausted at the end of a one-shot.
    pub(super) fn pump(&mut self, handle: Handle) {
        let Some(playback) = self.playbacks.get_mut(handle) else {
            return;
        };
        if !playback.has_ring || playback.stream.is_none() {
            return;
        }
        let Some(ring) = self.rings.get(playback.ring) else {
            return;
        };
        let channels = ring.channels() as usize;
        let looping = playback.looping;
        let Some(stream) = playback.stream.as_mut() else {
            return;
        };
        loop {
            let room = ring.writable_frames();
            if room == 0 {
                break;
            }
            let wanted = room.min(self.stream_scratch.len() / channels);
            if wanted == 0 {
                break;
            }
            let block = &mut self.stream_scratch[..wanted * channels];
            let read = stream.read(block);
            if read > 0 {
                ring.write(&block[..read * channels]);
            }
            if read < wanted {
                if looping {
                    stream.seek(0);
                    if read == 0 {
                        break;
                    }
                    continue;
                }
                ring.set_exhausted(true);
                break;
            }
        }
    }

    /// Starts a mixer voice for a playback, opening a stream ring when its clip
    /// streams. Fails when the clip is gone or no stream can be opened.
    fn start_voice(&mut self, handle: Handle, voice: u32, bus_index: u32) -> bool {
        let Some(playback) = self.playbacks.get(handle) else {
            return false;
        };
        let clip_handle = playback.clip;
        let Some(slot) = self.clips.get(clip_handle) else {
            return false;
        };
        let clip = slot.clip.clone();
        let streaming = slot.streaming;
        let source_rate = clip
            .as_ref()
            .map_or(slot.info.sample_rate, |clip| clip.sample_rate());
        let path = slot.path.clone();
        let mut ring: Option<Arc<StreamRing>> = None;
        if streaming {
            if !self.open_stream_for(handle, &path) {
                return false;
            }
            ring = self
                .playbacks
                .get(handle)
                .and_then(|playback| self.rings.get(playback.ring))
                .cloned();
        } else if clip.is_none() {
            return false;
        }
        let generation = self.next_generation;
        self.next_generation += 1;
        let Some(playback) = self.playbacks.get_mut(handle) else {
            return false;
        };
        playback.voice = voice;
        playback.generation = generation;
        playback.has_voice = true;
        playback.virtualized = false;
        let command = Command::Start(Start {
            voice,
            generation,
            bus: bus_index,
            source: VoiceSource {
                clip: clip.clone(),
                ring,
            },
            source_rate,
            looping: playback.looping,
            start_frame: playback.start,
            offset: playback.position as i64,
            parameters: playback.parameters,
        });
        if let Some(slot) = self.voices.get_mut(voice as usize) {
            slot.used = true;
            slot.owner = handle;
        }
        if clip.is_some() {
            self.retain(clip_handle);
        }
        self.push(command);
        true
    }

    /// Opens a decoder and a ring for a streamed playback and primes the ring.
    /// Fails when the playback already has a ring, none is free, or the file
    /// cannot be opened.
    fn open_stream_for(&mut self, handle: Handle, path: &std::path::Path) -> bool {
        if self
            .playbacks
            .get(handle)
            .is_none_or(|playback| playback.has_ring)
        {
            return false;
        }
        let index = self.claim_ring();
        if index >= self.rings.len() {
            return false;
        }
        let Ok(mut stream) = self.opener.open(path) else {
            self.ring_busy[index] = false;
            return false;
        };
        let Some(playback) = self.playbacks.get_mut(handle) else {
            return false;
        };
        stream.seek(playback.position as i64);
        let channels = stream.info().channels;
        playback.ring = index;
        playback.has_ring = true;
        playback.stream = Some(stream);
        self.rings[index] = Arc::new(StreamRing::new(
            index,
            channels,
            self.config.stream_buffer_frames as usize,
        ));
        self.pump(handle);
        true
    }

    /// Detaches the decoder of whichever playback held a ring that has just been
    /// freed, so that it cannot go on writing into a ring another playback may
    /// now own.
    fn detach_ring(&mut self, slot: usize) {
        let holders: Vec<Handle> = self
            .playbacks
            .handles()
            .iter()
            .copied()
            .filter(|&handle| {
                self.playbacks
                    .get(handle)
                    .is_some_and(|playback| playback.has_ring && playback.ring == slot)
            })
            .collect();
        for handle in holders {
            if let Some(playback) = self.playbacks.get_mut(handle) {
                Self::forget_stream(playback);
            }
        }
    }

    /// Detaches and drops a playback's decoder.
    fn forget_stream(playback: &mut PlaybackSlot) {
        playback.has_ring = false;
        playback.stream = None;
    }

    /// Handles what the mixer reports: releases clips and rings, frees voices
    /// and flags finished playbacks.
    pub(super) fn drain_events(&mut self) {
        while let Some(event) = self.mixer.take_event() {
            if let Some(clip) = &event.source.clip {
                let owner = self.clips.handles().iter().copied().find(|&handle| {
                    self.clips
                        .get(handle)
                        .and_then(|slot| slot.clip.as_ref())
                        .is_some_and(|held| Arc::ptr_eq(held, clip))
                });
                if let Some(handle) = owner {
                    self.release(handle);
                }
            }
            if let Some(ring) = &event.source.ring {
                let slot = ring.slot();
                self.return_ring(slot);
                self.detach_ring(slot);
            }
            let Some(slot) = self.voices.get_mut(event.voice as usize) else {
                continue;
            };
            let owner = slot.owner;
            let Some(playback) = self.playbacks.get_mut(owner) else {
                continue;
            };
            if playback.generation != event.generation {
                continue;
            }
            slot.used = false;
            slot.owner = Handle::default();
            playback.has_voice = false;
            if event.source.ring.is_some() {
                Self::forget_stream(playback);
            }
            if event.kind == EventKind::Finished {
                playback.finished = true;
            }
        }
    }

    /// Destroys finished playbacks, records them in `finished`, and rebuilds the
    /// ordered list of live ones.
    pub(super) fn reap(&mut self) {
        self.finished.clear();
        let doomed: Vec<Handle> = self
            .playbacks
            .handles()
            .iter()
            .copied()
            .filter(|&handle| {
                self.playbacks
                    .get(handle)
                    .is_some_and(|playback| playback.finished)
            })
            .collect();
        for handle in doomed {
            self.stop_voice(handle);
            let Some(mut playback) = self.playbacks.remove(handle) else {
                continue;
            };
            playback.stream = None;
            playback.has_ring = false;
            self.release(playback.clip);
            self.finished.push(handle);
        }
        self.live = self.playbacks.handles().to_vec();
        self.live
            .sort_by_key(|handle| (handle.index, handle.generation));
    }

    /// Gives voices to the playbacks that matter most and takes them from the
    /// rest, then keeps granted voices current. `bus_index` maps a bus
    /// identifier to its mixer index.
    pub(super) fn arbitrate(&mut self, wanted: &[Handle], bus_index: &dyn Fn(u32) -> u32) {
        let budget = self.voices.len();
        let mut promoted = 0;
        for &handle in wanted {
            if promoted < budget {
                promoted += 1;
                continue;
            }
            if self
                .playbacks
                .get(handle)
                .is_some_and(|playback| playback.has_voice)
            {
                self.stop_voice(handle);
                self.stats.stolen_voices += 1;
            }
            if let Some(playback) = self.playbacks.get_mut(handle) {
                playback.virtualized = true;
            }
        }
        promoted = 0;
        for &handle in wanted {
            if promoted >= budget {
                break;
            }
            promoted += 1;
            let Some(playback) = self.playbacks.get(handle) else {
                continue;
            };
            let bus = bus_index(playback.bus);
            if playback.has_voice {
                let command = Command::Update {
                    voice: playback.voice,
                    generation: playback.generation,
                    bus,
                    looping: playback.looping,
                    parameters: playback.parameters,
                };
                self.push(command);
                continue;
            }
            let Some(free) = self.voices.iter().position(|slot| !slot.used) else {
                self.set_virtualized(handle);
                continue;
            };
            if !self.start_voice(handle, free as u32, bus) {
                self.set_virtualized(handle);
                continue;
            }
            let Some(playback) = self.playbacks.get(handle) else {
                continue;
            };
            if playback.paused {
                let command = Command::Pause {
                    voice: playback.voice,
                    generation: playback.generation,
                };
                self.push(command);
            }
        }
    }

    /// Marks a playback as having no voice.
    fn set_virtualized(&mut self, handle: Handle) {
        if let Some(playback) = self.playbacks.get_mut(handle) {
            playback.virtualized = true;
        }
    }
}
