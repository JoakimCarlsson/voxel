//! The state and control surface of an animation player.

use voxel_math::{Quat, Vec3, max};
use voxel_slot::Handle;

use crate::easing::Easing;
use crate::sample::Sample;

/// A named clip slot of a player.
#[derive(Clone, Debug, PartialEq)]
pub struct ClipEntry {
    /// The slot name.
    pub name: String,
    /// The clip the slot plays.
    pub clip: Handle,
}

/// Options for starting playback.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlayOptions {
    /// The blend time, or the configured one when negative.
    pub blend_seconds: f32,
    /// The signed speed of the clip.
    pub speed: f32,
    /// Whether to start at the end of the clip.
    pub from_end: bool,
}

impl Default for PlayOptions {
    /// Forward at normal speed with the configured blend.
    fn default() -> Self {
        Self {
            blend_seconds: -1.0,
            speed: 1.0,
            from_end: false,
        }
    }
}

/// A resolved playback section.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Section {
    /// The start in seconds.
    pub from: f32,
    /// The end in seconds.
    pub to: f32,
    /// Whether a restriction is in effect.
    pub active: bool,
}

/// Whether a clip started or finished.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// The clip began playing.
    Started,
    /// The clip reached its end.
    Finished,
}

/// A start or finish notification for a clip.
#[derive(Clone, Debug, PartialEq)]
pub struct StatusChange {
    /// The clip name.
    pub clip: String,
    /// What happened.
    pub status: Status,
}

/// Root motion of a player.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RootMotion {
    /// The translation.
    pub position: Vec3,
    /// The rotation.
    pub rotation: Quat,
}

/// The playback of one clip.
#[derive(Clone, Debug, PartialEq)]
pub struct Playback {
    /// The slot name.
    pub(crate) name: String,
    /// The clip.
    pub(crate) clip: Handle,
    /// The position in seconds.
    pub(crate) position: f32,
    /// The length of the clip in seconds.
    pub(crate) length: f32,
    /// The signed speed.
    pub(crate) speed: f32,
}

impl Default for Playback {
    /// Nothing playing, at normal speed.
    fn default() -> Self {
        Self {
            name: String::new(),
            clip: Handle::default(),
            position: 0.0,
            length: 0.0,
            speed: 1.0,
        }
    }
}

/// An outgoing playback fading out.
#[derive(Clone, Debug)]
pub(crate) struct Fade {
    /// The playback that fades.
    pub(crate) playback: Playback,
    /// The fade time.
    pub(crate) seconds: f32,
    /// The fade time that remains.
    pub(crate) left: f32,
}

/// A captured pose fading out.
#[derive(Clone, Debug, Default)]
pub(crate) struct Capture {
    /// The pose.
    pub(crate) samples: Vec<Sample>,
    /// The fade time.
    pub(crate) seconds: f32,
    /// The fade time that remains.
    pub(crate) left: f32,
    /// The easing of the fade.
    pub(crate) easing: Easing,
}

/// The blend time of a clip pair.
#[derive(Clone, Debug)]
struct BlendEntry {
    /// The outgoing clip name.
    from: String,
    /// The incoming clip name.
    to: String,
    /// The blend time.
    seconds: f32,
}

/// The clip chained after another.
#[derive(Clone, Debug)]
struct NextEntry {
    /// The clip that finishes.
    from: String,
    /// The clip that follows.
    to: String,
}

