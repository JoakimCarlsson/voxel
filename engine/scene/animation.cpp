#include "scene/animation_bridge.hpp"

#include <cstring>
#include <stdexcept>
#include <string>
#include <tuple>
#include <unordered_map>
#include <utility>
#include <vector>
#include <voxel/animation.hpp>

namespace voxel {
namespace {

/**
 * @brief Views a string as the bytes the bridge takes.
 * @param text String to view.
 * @return Pointer to its first byte.
 */
[[nodiscard]] const std::uint8_t* bytes_of(std::string_view text) noexcept {
    return reinterpret_cast<const std::uint8_t*>(text.data());
}

/**
 * @brief Converts a handle to its bridge layout.
 * @param handle Handle to convert.
 * @return The bridge handle.
 */
template <class Tag>
[[nodiscard]] VoxelAnimationHandle to_bridge(Handle<Tag> handle) noexcept {
    return VoxelAnimationHandle{handle.index, handle.generation};
}

/**
 * @brief Converts a bridge handle to a typed one.
 * @param handle Bridge handle.
 * @return The typed handle.
 */
template <class Tag>
[[nodiscard]] Handle<Tag> from_bridge(VoxelAnimationHandle handle) noexcept {
    return Handle<Tag>{handle.index, handle.generation};
}

/**
 * @brief Packs a handle into a map key.
 * @param handle Handle to pack.
 * @return Key made of the generation and the index.
 */
template <class Tag>
[[nodiscard]] std::uint64_t key_of(Handle<Tag> handle) noexcept {
    return (static_cast<std::uint64_t>(handle.generation) << 32U) |
           handle.index;
}

/**
 * @brief Converts play options to their bridge layout.
 * @param options Options to convert.
 * @return The bridge options.
 */
[[nodiscard]] VoxelAnimationPlayOptions
to_bridge(const AnimationPlay& options) noexcept {
    return VoxelAnimationPlayOptions{options.blend_seconds, options.speed,
                                     options.from_end ? 1U : 0U};
}

/**
 * @brief Reads a string out of the text an output points into.
 * @param text First byte of the text.
 * @param offset Where the string starts.
 * @param length How long the string is.
 * @return The string.
 */
[[nodiscard]] std::string read_span(const std::uint8_t* text,
                                    std::uint32_t offset,
                                    std::uint32_t length) {
    if (length == 0) {
        return {};
    }
    return std::string{reinterpret_cast<const char*>(text) + offset, length};
}

/** Reads the little-endian numbers and strings of a player's text. */
class TextReader final {
  public:
    /**
     * @brief Starts reading a text.
     * @param data First byte.
     * @param size Number of bytes.
     */
    TextReader(const std::uint8_t* data, std::size_t size) noexcept
        : data_{data}, size_{size} {}

    /**
     * @brief Reads a 32-bit number.
     * @return The number, or zero past the end.
     */
    [[nodiscard]] std::uint32_t number() noexcept {
        std::uint32_t value{};
        if (size_ - position_ >= sizeof(value)) {
            std::memcpy(&value, data_ + position_, sizeof(value));
            position_ += sizeof(value);
        }
        return value;
    }

    /**
     * @brief Reads a length-prefixed string.
     * @return The string, or empty past the end.
     */
    [[nodiscard]] std::string string() {
        const std::uint32_t length = number();
        if (size_ - position_ < length) {
            return {};
        }
        std::string value{reinterpret_cast<const char*>(data_) + position_,
                          length};
        position_ += length;
        return value;
    }

