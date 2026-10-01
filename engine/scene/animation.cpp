#include "core/slot_map.hpp"

#include <algorithm>
#include <cmath>
#include <string>
#include <unordered_map>
#include <utility>
#include <vector>
#include <voxel/animation.hpp>

namespace voxel {
namespace {

/**
 * @brief Wraps a position into [0, length).
 * @param position Position in seconds, possibly negative or past the end.
 * @param length Length of the range; zero is returned for a non-positive
 * length.
 */
[[nodiscard]] float wrapped_position(float position, float length) noexcept {
    if (length <= 0.0F) {
        return 0.0F;
    }
    float result = std::fmod(position, length);
    if (result < 0.0F) {
        result += length;
    }
    return result;
}

} // namespace

const AnimationClipEntry*
AnimationPlayer::entry(std::string_view name) const noexcept {
    for (const AnimationClipEntry& candidate : clips_) {
        if (candidate.name == name) {
            return &candidate;
        }
    }
    return nullptr;
}

void AnimationPlayer::add_clip(std::string name, AnimationClipHandle clip) {
    for (AnimationClipEntry& candidate : clips_) {
        if (candidate.name == name) {
            candidate.clip = clip;
            return;
        }
    }
    clips_.push_back(AnimationClipEntry{std::move(name), clip});
}

void AnimationPlayer::remove_clip(std::string_view name) {
    std::erase_if(clips_, [name](const AnimationClipEntry& candidate) {
        return candidate.name == name;
    });
    if (current_.name == name) {
        stop();
        current_ = Playback{};
        assigned_.clear();
    }
}

void AnimationPlayer::clear_clips() {
    clips_.clear();
    stop();
    current_ = Playback{};
    assigned_.clear();
}

std::span<const AnimationClipEntry> AnimationPlayer::clips() const noexcept {
    return clips_;
}

AnimationClipHandle
AnimationPlayer::find_clip(std::string_view name) const noexcept {
    const AnimationClipEntry* found = entry(name);
    return found != nullptr ? found->clip : AnimationClipHandle{};
}

bool AnimationPlayer::has_clip(std::string_view name) const noexcept {
    return entry(name) != nullptr;
}

void AnimationPlayer::set_enabled(bool enabled) noexcept {
    enabled_ = enabled;
}

bool AnimationPlayer::enabled() const noexcept {
    return enabled_;
}

void AnimationPlayer::set_autoplay(std::string name) {
    autoplay_ = std::move(name);
}

const std::string& AnimationPlayer::autoplay() const noexcept {
    return autoplay_;
}

void AnimationPlayer::set_speed_scale(float scale) noexcept {
    speed_scale_ = scale;
}

float AnimationPlayer::speed_scale() const noexcept {
    return speed_scale_;
}

float AnimationPlayer::playing_speed() const noexcept {
    return playing_ ? speed_scale_ * current_.speed : 0.0F;
}

void AnimationPlayer::set_default_blend_seconds(float seconds) noexcept {
    default_blend_seconds_ = std::max(seconds, 0.0F);
}

float AnimationPlayer::default_blend_seconds() const noexcept {
    return default_blend_seconds_;
}

void AnimationPlayer::set_blend_seconds(std::string_view from,
                                        std::string_view to, float seconds) {
    for (BlendEntry& candidate : blend_times_) {
        if (candidate.from == from && candidate.to == to) {
            candidate.seconds = std::max(seconds, 0.0F);
            return;
        }
    }
    blend_times_.push_back(BlendEntry{std::string{from}, std::string{to},
                                      std::max(seconds, 0.0F)});
}

float AnimationPlayer::blend_seconds(std::string_view from,
                                     std::string_view to) const noexcept {
    for (const BlendEntry& candidate : blend_times_) {
        if (candidate.from == from && candidate.to == to) {
            return candidate.seconds;
        }
    }
    return default_blend_seconds_;
}

void AnimationPlayer::set_next(std::string_view from, std::string to) {
    for (NextEntry& candidate : next_) {
        if (candidate.from == from) {
            candidate.to = std::move(to);
            return;
        }
    }
    next_.push_back(NextEntry{std::string{from}, std::move(to)});
}

std::string_view AnimationPlayer::next(std::string_view from) const noexcept {
    for (const NextEntry& candidate : next_) {
        if (candidate.from == from) {
            return candidate.to;
        }
    }
    return {};
}

void AnimationPlayer::play(std::string_view name, AnimationPlay options) {
    const std::string_view wanted =
        name.empty() ? std::string_view{assigned_} : name;
    const AnimationClipEntry* found = entry(wanted);
    if (found == nullptr) {
        return;
    }
    if (auto_capture_ && !capture_pending_ && auto_capture_duration_ > 0.0F) {
        capture_duration_ = auto_capture_duration_;
        capture_easing_wanted_ = auto_capture_easing_;
        capture_pending_ = true;
    }
    const float blend = options.blend_seconds < 0.0F
                            ? blend_seconds(current_.name, found->name)
                            : options.blend_seconds;
    if (blend > 0.0F && current_.clip.valid() && current_.name != found->name) {
        blends_.push_back(Blend{current_, blend, blend});
    }
    Playback playback;
    playback.name = found->name;
    playback.clip = found->clip;
    playback.length = current_.name == found->name ? current_.length : 0.0F;
    playback.speed = options.speed;
    playback.position = options.from_end ? playback.length : 0.0F;
    if (current_.name == found->name && playing_) {
        playback.position = current_.position;
    }
    current_ = std::move(playback);
    assigned_ = current_.name;
    playing_ = true;
    started_ = true;
    finished_ = false;
    seeked_ = false;
}

void AnimationPlayer::play_backwards(std::string_view name,
                                     float blend_seconds) {
    play(name, AnimationPlay{blend_seconds, -1.0F, true});
}

void AnimationPlayer::play_section(std::string_view name,
                                   AnimationSectionRange range,
                                   AnimationPlay options) {
    set_section(range);
    play(name, options);
}

void AnimationPlayer::play_section_with_markers(std::string_view name,
                                                AnimationMarkerRange markers,
                                                AnimationPlay options) {
    set_section_with_markers(markers);
    play(name, options);
}

void AnimationPlayer::play_section_backwards(std::string_view name,
                                             AnimationSectionRange range,
                                             float blend_seconds) {
    play_section(name, range, AnimationPlay{blend_seconds, -1.0F, true});
}

void AnimationPlayer::play_section_with_markers_backwards(
    std::string_view name, AnimationMarkerRange markers, float blend_seconds) {
    play_section_with_markers(name, markers,
                              AnimationPlay{blend_seconds, -1.0F, true});
}

void AnimationPlayer::play_with_capture(std::string_view name,
                                        float duration_seconds,
                                        AnimationPlay options,
                                        AnimationEasing easing) {
    capture_duration_ =
        duration_seconds < 0.0F ? auto_capture_duration_ : duration_seconds;
    capture_easing_wanted_ = easing;
    capture_pending_ = capture_duration_ > 0.0F;
    play(name, options);
}

void AnimationPlayer::set_section(AnimationSectionRange range) {
    section_from_ = range.from;
    section_to_ = range.to;
    section_from_marker_.clear();
    section_to_marker_.clear();
    section_by_marker_ = false;
    section_wanted_ = true;
}

void AnimationPlayer::set_section_with_markers(AnimationMarkerRange markers) {
    section_from_marker_ = std::string{markers.from};
    section_to_marker_ = std::string{markers.to};
    section_from_ = -1.0F;
    section_to_ = -1.0F;
    section_by_marker_ = true;
    section_wanted_ = true;
}

void AnimationPlayer::reset_section() {
    section_wanted_ = false;
    section_by_marker_ = false;
    section_from_ = -1.0F;
    section_to_ = -1.0F;
    section_from_marker_.clear();
    section_to_marker_.clear();
    section_ = AnimationSection{};
}

bool AnimationPlayer::has_section() const noexcept {
    return section_wanted_;
}

const AnimationSection& AnimationPlayer::section() const noexcept {
    return section_;
}

void AnimationPlayer::set_auto_capture(bool capture) noexcept {
    auto_capture_ = capture;
}

bool AnimationPlayer::auto_capture() const noexcept {
    return auto_capture_;
}

void AnimationPlayer::set_auto_capture_duration(float seconds) noexcept {
    auto_capture_duration_ = std::max(seconds, 0.0F);
}

float AnimationPlayer::auto_capture_duration() const noexcept {
    return auto_capture_duration_;
}

void AnimationPlayer::set_auto_capture_easing(AnimationEasing easing) noexcept {
    auto_capture_easing_ = easing;
}

AnimationEasing AnimationPlayer::auto_capture_easing() const noexcept {
    return auto_capture_easing_;
}

bool AnimationPlayer::capture_pending() const noexcept {
    return capture_pending_;
}

AnimationClipHandle AnimationPlayer::current_clip_handle() const noexcept {
    return current_.clip;
}

void AnimationPlayer::set_root_motion_target(std::string target) {
    root_motion_target_ = std::move(target);
    reset_root_motion();
}

const std::string& AnimationPlayer::root_motion_target() const noexcept {
    return root_motion_target_;
}

const AnimationRootMotion& AnimationPlayer::root_motion() const noexcept {
    return root_motion_;
}

const AnimationRootMotion&
AnimationPlayer::root_motion_accumulator() const noexcept {
    return root_motion_total_;
}

void AnimationPlayer::reset_root_motion() noexcept {
    root_motion_ = AnimationRootMotion{};
    root_motion_total_ = AnimationRootMotion{};
}

void AnimationPlayer::queue(std::string name) {
    queue_.push_back(std::move(name));
}

void AnimationPlayer::clear_queue() {
    queue_.clear();
}

std::span<const std::string> AnimationPlayer::queued() const noexcept {
    return queue_;
}

void AnimationPlayer::pause() {
    playing_ = false;
}

void AnimationPlayer::stop(bool keep_state) {
    playing_ = false;
    finished_ = false;
    blends_.clear();
    capture_ = Capture{};
    capture_pending_ = false;
    queue_.clear();
    if (!keep_state) {
        current_.position = current_.speed < 0.0F ? current_.length : 0.0F;
    }
}

bool AnimationPlayer::playing() const noexcept {
    return playing_;
}

const std::string& AnimationPlayer::current_clip() const noexcept {
    return current_.name;
}

const std::string& AnimationPlayer::assigned_clip() const noexcept {
    return assigned_;
}

void AnimationPlayer::seek(float seconds, bool update) {
    current_.position = seconds;
    seeked_ = true;
    seek_update_ = update;
}

float AnimationPlayer::position() const noexcept {
    return current_.position;
}

float AnimationPlayer::length() const noexcept {
    return current_.length;
}

bool AnimationPlayer::finished() const noexcept {
    return finished_;
}

/** State of an animation world: its clips, players and the scratch used while
 * sampling. */
struct AnimationWorld::Impl {
    /** A player with the samples, event triggers and status changes of its
     * latest advance. */
    struct PlayerState {
        AnimationPlayer player;
        std::vector<AnimationSample> samples;
        std::vector<AnimationTrigger> triggers;
        std::vector<AnimationStatusChange> status;
    };

