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
    Active,
    Event
};

enum class AnimationInterpolation : std::uint8_t { Nearest, Linear };

enum class AnimationLoopMode : std::uint8_t { None, Linear, PingPong };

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

struct AnimationKey {
    float time{};
    Vec3 vector{};
    Quat rotation{};
    bool flag{true};
    std::string event;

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

struct AnimationClipAsset {
    Guid id{};
    std::string name;
    float duration_seconds{1.0F};
    AnimationLoopMode loop{AnimationLoopMode::None};
    float step_seconds{animation_default_step_seconds};
    std::vector<AnimationTrack> tracks;

    [[nodiscard]] bool
    operator==(const AnimationClipAsset&) const noexcept = default;
};

void sort_animation_keys(AnimationTrack& track);
std::size_t set_animation_key(AnimationTrack& track, AnimationKey key);
bool erase_animation_key(AnimationTrack& track, float time);
[[nodiscard]] std::size_t find_animation_key(const AnimationTrack& track,
                                             float time) noexcept;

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
    bool wrapped{};
};

[[nodiscard]] std::vector<std::size_t>
animation_keys_in_range(const AnimationTrack& track,
                        const AnimationRange& range, float duration_seconds);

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