/// Playback state and settings for a set of named clips.
#[derive(Clone, Debug)]
pub struct Player {
    /// The clip slots.
    pub(crate) clips: Vec<ClipEntry>,
    /// The blend times of clip pairs.
    blend_times: Vec<BlendEntry>,
    /// The chained clips.
    next: Vec<NextEntry>,
    /// The clips queued after the current one.
    pub(crate) queue: Vec<String>,
    /// The outgoing playbacks.
    pub(crate) fades: Vec<Fade>,
    /// The captured pose being faded out.
    pub(crate) capture: Capture,
    /// The playback in progress.
    pub(crate) current: Playback,
    /// The resolved section.
    pub(crate) section: Section,
    /// The root motion of the last advance.
    pub(crate) root_motion: RootMotion,
    /// The root motion since the last reset.
    pub(crate) root_motion_total: RootMotion,
    /// The easing of automatic captures.
    auto_capture_easing: Easing,
    /// The easing the pending capture will use.
    capture_easing_wanted: Easing,
    /// The name most recently requested.
    pub(crate) assigned: String,
    /// The clip played on start.
    autoplay: String,
    /// The start marker of the wanted section.
    pub(crate) section_from_marker: String,
    /// The end marker of the wanted section.
    pub(crate) section_to_marker: String,
    /// The target whose motion is extracted.
    pub(crate) root_motion_target: String,
    /// The start of the wanted section in seconds, negative for the clip start.
    pub(crate) section_from: f32,
    /// The end of the wanted section in seconds, negative for the clip end.
    pub(crate) section_to: f32,
    /// The global speed multiplier.
    pub(crate) speed_scale: f32,
    /// The blend time of pairs without their own.
    default_blend_seconds: f32,
    /// The duration the pending capture will use.
    capture_duration: f32,
    /// The duration of automatic captures.
    auto_capture_duration: f32,
    /// Whether a section is wanted.
    pub(crate) section_wanted: bool,
    /// Whether the wanted section is given by markers.
    pub(crate) section_by_marker: bool,
    /// Whether every clip change captures the pose.
    auto_capture: bool,
    /// Whether a capture waits for a pose.
    pub(crate) capture_pending: bool,
    /// Whether the player advances.
    pub(crate) enabled: bool,
    /// Whether playback is running.
    pub(crate) playing: bool,
    /// Whether the position was set since the last advance.
    pub(crate) seeked: bool,
    /// Whether a start has not been reported yet.
    pub(crate) started: bool,
    /// Whether the last advance finished the clip.
    pub(crate) finished: bool,
    /// Counts changes to every string the player holds.
    text_revision: u32,
}

impl Default for Player {
    /// An enabled player with no clips.
    fn default() -> Self {
        Self {
            clips: Vec::new(),
            blend_times: Vec::new(),
            next: Vec::new(),
            queue: Vec::new(),
            fades: Vec::new(),
            capture: Capture::default(),
            current: Playback::default(),
            section: Section::default(),
            root_motion: RootMotion::default(),
            root_motion_total: RootMotion::default(),
            auto_capture_easing: Easing::default(),
            capture_easing_wanted: Easing::default(),
            assigned: String::new(),
            autoplay: String::new(),
            section_from_marker: String::new(),
            section_to_marker: String::new(),
            root_motion_target: String::new(),
            section_from: -1.0,
            section_to: -1.0,
            speed_scale: 1.0,
            default_blend_seconds: 0.0,
            capture_duration: 0.0,
            auto_capture_duration: 0.0,
            section_wanted: false,
            section_by_marker: false,
            auto_capture: false,
            capture_pending: false,
            enabled: true,
            playing: false,
            seeked: false,
            started: false,
            finished: false,
            text_revision: 0,
        }
    }
}

impl Player {
    /// Records that a string the player holds changed.
    pub(crate) fn touch_text(&mut self) {
        self.text_revision = self.text_revision.wrapping_add(1);
    }

    /// The count of changes to the strings the player holds.
    pub fn text_revision(&self) -> u32 {
        self.text_revision
    }

    /// Finds a clip slot by name.
    fn entry(&self, name: &str) -> Option<&ClipEntry> {
        self.clips.iter().find(|candidate| candidate.name == name)
    }

    /// Adds a clip under a name, or rebinds an existing name.
    pub fn add_clip(&mut self, name: &str, clip: Handle) {
        self.touch_text();
        if let Some(candidate) = self
            .clips
            .iter_mut()
            .find(|candidate| candidate.name == name)
        {
            candidate.clip = clip;
            return;
        }
        self.clips.push(ClipEntry {
            name: name.to_owned(),
            clip,
        });
    }

    /// Removes the clip slot with a name, stopping it when it is playing.
    pub fn remove_clip(&mut self, name: &str) {
        self.touch_text();
        self.clips.retain(|candidate| candidate.name != name);
        if self.current.name == name {
            self.stop(false);
            self.current = Playback::default();
            self.assigned.clear();
        }
    }