    /** Time to sample a track at and the weight of that sample in the blend. */
    struct Contribution {
        float time{};
        float weight{};
    };

    /** Weighted blend of every sample that targets one property. */
    struct Accumulator {
        std::string target;
        AnimationTrackKind kind{AnimationTrackKind::Position};
        Vec3 vector{};
        Quat rotation{};
        bool flag{true};
        float weight{};
        float best{};
    };

    SlotMap<AnimationClipAsset, AnimationClipTag> clips;
    SlotMap<PlayerState, AnimationPlayerTag> players;
    std::unordered_map<Guid, AnimationClipHandle, GuidHash> asset_clips;
    std::vector<AnimationPlayerHandle> finished;
    std::vector<Accumulator> accumulators;

    /**
     * @brief Advances one player by a time step, then rebuilds its samples,
     * triggers and status changes. Handles sections, looping, blends, pose
     * capture, root motion, and chaining to the next or queued clip.
     * @param state Player to advance.
     * @param delta Time step in seconds.
     */
    void advance_player(PlayerState& state, float delta);
    [[nodiscard]] AnimationSection
    /**
     * @brief Resolves the section a player wants into clamped times for a clip.
     * @param player Player that holds the wanted section.
     * @param asset Clip the section applies to.
     * @return The section; inactive and covering the whole clip if none is
     * wanted.
     */
    resolve_section(AnimationPlayer& player,
                    const AnimationClipAsset& asset) const;
    /**
     * @brief Finds or creates the accumulator of a property.
     * @param target Target the property belongs to.
     * @param kind Kind of track the property is animated by.
     * @return The accumulator, which stays valid until the next one is created.
     */
    Accumulator& accumulator(std::string_view target, AnimationTrackKind kind);
    /**
     * @brief Adds a weighted position or scale sample of a track.
     * @param track Track to sample.
     * @param at Time and weight of the sample.
     */
    void accumulate_vector(const AnimationTrack& track, Contribution at);
    /**
     * @brief Blends a rotation sample of a track into its accumulator by
     * spherical interpolation.
     * @param track Track to sample.
     * @param at Time and weight of the sample.
     */
    void accumulate_rotation(const AnimationTrack& track, Contribution at);
    /**
     * @brief Takes a flag sample of a track when it outweighs those accumulated
     * so far.
     * @param track Track to sample.
     * @param at Time and weight of the sample.
     */
    void accumulate_flag(const AnimationTrack& track, Contribution at);
    /**
     * @brief Accumulates every enabled track of a playback at its position.
     * @param playback Playback to sample.
     * @param skip_target Target whose tracks are left to root motion, except
     * active tracks; empty to skip none.
     * @param weight Blend weight; nothing is sampled when it is not positive.
     */
    void sample_playback(const AnimationPlayer::Playback& playback,
                         std::string_view skip_target, float weight);
    /**
     * @brief Accumulates a captured pose.
     * @param capture Captured pose to blend out from.
     * @param weight Blend weight; nothing is accumulated when it is not
     * positive.
     */
    void sample_capture(const AnimationPlayer::Capture& capture, float weight);
    /**
     * @brief Computes the root motion of the root target over a range and adds
     * it to the player's running total.
     * @param player Player that receives the motion.
     * @param asset Clip being played.
     * @param range Time range that was traversed.
     */
    void collect_root_motion(AnimationPlayer& player,
                             const AnimationClipAsset& asset,
                             const AnimationRange& range);
    /**
     * @brief Converts the accumulators into the player's output samples.
     * @param state Player that receives the samples.
     */
    void emit(PlayerState& state);
};

AnimationWorld::Impl::Accumulator&
AnimationWorld::Impl::accumulator(std::string_view target,
                                  AnimationTrackKind kind) {
    for (Accumulator& candidate : accumulators) {
        if (candidate.kind == kind && candidate.target == target) {
            return candidate;
        }
    }
    accumulators.push_back(Accumulator{std::string{target}, kind, Vec3{},
                                       Quat{}, true, 0.0F, 0.0F});
    return accumulators.back();
}

void AnimationWorld::Impl::accumulate_vector(const AnimationTrack& track,
                                             Contribution at) {
    Accumulator& found = accumulator(track.target, track.kind);
    found.vector =
        found.vector +
        (sample_animation_vector(track, at.time,
                                 animation_track_rest_vector(track.kind)) *
         at.weight);
    found.weight += at.weight;
}

void AnimationWorld::Impl::accumulate_rotation(const AnimationTrack& track,
                                               Contribution at) {
    Accumulator& found = accumulator(track.target, track.kind);
    const Quat value = sample_animation_rotation(track, at.time, Quat{});
    const float total = found.weight + at.weight;
    found.rotation = found.weight <= 0.0F
                         ? value
                         : slerp(found.rotation, value,
                                 total > 0.0F ? at.weight / total : 0.0F);
    found.weight = total;
}

void AnimationWorld::Impl::accumulate_flag(const AnimationTrack& track,
                                           Contribution at) {
    Accumulator& found = accumulator(track.target, track.kind);
    if (at.weight > found.best) {
        found.flag = sample_animation_flag(track, at.time, true);
        found.best = at.weight;
    }
    found.weight += at.weight;
}

void AnimationWorld::Impl::sample_playback(
    const AnimationPlayer::Playback& playback, std::string_view skip_target,
    float weight) {
    const AnimationClipAsset* asset = clips.find(playback.clip);
    if (asset == nullptr || weight <= 0.0F) {
        return;
    }
    for (const AnimationTrack& track : asset->tracks) {
        if (!track.enabled || track.kind == AnimationTrackKind::Event) {
            continue;
        }
        if (!skip_target.empty() && track.target == skip_target &&
            track.kind != AnimationTrackKind::Active) {
            continue;
        }
        switch (track.kind) {
        case AnimationTrackKind::Position:
        case AnimationTrackKind::Scale:
            accumulate_vector(track, Contribution{playback.position, weight});
            break;
        case AnimationTrackKind::Rotation:
            accumulate_rotation(track, Contribution{playback.position, weight});
            break;
        case AnimationTrackKind::Active:
            accumulate_flag(track, Contribution{playback.position, weight});
            break;
        case AnimationTrackKind::Event:
            break;
        }
    }
}

void AnimationWorld::Impl::sample_capture(
    const AnimationPlayer::Capture& capture, float weight) {
    if (weight <= 0.0F) {
        return;
    }
    for (const AnimationSample& sample : capture.samples) {
        Accumulator& found = accumulator(sample.target, sample.kind);
        const float total = found.weight + weight;
        switch (sample.kind) {
        case AnimationTrackKind::Position:
        case AnimationTrackKind::Scale:
            found.vector = found.vector + (sample.vector * weight);
            break;
        case AnimationTrackKind::Rotation:
            found.rotation = found.weight <= 0.0F
                                 ? sample.rotation
                                 : slerp(found.rotation, sample.rotation,
                                         total > 0.0F ? weight / total : 0.0F);
            break;
        case AnimationTrackKind::Active:
            if (weight > found.best) {
                found.flag = sample.flag;
                found.best = weight;
            }
            break;
        case AnimationTrackKind::Event:
            break;
        }
        found.weight = total;
    }
}

void AnimationWorld::Impl::collect_root_motion(AnimationPlayer& player,
                                               const AnimationClipAsset& asset,
                                               const AnimationRange& range) {
    player.root_motion_ = AnimationRootMotion{};
    if (player.root_motion_target_.empty()) {
        return;
    }
    for (const AnimationTrack& track : asset.tracks) {
        if (!track.enabled || track.target != player.root_motion_target_) {
            continue;
        }
        if (track.kind == AnimationTrackKind::Position) {
            const Vec3 first =
                sample_animation_vector(track, range.from, Vec3{});
            const Vec3 last = sample_animation_vector(track, range.to, Vec3{});
            const Vec3 delta =
                range.wrapped
                    ? (sample_animation_vector(track, range.high, Vec3{}) -
                       first) +
                          (last -
                           sample_animation_vector(track, range.low, Vec3{}))
                    : last - first;
            player.root_motion_.position = player.root_motion_.position + delta;
        } else if (track.kind == AnimationTrackKind::Rotation) {
            const Quat first =
                sample_animation_rotation(track, range.from, Quat{});
            const Quat last =
                sample_animation_rotation(track, range.to, Quat{});
            Quat delta = conjugate(first) * last;
            if (range.wrapped) {
                const Quat high =
                    sample_animation_rotation(track, range.high, Quat{});
                const Quat low =
                    sample_animation_rotation(track, range.low, Quat{});
                delta = (conjugate(first) * high) * (conjugate(low) * last);
            }
            player.root_motion_.rotation =
                normalize(player.root_motion_.rotation * delta);
        }
    }
    player.root_motion_total_.position =
        player.root_motion_total_.position + player.root_motion_.position;
    player.root_motion_total_.rotation = normalize(
        player.root_motion_total_.rotation * player.root_motion_.rotation);
}

void AnimationWorld::Impl::emit(PlayerState& state) {
    for (const Accumulator& accumulator : accumulators) {
        if (accumulator.weight <= 0.0F) {
            continue;
        }
        AnimationSample sample;
        sample.target = accumulator.target;
        sample.kind = accumulator.kind;
        sample.vector = accumulator.vector / accumulator.weight;
        sample.rotation = normalize(accumulator.rotation);
        sample.flag = accumulator.flag;
        state.samples.push_back(std::move(sample));
    }
}

AnimationSection
AnimationWorld::Impl::resolve_section(AnimationPlayer& player,
                                      const AnimationClipAsset& asset) const {
    const float length = std::max(asset.duration_seconds, 0.0F);
    AnimationSection section{0.0F, length, false};
    if (!player.section_wanted_) {
        return section;
    }
    if (player.section_by_marker_) {
        const AnimationMarker* from =
            find_animation_marker(asset, player.section_from_marker_);
        const AnimationMarker* to =
            find_animation_marker(asset, player.section_to_marker_);
        section.from = from != nullptr ? from->time : 0.0F;
        section.to = to != nullptr ? to->time : length;
    } else {
        section.from =
            player.section_from_ < 0.0F ? 0.0F : player.section_from_;
        section.to = player.section_to_ < 0.0F ? length : player.section_to_;
    }
    section.from = std::clamp(section.from, 0.0F, length);
    section.to = std::clamp(section.to, 0.0F, length);
    if (section.to < section.from) {
        std::swap(section.from, section.to);
    }
    section.active = true;
    return section;
}

void AnimationWorld::Impl::advance_player(PlayerState& state, float delta) {
    AnimationPlayer& player = state.player;
    state.samples.clear();
    state.triggers.clear();
    state.status.clear();
    player.finished_ = false;
    if (!player.enabled_) {
        return;
    }
    const AnimationClipAsset* asset = clips.find(player.current_.clip);
    if (asset == nullptr) {
        return;
    }
    if (player.started_) {
        player.started_ = false;
        state.status.push_back(AnimationStatusChange{player.current_.name,
                                                     AnimationStatus::Started});
    }
    const AnimationSection section = resolve_section(player, *asset);
    player.section_ = section;
    player.current_.length = asset->duration_seconds;
    const bool seeked = player.seeked_;
    player.seeked_ = false;
    player.seek_update_ = false;

    const float step = player.playing_ && !seeked
                           ? delta * player.speed_scale_ * player.current_.speed
                           : 0.0F;
    const float from =
        std::clamp(player.current_.position, section.from, section.to);
    float to = from + step;
    bool wrapped = false;
    if (step != 0.0F) {
        const float span = section.to - section.from;
        switch (asset->loop) {
        case AnimationLoopMode::None:
            if (to >= section.to) {
                to = section.to;
                player.finished_ = true;
            } else if (to <= section.from) {
                to = section.from;
                player.finished_ = true;
            }
            break;
        case AnimationLoopMode::Linear:
            if (to > section.to || to < section.from) {
                to = section.from + wrapped_position(to - section.from, span);
                wrapped = true;
            }
            break;
        case AnimationLoopMode::PingPong:
            if (to > section.to) {
                to = section.to;
                player.current_.speed = -player.current_.speed;
            } else if (to < section.from) {
                to = section.from;
                player.current_.speed = -player.current_.speed;
            }
            break;
        }
    }
    player.current_.position = std::clamp(to, section.from, section.to);

    float blended = 0.0F;
    for (AnimationPlayer::Blend& blend : player.blends_) {
        blend.left = std::max(blend.left - std::abs(delta), 0.0F);
        blend.playback.position =
            std::clamp(blend.playback.position +
                           (delta * player.speed_scale_ * blend.playback.speed),
                       0.0F, blend.playback.length);
        blended += blend.seconds > 0.0F ? blend.left / blend.seconds : 0.0F;
    }
    std::erase_if(player.blends_, [](const AnimationPlayer::Blend& blend) {
        return blend.left <= 0.0F;
    });
    float captured = 0.0F;
    if (player.capture_.left > 0.0F && player.capture_.seconds > 0.0F) {
        player.capture_.left =
            std::max(player.capture_.left - std::abs(delta), 0.0F);
        captured =
            animation_ease_curve(player.capture_.left / player.capture_.seconds,
                                 player.capture_.easing);
        if (player.capture_.left <= 0.0F) {
            player.capture_ = AnimationPlayer::Capture{};
        }
    }
    blended = std::clamp(blended + captured, 0.0F, 1.0F);

    accumulators.clear();
    sample_playback(player.current_, player.root_motion_target_,
                    1.0F - blended);
    for (const AnimationPlayer::Blend& blend : player.blends_) {
        sample_playback(blend.playback, player.root_motion_target_,
                        blend.seconds > 0.0F ? blend.left / blend.seconds
                                             : 0.0F);
    }
    sample_capture(player.capture_, captured);
    emit(state);

    const AnimationRange range{from, player.current_.position, section.from,
                               section.to, wrapped};
    collect_root_motion(player, *asset,
                        step != 0.0F ? range
                                     : AnimationRange{from, from, section.from,
                                                      section.to, false});

    if (step != 0.0F && blended < 1.0F) {
        for (const AnimationTrack& track : asset->tracks) {
            if (!track.enabled || track.kind != AnimationTrackKind::Event) {
                continue;
            }
            for (const std::size_t index :
                 animation_keys_in_range(track, range)) {
                state.triggers.push_back(AnimationTrigger{
                    player.current_.name, track.target, track.keys[index].event,
                    track.keys[index].time});
            }
        }
    }

    player.capture_pending_ = false;
    if (!player.finished_) {
        return;
    }
    state.status.push_back(
        AnimationStatusChange{player.current_.name, AnimationStatus::Finished});
    const std::string_view following = player.next(player.current_.name);
    if (!following.empty() && player.has_clip(following)) {
        player.play(following);
    } else if (!player.queue_.empty()) {
        const std::string wanted = player.queue_.front();
        player.queue_.erase(player.queue_.begin());
        player.play(wanted);
    } else {
        player.playing_ = false;
        return;
    }
    if (player.started_) {
        player.started_ = false;
        state.status.push_back(AnimationStatusChange{player.current_.name,
                                                     AnimationStatus::Started});
    }
}

AnimationWorld::AnimationWorld() : impl_{std::make_unique<Impl>()} {}

AnimationWorld::~AnimationWorld() = default;

AnimationWorld::AnimationWorld(AnimationWorld&&) noexcept = default;

AnimationWorld& AnimationWorld::operator=(AnimationWorld&&) noexcept = default;

AnimationClipHandle AnimationWorld::add_clip(AnimationClipAsset clip) {
    return impl_->clips.emplace(std::move(clip));
}

bool AnimationWorld::has_clip(AnimationClipHandle handle) const noexcept {
    return impl_->clips.contains(handle);
}

const AnimationClipAsset&
AnimationWorld::clip(AnimationClipHandle handle) const {
    return impl_->clips.at(handle);
}

void AnimationWorld::destroy_clip(AnimationClipHandle handle) {
    if (!impl_->clips.contains(handle)) {
        return;
    }
    std::erase_if(impl_->asset_clips, [handle](const auto& entry) {
        return entry.second == handle;
    });
    impl_->clips.erase(handle);
}

std::span<const AnimationClipHandle> AnimationWorld::clips() const noexcept {
    return impl_->clips.handles();
}

AnimationClipHandle AnimationWorld::find_asset_clip(Guid asset) const noexcept {
    const auto found = impl_->asset_clips.find(asset);
    return found == impl_->asset_clips.end() ? AnimationClipHandle{}
                                             : found->second;
}

void AnimationWorld::bind_asset_clip(Guid asset, AnimationClipHandle handle) {
    if (asset.valid()) {
        impl_->asset_clips[asset] = handle;
    }
}

AnimationPlayerHandle AnimationWorld::create_player() {
    return impl_->players.emplace();
}

bool AnimationWorld::has_player(AnimationPlayerHandle handle) const noexcept {
    return impl_->players.contains(handle);
}

AnimationPlayer& AnimationWorld::player(AnimationPlayerHandle handle) {
    return impl_->players.at(handle).player;
}

const AnimationPlayer&
AnimationWorld::player(AnimationPlayerHandle handle) const {
    return impl_->players.at(handle).player;
}

void AnimationWorld::destroy_player(AnimationPlayerHandle handle) {
    if (impl_->players.contains(handle)) {
        impl_->players.erase(handle);
    }
}

std::span<const AnimationPlayerHandle>
AnimationWorld::players() const noexcept {
    return impl_->players.handles();
}

void AnimationWorld::advance(AnimationPlayerHandle handle,
                             float delta_seconds) {
    impl_->finished.clear();
    Impl::PlayerState* state = impl_->players.find(handle);
    if (state == nullptr) {
        return;
    }
    impl_->advance_player(*state, delta_seconds);
    if (state->player.finished()) {
        impl_->finished.push_back(handle);
    }
}

void AnimationWorld::advance(float delta_seconds) {
    impl_->finished.clear();
    for (const AnimationPlayerHandle handle : impl_->players.handles()) {
        Impl::PlayerState& state = impl_->players.at(handle);
        impl_->advance_player(state, delta_seconds);
        if (state.player.finished()) {
            impl_->finished.push_back(handle);
        }
    }
}

std::span<const AnimationSample>
AnimationWorld::samples(AnimationPlayerHandle handle) const noexcept {
    const Impl::PlayerState* state = impl_->players.find(handle);
    return state == nullptr ? std::span<const AnimationSample>{}
                            : std::span<const AnimationSample>{state->samples};
}

std::span<const AnimationTrigger>
AnimationWorld::triggers(AnimationPlayerHandle handle) const noexcept {
    const Impl::PlayerState* state = impl_->players.find(handle);
    return state == nullptr
               ? std::span<const AnimationTrigger>{}
               : std::span<const AnimationTrigger>{state->triggers};
}

void AnimationWorld::apply_capture(AnimationPlayerHandle handle,
                                   std::span<const AnimationSample> pose) {
    Impl::PlayerState* state = impl_->players.find(handle);
    if (state == nullptr || !state->player.capture_pending_) {
        return;
    }
    AnimationPlayer& player = state->player;
    player.capture_.samples.assign(pose.begin(), pose.end());
    player.capture_.seconds = player.capture_duration_;
    player.capture_.left = player.capture_duration_;
    player.capture_.easing = player.capture_easing_wanted_;
    player.capture_pending_ = false;
    player.blends_.clear();
}

std::span<const AnimationStatusChange>
AnimationWorld::status_changes(AnimationPlayerHandle handle) const noexcept {
    const Impl::PlayerState* state = impl_->players.find(handle);
    return state == nullptr
               ? std::span<const AnimationStatusChange>{}
               : std::span<const AnimationStatusChange>{state->status};
}

std::span<const AnimationPlayerHandle>
AnimationWorld::finished() const noexcept {
    return impl_->finished;
}

} // namespace voxel
