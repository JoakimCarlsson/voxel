#pragma once

#include <cstdint>
#include <filesystem>
#include <span>
#include <string>
#include <string_view>
#include <vector>
#include <voxel/guid.hpp>
#include <voxel/math.hpp>

namespace voxel {

inline constexpr std::uint32_t animation_clip_format_version = 1;
inline constexpr std::string_view animation_clip_extension = ".anim";
inline constexpr float animation_default_step_seconds = 1.0F / 30.0F;

enum class AnimationTrackKind : std::uint8_t {
    Position,
    Rotation,
    Scale,
    Active,
    Event
};

enum class AnimationInterpolation : std::uint8_t { Nearest, Linear, Cubic };

enum class AnimationLoopMode : std::uint8_t { None, Linear, PingPong };

enum class AnimationTransition : std::uint8_t {
    Linear,
    Sine,
    Quad,
    Cubic,
    Expo,
    Circ,
    Back
};

enum class AnimationEase : std::uint8_t { In, Out, InOut, OutIn };

struct AnimationEasing {
    AnimationTransition transition{AnimationTransition::Linear};
    AnimationEase ease{AnimationEase::InOut};

    [[nodiscard]] bool
    operator==(const AnimationEasing&) const noexcept = default;
};

inline constexpr Vec3 animation_default_scale{1.0F, 1.0F, 1.0F};

[[nodiscard]] std::string_view
animation_track_kind_key(AnimationTrackKind kind) noexcept;
[[nodiscard]] AnimationTrackKind
animation_track_kind_from_key(std::string_view key) noexcept;
[[nodiscard]] std::string_view
animation_interpolation_key(AnimationInterpolation interpolation) noexcept;
[[nodiscard]] AnimationInterpolation
animation_interpolation_from_key(std::string_view key) noexcept;
[[nodiscard]] std::string_view
animation_loop_mode_key(AnimationLoopMode mode) noexcept;
[[nodiscard]] AnimationLoopMode
animation_loop_mode_from_key(std::string_view key) noexcept;
[[nodiscard]] std::string_view
animation_transition_key(AnimationTransition transition) noexcept;
[[nodiscard]] AnimationTransition
animation_transition_from_key(std::string_view key) noexcept;
[[nodiscard]] std::string_view animation_ease_key(AnimationEase ease) noexcept;
[[nodiscard]] AnimationEase
animation_ease_from_key(std::string_view key) noexcept;
[[nodiscard]] bool animation_track_is_vector(AnimationTrackKind kind) noexcept;
[[nodiscard]] Vec3
animation_track_rest_vector(AnimationTrackKind kind) noexcept;
[[nodiscard]] float animation_ease_curve(float blend,
                                         AnimationEasing easing) noexcept;

struct AnimationKey {
    float time{};
    Vec3 vector{};
    Quat rotation{};
    bool flag{true};
    std::string event;
    AnimationEasing easing{};

    [[nodiscard]] bool operator==(const AnimationKey&) const noexcept = default;
};

struct AnimationTrack {
    AnimationTrackKind kind{AnimationTrackKind::Position};
    AnimationInterpolation interpolation{AnimationInterpolation::Linear};
    std::string target;
    bool enabled{true};
    std::vector<AnimationKey> keys;

    [[nodiscard]] bool
    operator==(const AnimationTrack&) const noexcept = default;
};

struct AnimationMarker {
    std::string name;
    float time{};

    [[nodiscard]] bool
    operator==(const AnimationMarker&) const noexcept = default;
};

struct AnimationClipAsset {
    Guid id{};
    std::string name;
    float duration_seconds{1.0F};
    AnimationLoopMode loop{AnimationLoopMode::None};
    float step_seconds{animation_default_step_seconds};
    std::vector<AnimationTrack> tracks;
    std::vector<AnimationMarker> markers;

    [[nodiscard]] bool
    operator==(const AnimationClipAsset&) const noexcept = default;
};

void sort_animation_keys(AnimationTrack& track);
std::size_t set_animation_key(AnimationTrack& track, AnimationKey key);
bool erase_animation_key(AnimationTrack& track, float time);
[[nodiscard]] std::size_t find_animation_key(const AnimationTrack& track,
                                             float time) noexcept;

void sort_animation_markers(AnimationClipAsset& clip);
void set_animation_marker(AnimationClipAsset& clip, AnimationMarker marker);
bool erase_animation_marker(AnimationClipAsset& clip, std::string_view name);
[[nodiscard]] const AnimationMarker*
find_animation_marker(const AnimationClipAsset& clip,
                      std::string_view name) noexcept;

[[nodiscard]] Vec3 sample_animation_vector(const AnimationTrack& track,
                                           float time, Vec3 fallback) noexcept;
[[nodiscard]] Quat sample_animation_rotation(const AnimationTrack& track,
                                             float time,
                                             Quat fallback) noexcept;
[[nodiscard]] bool sample_animation_flag(const AnimationTrack& track,
                                         float time, bool fallback) noexcept;

struct AnimationRange {
    float from{};
    float to{};
    float low{};
    float high{};
    bool wrapped{};
};

[[nodiscard]] std::vector<std::size_t>
animation_keys_in_range(const AnimationTrack& track,
                        const AnimationRange& range);

[[nodiscard]] std::string
write_animation_clip_text(const AnimationClipAsset& clip);
[[nodiscard]] AnimationClipAsset
read_animation_clip_text(std::string_view source);
[[nodiscard]] AnimationClipAsset
load_animation_clip(const std::filesystem::path& path);
Guid save_animation_clip(const AnimationClipAsset& clip,
                         const std::filesystem::path& path,
                         const std::filesystem::path& backup_directory = {});

[[nodiscard]] std::vector<std::string>
validate_animation_clip(const AnimationClipAsset& clip);

} // namespace voxel
