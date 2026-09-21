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

struct AnimationWorld::Impl {
    struct PlayerState {
        AnimationPlayer player;
        std::vector<AnimationSample> samples;
        std::vector<AnimationTrigger> triggers;
    };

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

    void advance_player(PlayerState& state, float delta);
    void sample_playback(const AnimationPlayer::Playback& playback,
                         float weight);
    void emit(PlayerState& state);
};

void AnimationWorld::Impl::sample_playback(
    const AnimationPlayer::Playback& playback, float weight) {
    const AnimationClipAsset* asset = clips.find(playback.clip);
    if (asset == nullptr || weight <= 0.0F) {
        return;
    }
    for (const AnimationTrack& track : asset->tracks) {
        if (!track.enabled || track.kind == AnimationTrackKind::Event) {
            continue;
        }
        Accumulator* found = nullptr;
        for (Accumulator& candidate : accumulators) {
            if (candidate.kind == track.kind &&
                candidate.target == track.target) {
                found = &candidate;
                break;
            }
        }
        if (found == nullptr) {
            accumulators.push_back(Accumulator{track.target, track.kind, Vec3{},
                                               Quat{}, true, 0.0F, 0.0F});
            found = &accumulators.back();
        }
        const float total = found->weight + weight;
        switch (track.kind) {
        case AnimationTrackKind::Position:
            found->vector =
                found->vector +
                sample_animation_vector(track, playback.position, Vec3{}) *
                    weight;
            break;
        case AnimationTrackKind::Rotation: {
            const Quat value =
                sample_animation_rotation(track, playback.position, Quat{});
            found->rotation = found->weight <= 0.0F
                                  ? value
                                  : slerp(found->rotation, value,
                                          total > 0.0F ? weight / total : 0.0F);
            break;
        }
        case AnimationTrackKind::Active:
            if (weight > found->best) {
                found->flag =
                    sample_animation_flag(track, playback.position, true);
                found->best = weight;
            }
            break;
        case AnimationTrackKind::Event:
            break;
        }
        found->weight = total;
    }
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

void AnimationWorld::Impl::advance_player(PlayerState& state, float delta) {
    AnimationPlayer& player = state.player;
    state.samples.clear();
    state.triggers.clear();
    player.finished_ = false;
    if (!player.enabled_) {
        return;
    }
    const AnimationClipAsset* asset = clips.find(player.current_.clip);
    if (asset == nullptr) {
        return;
    }
    player.current_.length = asset->duration_seconds;
    const bool seeked = player.seeked_;
    player.seeked_ = false;
    player.seek_update_ = false;

    const float step = player.playing_ && !seeked
                           ? delta * player.speed_scale_ * player.current_.speed
                           : 0.0F;
    const float from = player.current_.position;
    float to = from + step;
    bool wrapped = false;
    const float length = std::max(asset->duration_seconds, 0.0F);
    if (step != 0.0F) {
        switch (asset->loop) {
        case AnimationLoopMode::None:
            if (to >= length) {
                to = length;
                player.finished_ = true;
            } else if (to <= 0.0F) {
                to = 0.0F;
                player.finished_ = true;
            }
            break;
        case AnimationLoopMode::Linear:
            if (to > length || to < 0.0F) {
                to = wrapped_position(to, length);
                wrapped = true;
            }
            break;
        case AnimationLoopMode::PingPong:
            if (to > length) {
                to = length;
                player.current_.speed = -player.current_.speed;
            } else if (to < 0.0F) {
                to = 0.0F;
                player.current_.speed = -player.current_.speed;
            }
            break;
        }
    }
    player.current_.position = std::clamp(to, 0.0F, length);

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
    blended = std::clamp(blended, 0.0F, 1.0F);

    accumulators.clear();
    sample_playback(player.current_, 1.0F - blended);
    for (const AnimationPlayer::Blend& blend : player.blends_) {
        sample_playback(blend.playback, blend.seconds > 0.0F
                                            ? blend.left / blend.seconds
                                            : 0.0F);
    }
    emit(state);

    if (step != 0.0F && blended < 1.0F) {
        const AnimationRange range{from, player.current_.position, wrapped};
        for (const AnimationTrack& track : asset->tracks) {
            if (!track.enabled || track.kind != AnimationTrackKind::Event) {
                continue;
            }
            for (const std::size_t index :
                 animation_keys_in_range(track, range, length)) {
                state.triggers.push_back(AnimationTrigger{
                    player.current_.name, track.target, track.keys[index].event,
                    track.keys[index].time});
            }
        }
    }

    if (!player.finished_) {
        return;
    }
    const std::string_view following = player.next(player.current_.name);
    if (!following.empty() && player.has_clip(following)) {
        player.play(following);
        return;
    }
    if (!player.queue_.empty()) {
        const std::string wanted = player.queue_.front();
        player.queue_.erase(player.queue_.begin());
        player.play(wanted);
        return;
    }
    player.playing_ = false;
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

std::span<const AnimationPlayerHandle>
AnimationWorld::finished() const noexcept {
    return impl_->finished;
}

} // namespace voxel