    /// Removes every clip slot and stops playback.
    pub fn clear_clips(&mut self) {
        self.touch_text();
        self.clips.clear();
        self.stop(false);
        self.current = Playback::default();
        self.assigned.clear();
    }

    /// The clip slots.
    pub fn clips(&self) -> &[ClipEntry] {
        &self.clips
    }

    /// The clip a slot name binds, if the slot exists.
    pub fn find_clip(&self, name: &str) -> Option<Handle> {
        self.entry(name).map(|found| found.clip)
    }

    /// Tells whether a clip slot exists.
    pub fn has_clip(&self, name: &str) -> bool {
        self.entry(name).is_some()
    }

    /// Enables or disables the player.
    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }

    /// Tells whether the player is enabled.
    pub fn enabled(&self) -> bool {
        self.enabled
    }

    /// Sets the clip played on start.
    pub fn set_autoplay(&mut self, name: &str) {
        self.touch_text();
        name.clone_into(&mut self.autoplay);
    }

    /// The clip played on start.
    pub fn autoplay(&self) -> &str {
        &self.autoplay
    }

    /// Sets the global speed multiplier.
    pub fn set_speed_scale(&mut self, scale: f32) {
        self.speed_scale = scale;
    }

    /// The global speed multiplier.
    pub fn speed_scale(&self) -> f32 {
        self.speed_scale
    }

    /// The signed speed of the current playback including the scale.
    pub fn playing_speed(&self) -> f32 {
        if self.playing {
            self.speed_scale * self.current.speed
        } else {
            0.0
        }
    }

    /// Sets the blend time of pairs without their own.
    pub fn set_default_blend_seconds(&mut self, seconds: f32) {
        self.default_blend_seconds = max(seconds, 0.0);
    }

    /// The blend time of pairs without their own.
    pub fn default_blend_seconds(&self) -> f32 {
        self.default_blend_seconds
    }

    /// Sets the blend time of one clip pair.
    pub fn set_blend_seconds(&mut self, from: &str, to: &str, seconds: f32) {
        let seconds = max(seconds, 0.0);
        if let Some(candidate) = self
            .blend_times
            .iter_mut()
            .find(|candidate| candidate.from == from && candidate.to == to)
        {
            candidate.seconds = seconds;
            return;
        }
        self.blend_times.push(BlendEntry {
            from: from.to_owned(),
            to: to.to_owned(),
            seconds,
        });
    }

    /// The blend time of a clip pair, or the default when none is set.
    pub fn blend_seconds(&self, from: &str, to: &str) -> f32 {
        self.blend_times
            .iter()
            .find(|candidate| candidate.from == from && candidate.to == to)
            .map_or(self.default_blend_seconds, |candidate| candidate.seconds)
    }

    /// Sets the clip that follows another when it finishes.
    pub fn set_next(&mut self, from: &str, to: &str) {
        self.touch_text();
        if let Some(candidate) = self
            .next
            .iter_mut()
            .find(|candidate| candidate.from == from)
        {
            to.clone_into(&mut candidate.to);
            return;
        }
        self.next.push(NextEntry {
            from: from.to_owned(),
            to: to.to_owned(),
        });
    }

    /// The clip chained after another; empty for none.
    pub fn next(&self, from: &str) -> &str {
        self.next
            .iter()
            .find(|candidate| candidate.from == from)
            .map_or("", |candidate| candidate.to.as_str())
    }

    /// The chained clips as pairs of the finishing and the following clip.
    pub fn next_entries(&self) -> impl Iterator<Item = (&str, &str)> {
        self.next
            .iter()
            .map(|candidate| (candidate.from.as_str(), candidate.to.as_str()))
    }

    /// Starts playing a clip; the current or assigned one when `name` is empty.
    pub fn play(&mut self, name: &str, options: PlayOptions) {
        let wanted = if name.is_empty() {
            self.assigned.clone()
        } else {
            name.to_owned()
        };
        let Some(found) = self.entry(&wanted).cloned() else {
            return;
        };
        if self.auto_capture && !self.capture_pending && self.auto_capture_duration > 0.0 {
            self.capture_duration = self.auto_capture_duration;
            self.capture_easing_wanted = self.auto_capture_easing;
            self.capture_pending = true;
        }
        let blend = if options.blend_seconds < 0.0 {
            self.blend_seconds(&self.current.name, &found.name)
        } else {
            options.blend_seconds
        };
        if blend > 0.0 && self.current.clip.is_valid() && self.current.name != found.name {
            self.fades.push(Fade {
                playback: self.current.clone(),
                seconds: blend,
                left: blend,
            });
        }
        let same = self.current.name == found.name;
        let length = if same { self.current.length } else { 0.0 };
        let mut position = if options.from_end { length } else { 0.0 };
        if same && self.playing {
            position = self.current.position;
        }
        self.current = Playback {
            name: found.name,
            clip: found.clip,
            position,
            length,
            speed: options.speed,
        };
        self.assigned.clone_from(&self.current.name);
        self.touch_text();
        self.playing = true;
        self.started = true;
        self.finished = false;
        self.seeked = false;
    }

    /// Plays a clip backwards from its end, blending over `blend_seconds`.
    pub fn play_backwards(&mut self, name: &str, blend_seconds: f32) {
        self.play(name, Self::reversed(blend_seconds));
    }

    /// Plays a section of a clip given in seconds, where a negative bound means
    /// the clip edge.
    pub fn play_section(&mut self, name: &str, from: f32, to: f32, options: PlayOptions) {
        self.set_section(from, to);
        self.play(name, options);
    }

    /// Plays the section of a clip between two markers.
    pub fn play_section_with_markers(
        &mut self,
        name: &str,
        from: &str,
        to: &str,
        options: PlayOptions,
    ) {
        self.set_section_with_markers(from, to);
        self.play(name, options);
    }

    /// Plays a section given in seconds backwards from its end.
    pub fn play_section_backwards(&mut self, name: &str, from: f32, to: f32, blend_seconds: f32) {
        self.play_section(name, from, to, Self::reversed(blend_seconds));
    }

    /// Plays the section between two markers backwards from its end.
    pub fn play_section_with_markers_backwards(
        &mut self,
        name: &str,
        from: &str,
        to: &str,
        blend_seconds: f32,
    ) {
        self.play_section_with_markers(name, from, to, Self::reversed(blend_seconds));
    }

    /// The options of a backwards playback.
    const fn reversed(blend_seconds: f32) -> PlayOptions {
        PlayOptions {
            blend_seconds,
            speed: -1.0,
            from_end: true,
        }
    }

    /// Plays a clip after capturing the current pose and blending from it.
    pub fn play_with_capture(
        &mut self,
        name: &str,
        duration_seconds: f32,
        options: PlayOptions,
        easing: Easing,
    ) {
        self.capture_duration = if duration_seconds < 0.0 {
            self.auto_capture_duration
        } else {
            duration_seconds
        };
        self.capture_easing_wanted = easing;
        self.capture_pending = self.capture_duration > 0.0;
        self.play(name, options);
    }

    /// Restricts playback to a section in seconds; a negative bound means the
    /// clip edge.
    pub fn set_section(&mut self, from: f32, to: f32) {
        self.section_from = from;
        self.section_to = to;
        self.section_from_marker.clear();
        self.section_to_marker.clear();
        self.section_by_marker = false;
        self.section_wanted = true;
    }

    /// Restricts playback to the section between two markers.
    pub fn set_section_with_markers(&mut self, from: &str, to: &str) {
        from.clone_into(&mut self.section_from_marker);
        to.clone_into(&mut self.section_to_marker);
        self.section_from = -1.0;
        self.section_to = -1.0;
        self.section_by_marker = true;
        self.section_wanted = true;
    }

    /// Removes the section restriction.
    pub fn reset_section(&mut self) {
        self.section_wanted = false;
        self.section_by_marker = false;
        self.section_from = -1.0;
        self.section_to = -1.0;
        self.section_from_marker.clear();
        self.section_to_marker.clear();
        self.section = Section::default();
    }

    /// Tells whether a section restriction is set.
    pub fn has_section(&self) -> bool {
        self.section_wanted
    }

    /// The resolved section.
    pub fn section(&self) -> Section {
        self.section
    }

    /// Enables or disables capturing the pose on every clip change.
    pub fn set_auto_capture(&mut self, capture: bool) {
        self.auto_capture = capture;
    }

    /// Tells whether automatic capture is on.
    pub fn auto_capture(&self) -> bool {
        self.auto_capture
    }

    /// Sets the duration of automatic capture blends.
    pub fn set_auto_capture_duration(&mut self, seconds: f32) {
        self.auto_capture_duration = max(seconds, 0.0);
    }

    /// The duration of automatic capture blends.
    pub fn auto_capture_duration(&self) -> f32 {
        self.auto_capture_duration
    }

    /// Sets the easing of automatic capture blends.
    pub fn set_auto_capture_easing(&mut self, easing: Easing) {
        self.auto_capture_easing = easing;
    }

    /// The easing of automatic capture blends.
    pub fn auto_capture_easing(&self) -> Easing {
        self.auto_capture_easing
    }

    /// Tells whether a capture waits for a pose.
    pub fn capture_pending(&self) -> bool {
        self.capture_pending
    }

    /// The clip currently playing.
    pub fn current_clip_handle(&self) -> Handle {
        self.current.clip
    }

    /// Sets the target whose motion is extracted, clearing the root motion.
    pub fn set_root_motion_target(&mut self, target: &str) {
        self.touch_text();
        target.clone_into(&mut self.root_motion_target);
        self.reset_root_motion();
    }

    /// The target whose motion is extracted.
    pub fn root_motion_target(&self) -> &str {
        &self.root_motion_target
    }

    /// The root motion of the last advance.
    pub fn root_motion(&self) -> RootMotion {
        self.root_motion
    }

    /// The root motion since the last reset.
    pub fn root_motion_accumulator(&self) -> RootMotion {
        self.root_motion_total
    }

    /// Clears the root motion and its total.
    pub fn reset_root_motion(&mut self) {
        self.root_motion = RootMotion::default();
        self.root_motion_total = RootMotion::default();
    }

    /// Queues a clip to play after the current one finishes.
    pub fn queue(&mut self, name: &str) {
        self.touch_text();
        self.queue.push(name.to_owned());
    }

    /// Empties the queue.
    pub fn clear_queue(&mut self) {
        self.touch_text();
        self.queue.clear();
    }

    /// The queued clip names in play order.
    pub fn queued(&self) -> &[String] {
        &self.queue
    }

    /// Pauses playback, keeping the position.
    pub fn pause(&mut self) {
        self.playing = false;
    }

    /// Stops playback and clears blends and the queue; the position is reset
    /// unless `keep_state` is set.
    pub fn stop(&mut self, keep_state: bool) {
        self.touch_text();
        self.playing = false;
        self.finished = false;
        self.fades.clear();
        self.capture = Capture::default();
        self.capture_pending = false;
        self.queue.clear();
        if !keep_state {
            self.current.position = if self.current.speed < 0.0 {
                self.current.length
            } else {
                0.0
            };
        }
    }

    /// Tells whether the player is playing.
    pub fn playing(&self) -> bool {
        self.playing
    }

    /// The name of the clip being played.
    pub fn current_clip(&self) -> &str {
        &self.current.name
    }

    /// The clip name most recently requested.
    pub fn assigned_clip(&self) -> &str {
        &self.assigned
    }

    /// Moves the playback position; the next advance samples there without
    /// stepping.
    pub fn seek(&mut self, seconds: f32) {
        self.current.position = seconds;
        self.seeked = true;
    }

    /// The playback position in seconds.
    pub fn position(&self) -> f32 {
        self.current.position
    }

    /// The length of the current clip in seconds.
    pub fn length(&self) -> f32 {
        self.current.length
    }

    /// Tells whether the last advance finished the clip.
    pub fn finished(&self) -> bool {
        self.finished
    }

    /// Supplies the pose a pending capture waits for.
    pub(crate) fn apply_capture(&mut self, pose: Vec<Sample>) {
        if !self.capture_pending {
            return;
        }
        self.capture = Capture {
            samples: pose,
            seconds: self.capture_duration,
            left: self.capture_duration,
            easing: self.capture_easing_wanted,
        };
        self.capture_pending = false;
        self.fades.clear();
    }
}
