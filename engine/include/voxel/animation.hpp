#pragma once

#include <cstdint>
#include <memory>
#include <span>
#include <string>
#include <string_view>
#include <vector>
#include <voxel/animation_clip.hpp>
#include <voxel/guid.hpp>
#include <voxel/handle.hpp>
#include <voxel/math.hpp>

namespace voxel {

inline constexpr float animation_blend_from_default = -1.0F;

struct AnimationClipEntry {
    std::string name;
    AnimationClipHandle clip{};
};

struct AnimationSample {
    std::string target;
    AnimationTrackKind kind{AnimationTrackKind::Position};
    Vec3 vector{};
    Quat rotation{};
    bool flag{true};
};

struct AnimationPlay {
    float blend_seconds{animation_blend_from_default};
    float speed{1.0F};
    bool from_end{};
};

struct AnimationTrigger {
    std::string clip;
    std::string target;
    std::string event;
    float time{};
};

class AnimationWorld;

class AnimationPlayer final {
  public:
    void add_clip(std::string name, AnimationClipHandle clip);
    void remove_clip(std::string_view name);
    void clear_clips();
    [[nodiscard]] std::span<const AnimationClipEntry> clips() const noexcept;
    [[nodiscard]] AnimationClipHandle
    find_clip(std::string_view name) const noexcept;
    [[nodiscard]] bool has_clip(std::string_view name) const noexcept;

    void set_enabled(bool enabled) noexcept;
    [[nodiscard]] bool enabled() const noexcept;

    void set_autoplay(std::string name);
    [[nodiscard]] const std::string& autoplay() const noexcept;

    void set_speed_scale(float scale) noexcept;
    [[nodiscard]] float speed_scale() const noexcept;
    [[nodiscard]] float playing_speed() const noexcept;

    void set_default_blend_seconds(float seconds) noexcept;
    [[nodiscard]] float default_blend_seconds() const noexcept;
    void set_blend_seconds(std::string_view from, std::string_view to,
                           float seconds);
    [[nodiscard]] float blend_seconds(std::string_view from,
                                      std::string_view to) const noexcept;

    void set_next(std::string_view from, std::string to);
    [[nodiscard]] std::string_view next(std::string_view from) const noexcept;

    void play(std::string_view name = {}, AnimationPlay options = {});
    void play_backwards(std::string_view name = {},
                        float blend_seconds = animation_blend_from_default);
    void queue(std::string name);
    void clear_queue();
    [[nodiscard]] std::span<const std::string> queued() const noexcept;

    void pause();
    void stop(bool keep_state = false);
    [[nodiscard]] bool playing() const noexcept;

    [[nodiscard]] const std::string& current_clip() const noexcept;
    [[nodiscard]] const std::string& assigned_clip() const noexcept;

    void seek(float seconds, bool update = false);
    [[nodiscard]] float position() const noexcept;
    [[nodiscard]] float length() const noexcept;
    [[nodiscard]] bool finished() const noexcept;

  private:
    friend class AnimationWorld;

    struct Playback {
        std::string name;
        AnimationClipHandle clip{};
        float position{};
        float length{};
        float speed{1.0F};
        bool backwards{};
    };

    struct Blend {
        Playback playback;
        float seconds{};
        float left{};
    };

    struct BlendEntry {
        std::string from;
        std::string to;
        float seconds{};
    };

    struct NextEntry {
        std::string from;
        std::string to;
    };

    [[nodiscard]] const AnimationClipEntry*
    entry(std::string_view name) const noexcept;

    std::vector<AnimationClipEntry> clips_;
    std::vector<BlendEntry> blend_times_;
    std::vector<NextEntry> next_;
    std::vector<std::string> queue_;
    std::vector<Blend> blends_;
    Playback current_;
    std::string assigned_;
    std::string autoplay_;
    float speed_scale_{1.0F};
    float default_blend_seconds_{};
    bool enabled_{true};
    bool playing_{};
    bool seeked_{};
    bool seek_update_{};
    bool started_{};
    bool finished_{};
};

class AnimationWorld final {
  public:
    AnimationWorld();
    ~AnimationWorld();

    AnimationWorld(AnimationWorld&&) noexcept;
    AnimationWorld& operator=(AnimationWorld&&) noexcept;
    AnimationWorld(const AnimationWorld&) = delete;
    AnimationWorld& operator=(const AnimationWorld&) = delete;

    [[nodiscard]] AnimationClipHandle add_clip(AnimationClipAsset clip);
    [[nodiscard]] bool has_clip(AnimationClipHandle handle) const noexcept;
    [[nodiscard]] const AnimationClipAsset&
    clip(AnimationClipHandle handle) const;
    void destroy_clip(AnimationClipHandle handle);
    [[nodiscard]] std::span<const AnimationClipHandle> clips() const noexcept;
    [[nodiscard]] AnimationClipHandle
    find_asset_clip(Guid asset) const noexcept;
    void bind_asset_clip(Guid asset, AnimationClipHandle handle);

    [[nodiscard]] AnimationPlayerHandle create_player();
    [[nodiscard]] bool has_player(AnimationPlayerHandle handle) const noexcept;
    [[nodiscard]] AnimationPlayer& player(AnimationPlayerHandle handle);
    [[nodiscard]] const AnimationPlayer&
    player(AnimationPlayerHandle handle) const;
    void destroy_player(AnimationPlayerHandle handle);
    [[nodiscard]] std::span<const AnimationPlayerHandle>
    players() const noexcept;

    void advance(AnimationPlayerHandle handle, float delta_seconds);
    void advance(float delta_seconds);

    [[nodiscard]] std::span<const AnimationSample>
    samples(AnimationPlayerHandle handle) const noexcept;
    [[nodiscard]] std::span<const AnimationTrigger>
    triggers(AnimationPlayerHandle handle) const noexcept;
    [[nodiscard]] std::span<const AnimationPlayerHandle>
    finished() const noexcept;

  private:
    struct Impl;
    std::unique_ptr<Impl> impl_;
};

} // namespace voxel
