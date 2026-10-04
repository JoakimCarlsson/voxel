//! Advancing one player: sections, looping, fades, pose capture, root motion,
//! event firing and the chaining of the next or queued clip.

use voxel_math::{Quat, Vec3, clamp, max};
use voxel_slot::SlotMap;

use crate::blend::Blend;
use crate::clip::{Clip, LoopMode, TrackKind};
use crate::easing::ease_curve;
use crate::player::{Capture, PlayOptions, Player, RootMotion, Section, Status, StatusChange};
use crate::sample::{Range, Sample, Trigger, keys_in_range, sample_rotation, sample_vector};

/// What an advance produced for one player.
#[derive(Debug, Default)]
pub struct Output {
    /// The blended pose.
    pub samples: Vec<Sample>,
    /// The event keys that playback passed over.
    pub triggers: Vec<Trigger>,
    /// The clips that started or finished.
    pub status: Vec<StatusChange>,
}

/// Reports whether a remaining time is used up; false for NaN, like `left <= 0`.
fn expired(left: f32) -> bool {
    left <= 0.0
}

/// Wraps a position into `[0, length)`; zero for a non-positive length.
fn wrapped_position(position: f32, length: f32) -> f32 {
    if length <= 0.0 {
        return 0.0;
    }
    let mut result = position % length;
    if result < 0.0 {
        result += length;
    }
    result
}

/// Resolves the section a player wants into clamped times for a clip.
fn resolve_section(player: &Player, clip: &Clip) -> Section {
    let length = max(clip.duration, 0.0);
    let mut section = Section {
        from: 0.0,
        to: length,
        active: false,
    };
    if !player.section_wanted {
        return section;
    }
    if player.section_by_marker {
        let from = clip.marker(&player.section_from_marker);
        let to = clip.marker(&player.section_to_marker);
        section.from = from.map_or(0.0, |marker| marker.time);
        section.to = to.map_or(length, |marker| marker.time);
    } else {
        section.from = if player.section_from < 0.0 {
            0.0
        } else {
            player.section_from
        };
        section.to = if player.section_to < 0.0 {
            length
        } else {
            player.section_to
        };
    }
    section.from = clamp(section.from, 0.0, length);
    section.to = clamp(section.to, 0.0, length);
    if section.to < section.from {
        std::mem::swap(&mut section.from, &mut section.to);
    }
    section.active = true;
    section
}

/// Adds the motion of the root target over a range to the player's totals.
fn collect_root_motion(player: &mut Player, clip: &Clip, range: &Range) {
    player.root_motion = RootMotion::default();
    if player.root_motion_target.is_empty() {
        return;
    }
    let zero = Vec3::default();
    for track in &clip.tracks {
        if !track.enabled || track.target != player.root_motion_target {
            continue;
        }
        let keys = &track.keys;
        let interpolation = track.interpolation;
        if track.kind == TrackKind::Position {
            let first = sample_vector(keys, interpolation, range.from, zero);
            let last = sample_vector(keys, interpolation, range.to, zero);
            let delta = if range.wrapped {
                (sample_vector(keys, interpolation, range.high, zero) - first)
                    + (last - sample_vector(keys, interpolation, range.low, zero))
            } else {
                last - first
            };
            player.root_motion.position = player.root_motion.position + delta;
        } else if track.kind == TrackKind::Rotation {
            let first = sample_rotation(keys, interpolation, range.from, Quat::IDENTITY);
            let last = sample_rotation(keys, interpolation, range.to, Quat::IDENTITY);
            let mut delta = first.conjugate() * last;
            if range.wrapped {
                let high = sample_rotation(keys, interpolation, range.high, Quat::IDENTITY);
                let low = sample_rotation(keys, interpolation, range.low, Quat::IDENTITY);
                delta = (first.conjugate() * high) * (low.conjugate() * last);
            }
            player.root_motion.rotation = (player.root_motion.rotation * delta).normalized();
        }
    }
    player.root_motion_total.position =
        player.root_motion_total.position + player.root_motion.position;
    player.root_motion_total.rotation =
        (player.root_motion_total.rotation * player.root_motion.rotation).normalized();
}

/// Steps the playback position and reports whether it wrapped.
fn step_position(player: &mut Player, clip: &Clip, section: Section, step: f32) -> (f32, bool) {
    let from = clamp(player.current.position, section.from, section.to);
    let mut to = from + step;
    let mut wrapped = false;
    if step != 0.0 {
        let span = section.to - section.from;
        match clip.loop_mode {
            LoopMode::None => {
                if to >= section.to {
                    to = section.to;
                    player.finished = true;
                } else if to <= section.from {
                    to = section.from;
                    player.finished = true;
                }
            }
            LoopMode::Linear => {
                if to > section.to || to < section.from {
                    to = section.from + wrapped_position(to - section.from, span);
                    wrapped = true;
                }
            }
            LoopMode::PingPong => {
                if to > section.to {
                    to = section.to;
                    player.current.speed = -player.current.speed;
                } else if to < section.from {
                    to = section.from;
                    player.current.speed = -player.current.speed;
                }
            }
        }
    }
    player.current.position = clamp(to, section.from, section.to);
    (from, wrapped)
}