  private:
    const std::uint8_t* data_;
    std::size_t size_;
    std::size_t position_{};
};

/**
 * @brief Lists the handles of a world.
 * @param world World token.
 * @param kind Which list: clips, players or finished players.
 * @return The handles.
 */
[[nodiscard]] std::vector<VoxelAnimationHandle>
list_handles(std::uint64_t world, std::uint32_t kind) {
    std::vector<VoxelAnimationHandle> raw(
        voxel_animation_world_list(world, kind, nullptr, 0));
    raw.resize(voxel_animation_world_list(world, kind, raw.data(), raw.size()));
    return raw;
}

/**
 * @brief Converts bridge handles to typed ones.
 * @param raw Bridge handles.
 * @return The typed handles in the same order.
 */
template <class Handle_>
[[nodiscard]] std::vector<Handle_>
typed_handles(const std::vector<VoxelAnimationHandle>& raw) {
    std::vector<Handle_> handles;
    handles.reserve(raw.size());
    for (const VoxelAnimationHandle handle : raw) {
        handles.push_back(Handle_{handle.index, handle.generation});
    }
    return handles;
}

/**
 * @brief Registers a clip with the world.
 * @param world World token.
 * @param clip Clip to register.
 * @return Handle of the stored clip.
 */
[[nodiscard]] VoxelAnimationHandle upload_clip(std::uint64_t world,
                                               const AnimationClipAsset& clip) {
    std::string text;
    const auto span = [&text](std::string_view value) {
        const auto offset = static_cast<std::uint32_t>(text.size());
        text.append(value);
        return std::pair{offset, static_cast<std::uint32_t>(value.size())};
    };
    std::vector<VoxelAnimationTrack> tracks;
    std::vector<VoxelAnimationKey> keys;
    std::vector<VoxelAnimationMarker> markers;
    for (const AnimationTrack& track : clip.tracks) {
        const auto [target_offset, target_length] = span(track.target);
        tracks.push_back(
            VoxelAnimationTrack{static_cast<std::uint32_t>(track.kind),
                                static_cast<std::uint32_t>(track.interpolation),
                                track.enabled ? 1U : 0U,
                                static_cast<std::uint32_t>(track.keys.size()),
                                target_offset, target_length});
        for (const AnimationKey& key : track.keys) {
            VoxelAnimationKey row = animation_bridge_key(key);
            std::tie(row.event_offset, row.event_length) = span(key.event);
            keys.push_back(row);
        }
    }
    for (const AnimationMarker& marker : clip.markers) {
        const auto [name_offset, name_length] = span(marker.name);
        markers.push_back(
            VoxelAnimationMarker{marker.time, name_offset, name_length});
    }
    const VoxelAnimationClipShape shape{
        clip.duration_seconds, static_cast<std::uint32_t>(clip.loop),
        tracks.data(),         tracks.size(),
        keys.data(),           keys.size(),
        markers.data(),        markers.size(),
        bytes_of(text),        text.size()};
    return voxel_animation_world_add_clip(world, &shape);
}

} // namespace

AnimationPlayer::AnimationPlayer(std::uint64_t world,
                                 AnimationPlayerHandle handle)
    : world_{world}, handle_{handle} {
    static_cast<void>(sync());
}

void AnimationPlayer::read_text() {
    VoxelAnimationBuffer buffer{scratch_.data(), scratch_.size(), 0};
    voxel_animation_player_text(world_, to_bridge(handle_), &buffer);
    if (buffer.length > scratch_.size()) {
        scratch_.resize(buffer.length);
        buffer = VoxelAnimationBuffer{scratch_.data(), scratch_.size(), 0};
        voxel_animation_player_text(world_, to_bridge(handle_), &buffer);
    }
    TextReader reader{scratch_.data(), buffer.length};
    current_ = reader.string();
    assigned_ = reader.string();
    autoplay_ = reader.string();
    root_motion_target_ = reader.string();
    queue_.clear();
    for (std::uint32_t count = reader.number(); count > 0; --count) {
        queue_.push_back(reader.string());
    }
    clips_.clear();
    for (std::uint32_t count = reader.number(); count > 0; --count) {
        const std::uint32_t index = reader.number();
        const std::uint32_t generation = reader.number();
        clips_.push_back(AnimationClipEntry{
            reader.string(), AnimationClipHandle{index, generation}});
    }
    next_.clear();
    for (std::uint32_t count = reader.number(); count > 0; --count) {
        std::string from = reader.string();
        next_.push_back(NextEntry{std::move(from), reader.string()});
    }
}

AnimationPlayer::OutputCounts AnimationPlayer::sync() {
    VoxelAnimationPlayerState state{};
    if (voxel_animation_player_state(world_, to_bridge(handle_), &state) == 0) {
        return {};
    }
    enabled_ = (state.flags & 1U) != 0;
    playing_ = (state.flags & 2U) != 0;
    finished_ = (state.flags & 4U) != 0;
    capture_pending_ = (state.flags & 8U) != 0;
    auto_capture_ = (state.flags & 16U) != 0;
    section_wanted_ = (state.flags & 32U) != 0;
    speed_scale_ = state.speed_scale;
    playing_speed_ = state.playing_speed;
    default_blend_seconds_ = state.default_blend_seconds;
    auto_capture_duration_ = state.auto_capture_duration;
    auto_capture_easing_ = AnimationEasing{
        static_cast<AnimationTransition>(state.auto_capture_transition),
        static_cast<AnimationEase>(state.auto_capture_ease)};
    position_ = state.position;
    length_ = state.length;
    current_clip_ = from_bridge<AnimationClipTag>(state.current_clip);
    section_ = AnimationSection{state.section_from, state.section_to,
                                (state.flags & 64U) != 0};
    root_motion_ = AnimationRootMotion{
        Vec3{state.root_motion_position[0], state.root_motion_position[1],
             state.root_motion_position[2]},
        Quat{state.root_motion_rotation[0], state.root_motion_rotation[1],
             state.root_motion_rotation[2], state.root_motion_rotation[3]}};
    root_motion_total_ = AnimationRootMotion{
        Vec3{state.root_total_position[0], state.root_total_position[1],
             state.root_total_position[2]},
        Quat{state.root_total_rotation[0], state.root_total_rotation[1],
             state.root_total_rotation[2], state.root_total_rotation[3]}};
    if (state.text_revision != text_revision_) {
        text_revision_ = state.text_revision;
        read_text();
    }
    return OutputCounts{state.sample_count, state.trigger_count,
                        state.status_count, state.output_text_length};
}

void AnimationPlayer::read_outputs(const OutputCounts& counts) {
    samples_.clear();
    triggers_.clear();
    status_.clear();
    if (counts.samples == 0 && counts.triggers == 0 && counts.status == 0) {
        return;
    }
    std::vector<VoxelAnimationSample> samples(counts.samples);
    std::vector<VoxelAnimationTrigger> triggers(counts.triggers);
    std::vector<VoxelAnimationStatusChange> status(counts.status);
    std::vector<std::uint8_t> text(counts.text);
    const VoxelAnimationOutputs outputs{
        samples.data(), samples.size(), triggers.data(), triggers.size(),
        status.data(),  status.size(),  text.data(),     text.size()};
    if (voxel_animation_player_outputs(world_, to_bridge(handle_), &outputs) ==
        0) {
        return;
    }
    for (const VoxelAnimationSample& row : samples) {
        AnimationSample sample;
        sample.target =
            read_span(text.data(), row.target_offset, row.target_length);
        sample.kind = static_cast<AnimationTrackKind>(row.kind);
        sample.vector = Vec3{row.vector[0], row.vector[1], row.vector[2]};
        sample.rotation = Quat{row.rotation[0], row.rotation[1],
                               row.rotation[2], row.rotation[3]};
        sample.flag = row.flag != 0;
        samples_.push_back(std::move(sample));
    }
    for (const VoxelAnimationTrigger& row : triggers) {
        triggers_.push_back(AnimationTrigger{
            read_span(text.data(), row.clip_offset, row.clip_length),
            read_span(text.data(), row.target_offset, row.target_length),
            read_span(text.data(), row.event_offset, row.event_length),
            row.time});
    }
    for (const VoxelAnimationStatusChange& row : status) {
        status_.push_back(AnimationStatusChange{
            read_span(text.data(), row.clip_offset, row.clip_length),
            row.status == 0 ? AnimationStatus::Started
                            : AnimationStatus::Finished});
    }
}

void AnimationPlayer::add_clip(const std::string& name,
                               AnimationClipHandle clip) {
    voxel_animation_player_add_clip(world_, to_bridge(handle_), bytes_of(name),
                                    name.size(), to_bridge(clip));
    static_cast<void>(sync());
}

void AnimationPlayer::remove_clip(std::string_view name) {
    voxel_animation_player_remove_clip(world_, to_bridge(handle_),
                                       bytes_of(name), name.size());
    static_cast<void>(sync());
}

void AnimationPlayer::clear_clips() {
    voxel_animation_player_clear_clips(world_, to_bridge(handle_));
    static_cast<void>(sync());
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

const AnimationClipEntry*
AnimationPlayer::entry(std::string_view name) const noexcept {
    for (const AnimationClipEntry& candidate : clips_) {
        if (candidate.name == name) {
            return &candidate;
        }
    }
    return nullptr;
}

void AnimationPlayer::set_enabled(bool enabled) noexcept {
    voxel_animation_player_set_enabled(world_, to_bridge(handle_),
                                       enabled ? 1U : 0U);
    static_cast<void>(sync());
}

bool AnimationPlayer::enabled() const noexcept {
    return enabled_;
}

void AnimationPlayer::set_autoplay(const std::string& name) {
    voxel_animation_player_set_autoplay(world_, to_bridge(handle_),
                                        bytes_of(name), name.size());
    static_cast<void>(sync());
}

const std::string& AnimationPlayer::autoplay() const noexcept {
    return autoplay_;
}

void AnimationPlayer::set_speed_scale(float scale) noexcept {
    voxel_animation_player_set_speed_scale(world_, to_bridge(handle_), scale);
    static_cast<void>(sync());
}

float AnimationPlayer::speed_scale() const noexcept {
    return speed_scale_;
}

float AnimationPlayer::playing_speed() const noexcept {
    return playing_speed_;
}

void AnimationPlayer::set_default_blend_seconds(float seconds) noexcept {
    voxel_animation_player_set_default_blend_seconds(world_, to_bridge(handle_),
                                                     seconds);
    static_cast<void>(sync());
}

float AnimationPlayer::default_blend_seconds() const noexcept {
    return default_blend_seconds_;
}

void AnimationPlayer::set_blend_seconds(std::string_view from,
                                        std::string_view to, float seconds) {
    voxel_animation_player_set_blend_seconds(world_, to_bridge(handle_),
                                             bytes_of(from), from.size(),
                                             bytes_of(to), to.size(), seconds);
}

float AnimationPlayer::blend_seconds(std::string_view from,
                                     std::string_view to) const noexcept {
    return voxel_animation_player_blend_seconds(world_, to_bridge(handle_),
                                                bytes_of(from), from.size(),
                                                bytes_of(to), to.size());
}

void AnimationPlayer::set_next(std::string_view from, const std::string& to) {
    voxel_animation_player_set_next(world_, to_bridge(handle_), bytes_of(from),
                                    from.size(), bytes_of(to), to.size());
    static_cast<void>(sync());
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
    const VoxelAnimationPlayOptions raw = to_bridge(options);
    voxel_animation_player_play(world_, to_bridge(handle_), bytes_of(name),
                                name.size(), &raw);
    static_cast<void>(sync());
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
    const VoxelAnimationPlayOptions raw = to_bridge(options);
    voxel_animation_player_play_with_capture(
        world_, to_bridge(handle_), bytes_of(name), name.size(),
        duration_seconds, static_cast<std::uint32_t>(easing.transition),
        static_cast<std::uint32_t>(easing.ease), &raw);
    static_cast<void>(sync());
}

void AnimationPlayer::set_section(AnimationSectionRange range) {
    voxel_animation_player_set_section(world_, to_bridge(handle_), range.from,
                                       range.to);
    static_cast<void>(sync());
}

void AnimationPlayer::set_section_with_markers(AnimationMarkerRange markers) {
    voxel_animation_player_set_section_with_markers(
        world_, to_bridge(handle_), bytes_of(markers.from), markers.from.size(),
        bytes_of(markers.to), markers.to.size());
    static_cast<void>(sync());
}

void AnimationPlayer::reset_section() {
    voxel_animation_player_reset_section(world_, to_bridge(handle_));
    static_cast<void>(sync());
}

bool AnimationPlayer::has_section() const noexcept {
    return section_wanted_;
}

const AnimationSection& AnimationPlayer::section() const noexcept {
    return section_;
}

void AnimationPlayer::set_auto_capture(bool capture) noexcept {
    voxel_animation_player_set_auto_capture(world_, to_bridge(handle_),
                                            capture ? 1U : 0U);
    static_cast<void>(sync());
}

bool AnimationPlayer::auto_capture() const noexcept {
    return auto_capture_;
}

void AnimationPlayer::set_auto_capture_duration(float seconds) noexcept {
    voxel_animation_player_set_auto_capture_duration(world_, to_bridge(handle_),
                                                     seconds);
    static_cast<void>(sync());
}

float AnimationPlayer::auto_capture_duration() const noexcept {
    return auto_capture_duration_;
}

void AnimationPlayer::set_auto_capture_easing(AnimationEasing easing) noexcept {
    voxel_animation_player_set_auto_capture_easing(
        world_, to_bridge(handle_),
        static_cast<std::uint32_t>(easing.transition),
        static_cast<std::uint32_t>(easing.ease));
    static_cast<void>(sync());
}

AnimationEasing AnimationPlayer::auto_capture_easing() const noexcept {
    return auto_capture_easing_;
}

bool AnimationPlayer::capture_pending() const noexcept {
    return capture_pending_;
}

AnimationClipHandle AnimationPlayer::current_clip_handle() const noexcept {
    return current_clip_;
}

void AnimationPlayer::set_root_motion_target(const std::string& target) {
    voxel_animation_player_set_root_motion_target(
        world_, to_bridge(handle_), bytes_of(target), target.size());
    static_cast<void>(sync());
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
    voxel_animation_player_reset_root_motion(world_, to_bridge(handle_));
    static_cast<void>(sync());
}

void AnimationPlayer::queue(const std::string& name) {
    voxel_animation_player_queue(world_, to_bridge(handle_), bytes_of(name),
                                 name.size());
    static_cast<void>(sync());
}

void AnimationPlayer::clear_queue() {
    voxel_animation_player_clear_queue(world_, to_bridge(handle_));
    static_cast<void>(sync());
}

std::span<const std::string> AnimationPlayer::queued() const noexcept {
    return queue_;
}

void AnimationPlayer::pause() {
    voxel_animation_player_pause(world_, to_bridge(handle_));
    static_cast<void>(sync());
}

void AnimationPlayer::stop(bool keep_state) {
    voxel_animation_player_stop(world_, to_bridge(handle_),
                                keep_state ? 1U : 0U);
    static_cast<void>(sync());
}

bool AnimationPlayer::playing() const noexcept {
    return playing_;
}

const std::string& AnimationPlayer::current_clip() const noexcept {
    return current_;
}

const std::string& AnimationPlayer::assigned_clip() const noexcept {
    return assigned_;
}

void AnimationPlayer::seek(float seconds, [[maybe_unused]] bool update) {
    voxel_animation_player_seek(world_, to_bridge(handle_), seconds);
    static_cast<void>(sync());
}

float AnimationPlayer::position() const noexcept {
    return position_;
}

float AnimationPlayer::length() const noexcept {
    return length_;
}

bool AnimationPlayer::finished() const noexcept {
    return finished_;
}

/** State of an animation world: the token of the Rust world, the authored
 * clips and the views of the players. */
struct AnimationWorld::Impl {
    std::uint64_t token{voxel_animation_world_create()};
    std::unordered_map<std::uint64_t, AnimationClipAsset> assets;
    std::unordered_map<std::uint64_t, AnimationPlayer> players;
    std::unordered_map<Guid, AnimationClipHandle, GuidHash> asset_clips;
    std::vector<AnimationClipHandle> clips;
    std::vector<AnimationPlayerHandle> player_handles;
    std::vector<AnimationPlayerHandle> finished;

    Impl() {
        if (token == 0) {
            throw std::runtime_error{"Failed to create the animation world"};
        }
    }
    Impl(const Impl&) = delete;
    Impl& operator=(const Impl&) = delete;
    ~Impl() {
        voxel_animation_world_destroy(token);
    }

    /**
     * @brief Reads which players finished in the latest advance.
     */
    void read_finished() {
        finished = typed_handles<AnimationPlayerHandle>(list_handles(token, 2));
    }

    /**
     * @brief Reads the state and outputs of a player after an advance.
     * @param player Player to read.
     */
    void read_player(AnimationPlayer& player) {
        player.read_outputs(player.sync());
    }
};

AnimationWorld::AnimationWorld() : impl_{std::make_unique<Impl>()} {}

AnimationWorld::~AnimationWorld() = default;

AnimationWorld::AnimationWorld(AnimationWorld&&) noexcept = default;

AnimationWorld& AnimationWorld::operator=(AnimationWorld&&) noexcept = default;

AnimationClipHandle AnimationWorld::add_clip(AnimationClipAsset clip) {
    const auto handle =
        from_bridge<AnimationClipTag>(upload_clip(impl_->token, clip));
    impl_->assets.emplace(key_of(handle), std::move(clip));
    impl_->clips =
        typed_handles<AnimationClipHandle>(list_handles(impl_->token, 0));
    return handle;
}

bool AnimationWorld::has_clip(AnimationClipHandle handle) const noexcept {
    return voxel_animation_world_has_clip(impl_->token, to_bridge(handle)) != 0;
}

const AnimationClipAsset&
AnimationWorld::clip(AnimationClipHandle handle) const {
    const auto found = impl_->assets.find(key_of(handle));
    if (found == impl_->assets.end()) {
        throw std::out_of_range{"Handle does not refer to a live object"};
    }
    return found->second;
}

void AnimationWorld::destroy_clip(AnimationClipHandle handle) {
    if (!has_clip(handle)) {
        return;
    }
    std::erase_if(impl_->asset_clips, [handle](const auto& entry) {
        return entry.second == handle;
    });
    voxel_animation_world_destroy_clip(impl_->token, to_bridge(handle));
    impl_->assets.erase(key_of(handle));
    impl_->clips =
        typed_handles<AnimationClipHandle>(list_handles(impl_->token, 0));
}

std::span<const AnimationClipHandle> AnimationWorld::clips() const noexcept {
    return impl_->clips;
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
    const auto handle = from_bridge<AnimationPlayerTag>(
        voxel_animation_world_create_player(impl_->token));
    impl_->players.emplace(key_of(handle),
                           AnimationPlayer{impl_->token, handle});
    impl_->player_handles =
        typed_handles<AnimationPlayerHandle>(list_handles(impl_->token, 1));
    return handle;
}

bool AnimationWorld::has_player(AnimationPlayerHandle handle) const noexcept {
    return impl_->players.contains(key_of(handle));
}

AnimationPlayer& AnimationWorld::player(AnimationPlayerHandle handle) {
    const auto found = impl_->players.find(key_of(handle));
    if (found == impl_->players.end()) {
        throw std::out_of_range{"Handle does not refer to a live object"};
    }
    return found->second;
}

const AnimationPlayer&
AnimationWorld::player(AnimationPlayerHandle handle) const {
    const auto found = impl_->players.find(key_of(handle));
    if (found == impl_->players.end()) {
        throw std::out_of_range{"Handle does not refer to a live object"};
    }
    return found->second;
}

void AnimationWorld::destroy_player(AnimationPlayerHandle handle) {
    if (!has_player(handle)) {
        return;
    }
    voxel_animation_world_destroy_player(impl_->token, to_bridge(handle));
    impl_->players.erase(key_of(handle));
    impl_->player_handles =
        typed_handles<AnimationPlayerHandle>(list_handles(impl_->token, 1));
}

std::span<const AnimationPlayerHandle>
AnimationWorld::players() const noexcept {
    return impl_->player_handles;
}

void AnimationWorld::advance(AnimationPlayerHandle handle,
                             float delta_seconds) {
    voxel_animation_world_advance(impl_->token, to_bridge(handle),
                                  delta_seconds);
    impl_->read_finished();
    const auto found = impl_->players.find(key_of(handle));
    if (found != impl_->players.end()) {
        impl_->read_player(found->second);
    }
}

void AnimationWorld::advance(float delta_seconds) {
    voxel_animation_world_advance_all(impl_->token, delta_seconds);
    impl_->read_finished();
    for (const AnimationPlayerHandle handle : impl_->player_handles) {
        impl_->read_player(impl_->players.at(key_of(handle)));
    }
}

void AnimationWorld::apply_capture(AnimationPlayerHandle handle,
                                   std::span<const AnimationSample> pose) {
    const auto found = impl_->players.find(key_of(handle));
    if (found == impl_->players.end()) {
        return;
    }
    std::string text;
    std::vector<VoxelAnimationSample> rows;
    rows.reserve(pose.size());
    for (const AnimationSample& sample : pose) {
        rows.push_back(VoxelAnimationSample{
            static_cast<std::uint32_t>(sample.kind),
            sample.flag ? 1U : 0U,
            {sample.vector.x, sample.vector.y, sample.vector.z},
            {sample.rotation.x, sample.rotation.y, sample.rotation.z,
             sample.rotation.w},
            static_cast<std::uint32_t>(text.size()),
            static_cast<std::uint32_t>(sample.target.size())});
        text.append(sample.target);
    }
    voxel_animation_world_apply_capture(impl_->token, to_bridge(handle),
                                        rows.data(), rows.size(),
                                        bytes_of(text), text.size());
    static_cast<void>(found->second.sync());
}

std::span<const AnimationSample>
AnimationWorld::samples(AnimationPlayerHandle handle) const noexcept {
    const auto found = impl_->players.find(key_of(handle));
    return found == impl_->players.end()
               ? std::span<const AnimationSample>{}
               : std::span<const AnimationSample>{found->second.samples_};
}

std::span<const AnimationTrigger>
AnimationWorld::triggers(AnimationPlayerHandle handle) const noexcept {
    const auto found = impl_->players.find(key_of(handle));
    return found == impl_->players.end()
               ? std::span<const AnimationTrigger>{}
               : std::span<const AnimationTrigger>{found->second.triggers_};
}

std::span<const AnimationStatusChange>
AnimationWorld::status_changes(AnimationPlayerHandle handle) const noexcept {
    const auto found = impl_->players.find(key_of(handle));
    return found == impl_->players.end()
               ? std::span<const AnimationStatusChange>{}
               : std::span<const AnimationStatusChange>{found->second.status_};
}

std::span<const AnimationPlayerHandle>
AnimationWorld::finished() const noexcept {
    return impl_->finished;
}

} // namespace voxel