/// Ages the fades and the captured pose, and returns the weight of each.
fn fade_weights(player: &mut Player, delta: f32) -> (f32, f32) {
    let mut blended = 0.0;
    for fade in &mut player.fades {
        fade.left = max(fade.left - delta.abs(), 0.0);
        fade.playback.position = clamp(
            fade.playback.position + (delta * player.speed_scale * fade.playback.speed),
            0.0,
            fade.playback.length,
        );
        blended += if fade.seconds > 0.0 {
            fade.left / fade.seconds
        } else {
            0.0
        };
    }
    player.fades.retain(|fade| !expired(fade.left));
    let mut captured = 0.0;
    if player.capture.left > 0.0 && player.capture.seconds > 0.0 {
        player.capture.left = max(player.capture.left - delta.abs(), 0.0);
        captured = ease_curve(
            player.capture.left / player.capture.seconds,
            player.capture.easing,
        );
        if player.capture.left <= 0.0 {
            player.capture = Capture::default();
        }
    }
    (blended, captured)
}

/// Pushes a start notification when a start is pending.
fn report_start(player: &mut Player, status: &mut Vec<StatusChange>) {
    if player.started {
        player.started = false;
        status.push(StatusChange {
            clip: player.current.name.clone(),
            status: Status::Started,
        });
    }
}

/// Advances a player by a time step and rebuilds its output.
pub(crate) fn advance_player(
    clips: &SlotMap<Clip>,
    scratch: &mut Blend,
    player: &mut Player,
    output: &mut Output,
    delta: f32,
) {
    output.samples.clear();
    output.triggers.clear();
    output.status.clear();
    player.finished = false;
    if !player.enabled {
        return;
    }
    let Some(clip) = clips.get(player.current.clip) else {
        return;
    };
    report_start(player, &mut output.status);
    let section = resolve_section(player, clip);
    player.section = section;
    player.current.length = clip.duration;
    let seeked = player.seeked;
    player.seeked = false;

    let step = if player.playing && !seeked {
        delta * player.speed_scale * player.current.speed
    } else {
        0.0
    };
    let (from, wrapped) = step_position(player, clip, section, step);
    let (faded, captured) = fade_weights(player, delta);
    let blended = clamp(faded + captured, 0.0, 1.0);

    scratch.clear();
    scratch.add_clip(
        clip,
        player.current.position,
        &player.root_motion_target,
        1.0 - blended,
    );
    for fade in &player.fades {
        if let Some(faded_clip) = clips.get(fade.playback.clip) {
            let weight = if fade.seconds > 0.0 {
                fade.left / fade.seconds
            } else {
                0.0
            };
            scratch.add_clip(
                faded_clip,
                fade.playback.position,
                &player.root_motion_target,
                weight,
            );
        }
    }
    scratch.add_capture(&player.capture.samples, captured);
    scratch.emit(&mut output.samples);

    let range = Range {
        from,
        to: player.current.position,
        low: section.from,
        high: section.to,
        wrapped,
    };
    let still = Range {
        from,
        to: from,
        low: section.from,
        high: section.to,
        wrapped: false,
    };
    collect_root_motion(player, clip, if step != 0.0 { &range } else { &still });

    if step != 0.0 && blended < 1.0 {
        for track in &clip.tracks {
            if !track.enabled || track.kind != TrackKind::Event {
                continue;
            }
            for index in keys_in_range(&track.keys, &range) {
                let key = &track.keys[index];
                output.triggers.push(Trigger {
                    clip: player.current.name.clone(),
                    target: track.target.clone(),
                    event: key.event.clone(),
                    time: key.time,
                });
            }
        }
    }

    player.capture_pending = false;
    if !player.finished {
        return;
    }
    output.status.push(StatusChange {
        clip: player.current.name.clone(),
        status: Status::Finished,
    });
    let following = player.next(&player.current.name).to_owned();
    if !following.is_empty() && player.has_clip(&following) {
        player.play(&following, PlayOptions::default());
    } else if !player.queue.is_empty() {
        let wanted = player.queue.remove(0);
        player.touch_text();
        player.play(&wanted, PlayOptions::default());
    } else {
        player.playing = false;
        return;
    }
    report_start(player, &mut output.status);
}
