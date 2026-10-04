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

/** @brief A named clip slot on a player. */
struct AnimationClipEntry {
    std::string name;
    AnimationClipHandle clip{};
};

/** @brief The value a track produced for one target and property. */
struct AnimationSample {
    std::string target;
    AnimationTrackKind kind{AnimationTrackKind::Position};
    Vec3 vector{};
    Quat rotation{};
    bool flag{true};
};

/** @brief Options for starting playback. */
struct AnimationPlay {
    float blend_seconds{animation_blend_from_default};
    float speed{1.0F};
    bool from_end{};
};

/** @brief A playback section within a clip. */
struct AnimationSection {
    float from{};
    float to{};
    bool active{};

    /**
     * @brief Compares all section members.
     * @return True when every member is equal.
     */
    [[nodiscard]] bool
    operator==(const AnimationSection&) const noexcept = default;
};

/** @brief A section given as times, where a negative bound means the clip edge.
 */
struct AnimationSectionRange {
    float from{-1.0F};
    float to{-1.0F};

    /**
     * @brief Compares both bounds.
     * @return True when both are equal.
     */
    [[nodiscard]] bool
    operator==(const AnimationSectionRange&) const noexcept = default;
};

/** @brief A section given as marker names. */
struct AnimationMarkerRange {
    std::string_view from;
    std::string_view to;

    /**
     * @brief Compares both marker names.
     * @return True when both are equal.
     */
    [[nodiscard]] bool
    operator==(const AnimationMarkerRange&) const noexcept = default;
};

/** @brief Whether a clip started or finished. */
enum class AnimationStatus : std::uint8_t { Started, Finished };

/** @brief A start or finish notification for a clip. */
struct AnimationStatusChange {
    std::string clip;
    AnimationStatus status{AnimationStatus::Started};

    /**
     * @brief Compares clip and status.
     * @return True when both are equal.
     */
    [[nodiscard]] bool
    operator==(const AnimationStatusChange&) const noexcept = default;
};

/** @brief Root motion produced by a player. */
struct AnimationRootMotion {
    Vec3 position{};
    Quat rotation{};

    /**
     * @brief Compares position and rotation.
     * @return True when both are equal.
     */
    [[nodiscard]] bool
    operator==(const AnimationRootMotion&) const noexcept = default;
};

/** @brief An animation event fired by an event track. */
struct AnimationTrigger {
    std::string clip;
    std::string target;
    std::string event;
    float time{};
};

class AnimationWorld;

/** @brief Playback state and settings for a set of named clips. */
class AnimationPlayer final {
  public:
    /**
     * @brief Adds a clip under a name, or rebinds an existing name.
     * @param name Clip slot name.
     * @param clip Clip handle.
     */
    void add_clip(const std::string& name, AnimationClipHandle clip);
    /**
     * @brief Removes the clip slot with a name.
     * @param name Clip slot name.
     */
    void remove_clip(std::string_view name);
    /** @brief Removes every clip slot. */
    void clear_clips();
    /**
     * @brief Returns the clip slots.
     * @return View of all slots.
     */
    [[nodiscard]] std::span<const AnimationClipEntry> clips() const noexcept;
    /**
     * @brief Finds a clip handle by slot name.
     * @param name Clip slot name.
     * @return Handle, or an invalid handle when absent.
     */
    [[nodiscard]] AnimationClipHandle
    find_clip(std::string_view name) const noexcept;
    /**
     * @brief Tells whether a clip slot exists.
     * @param name Clip slot name.
     * @return True when the slot exists.
     */
    [[nodiscard]] bool has_clip(std::string_view name) const noexcept;

    /** @brief Enables or disables the player. */
    void set_enabled(bool enabled) noexcept;
    /**
     * @brief Tells whether the player is enabled.
     * @return True when enabled.
     */
    [[nodiscard]] bool enabled() const noexcept;

    /**
     * @brief Sets the clip played automatically on start.
     * @param name Clip slot name.
     */
    void set_autoplay(const std::string& name);
    /**
     * @brief Returns the autoplay clip name.
     * @return Slot name, empty for none.
     */
    [[nodiscard]] const std::string& autoplay() const noexcept;

    /**
     * @brief Sets the global playback speed multiplier.
     * @param scale Speed multiplier.
     */
    void set_speed_scale(float scale) noexcept;
    /**
     * @brief Returns the global playback speed multiplier.
     * @return Speed multiplier.
     */
    [[nodiscard]] float speed_scale() const noexcept;
    /**
     * @brief Returns the signed speed of the current playback including the
     * scale.
     * @return Effective speed.
     */
    [[nodiscard]] float playing_speed() const noexcept;

    /**
     * @brief Sets the blend time used between clips without a specific pair
     * time.
     * @param seconds Blend duration.
     */
    void set_default_blend_seconds(float seconds) noexcept;
    /**
     * @brief Returns the default blend time.
     * @return Blend duration in seconds.
     */
    [[nodiscard]] float default_blend_seconds() const noexcept;
    /**
     * @brief Sets the blend time for a specific clip pair.
     * @param from Outgoing clip name.
     * @param to Incoming clip name.
     * @param seconds Blend duration.
     */
    void set_blend_seconds(std::string_view from, std::string_view to,
                           float seconds);
    /**
     * @brief Returns the blend time for a clip pair.
     * @param from Outgoing clip name.
     * @param to Incoming clip name.
     * @return Pair time, or the default when none is set.
     */
    [[nodiscard]] float blend_seconds(std::string_view from,
                                      std::string_view to) const noexcept;

    /**
     * @brief Sets the clip that follows another when it finishes.
     * @param from Clip name that finishes.
     * @param to Clip name to play next.
     */
    void set_next(std::string_view from, const std::string& to);
    /**
     * @brief Returns the clip chained after another.
     * @param from Clip name.
     * @return Next clip name, empty for none.
     */
    [[nodiscard]] std::string_view next(std::string_view from) const noexcept;

    /**
     * @brief Starts playing a clip.
     * @param name Clip slot name, empty for the current or assigned clip.
     * @param options Blend, speed and direction.
     */
    void play(std::string_view name = {}, AnimationPlay options = {});
    /**
     * @brief Starts playing a clip backwards from its end.
     * @param name Clip slot name, empty for the current or assigned clip.
     * @param blend_seconds Blend duration, or the default when negative.
     */
    void play_backwards(std::string_view name = {},
                        float blend_seconds = animation_blend_from_default);
    /**
     * @brief Plays only a time section of a clip.
     * @param name Clip slot name.
     * @param range Section bounds in seconds.
     * @param options Blend, speed and direction.
     */
    void play_section(std::string_view name, AnimationSectionRange range,
                      AnimationPlay options = {});
    /**
     * @brief Plays only the section between two markers.
     * @param name Clip slot name.
     * @param markers Start and end marker names.
     * @param options Blend, speed and direction.
     */
    void play_section_with_markers(std::string_view name,
                                   AnimationMarkerRange markers,
                                   AnimationPlay options = {});
    /**
     * @brief Plays a time section of a clip backwards.
     * @param name Clip slot name.
     * @param range Section bounds in seconds.
     * @param blend_seconds Blend duration, or the default when negative.
     */
    void
    play_section_backwards(std::string_view name, AnimationSectionRange range,
                           float blend_seconds = animation_blend_from_default);
    /**
     * @brief Plays the section between two markers backwards.
     * @param name Clip slot name.
     * @param markers Start and end marker names.
     * @param blend_seconds Blend duration, or the default when negative.
     */
    void play_section_with_markers_backwards(
        std::string_view name, AnimationMarkerRange markers,
        float blend_seconds = animation_blend_from_default);
    /**
     * @brief Plays a clip after capturing the current pose and blending from
     * it.
     * @param name Clip slot name.
     * @param duration_seconds Capture blend duration, or the auto capture
     * duration when negative.
     * @param options Blend, speed and direction.
     * @param easing Easing of the capture blend.
     */
    void play_with_capture(std::string_view name = {},
                           float duration_seconds = -1.0F,
                           AnimationPlay options = {},
                           AnimationEasing easing = {});

    /**
     * @brief Restricts playback to a time section.
     * @param range Section bounds in seconds.
     */
    void set_section(AnimationSectionRange range);
    /**
     * @brief Restricts playback to the section between two markers.
     * @param markers Start and end marker names.
     */
    void set_section_with_markers(AnimationMarkerRange markers);
    /** @brief Removes the playback section restriction. */
    void reset_section();
    /**
     * @brief Tells whether a section restriction is set.
     * @return True when a section is set.
     */
    [[nodiscard]] bool has_section() const noexcept;
    /**
     * @brief Returns the resolved playback section.
     * @return Section bounds and whether it is active.
     */
    [[nodiscard]] const AnimationSection& section() const noexcept;

    /**
     * @brief Enables or disables capturing the pose on every clip change.
     * @param capture True to capture automatically.
     */
    void set_auto_capture(bool capture) noexcept;
    /**
     * @brief Tells whether automatic pose capture is on.
     * @return True when enabled.
     */
    [[nodiscard]] bool auto_capture() const noexcept;
    /**
     * @brief Sets the duration of automatic capture blends.
     * @param seconds Blend duration.
     */
    void set_auto_capture_duration(float seconds) noexcept;
    /**
     * @brief Returns the duration of automatic capture blends.
     * @return Duration in seconds.
     */
    [[nodiscard]] float auto_capture_duration() const noexcept;
    /**
     * @brief Sets the easing of automatic capture blends.
     * @param easing Easing to use.
     */
    void set_auto_capture_easing(AnimationEasing easing) noexcept;
    /**
     * @brief Returns the easing of automatic capture blends.
     * @return Configured easing.
     */
    [[nodiscard]] AnimationEasing auto_capture_easing() const noexcept;
    /**
     * @brief Tells whether a pose capture is waiting for the world to supply a
     * pose.
     * @return True when a capture is pending.
     */
    [[nodiscard]] bool capture_pending() const noexcept;
    /**
     * @brief Returns the handle of the clip currently playing.
     * @return Clip handle, invalid when none.
     */
    [[nodiscard]] AnimationClipHandle current_clip_handle() const noexcept;

    /**
     * @brief Sets the target whose position and rotation are extracted as root
     * motion.
     * @param target Track target name.
     */
    void set_root_motion_target(const std::string& target);
    /**
     * @brief Returns the root motion target.
     * @return Target name, empty for none.
     */
    [[nodiscard]] const std::string& root_motion_target() const noexcept;
    /**
     * @brief Returns the root motion produced by the last advance.
     * @return Root motion delta.
     */
    [[nodiscard]] const AnimationRootMotion& root_motion() const noexcept;
    /**
     * @brief Returns the root motion accumulated since the last reset.
     * @return Accumulated root motion.
     */
    [[nodiscard]] const AnimationRootMotion&
    root_motion_accumulator() const noexcept;
    /** @brief Clears the root motion delta and accumulator. */
    void reset_root_motion() noexcept;
    /**
     * @brief Queues a clip to play after the current one finishes.
     * @param name Clip slot name.
     */
    void queue(const std::string& name);
    /** @brief Empties the clip queue. */
    void clear_queue();
    /**
     * @brief Returns the queued clip names.
     * @return View of the queue in play order.
     */
    [[nodiscard]] std::span<const std::string> queued() const noexcept;

    /** @brief Pauses playback, keeping the position. */
    void pause();
    /**
     * @brief Stops playback and clears blends and the queue.
     * @param keep_state True to keep the playback position instead of resetting
     * it.
     */
    void stop(bool keep_state = false);
    /**
     * @brief Tells whether the player is playing.
     * @return True when playing.
     */
    [[nodiscard]] bool playing() const noexcept;

    /**
     * @brief Returns the name of the clip being played.
     * @return Clip name.
     */
    [[nodiscard]] const std::string& current_clip() const noexcept;
    /**
     * @brief Returns the clip name most recently requested.
     * @return Assigned clip name.
     */
    [[nodiscard]] const std::string& assigned_clip() const noexcept;

    /**
     * @brief Moves the playback position.
     * @param seconds Position in seconds.
     * @param update True to re-sample the pose at the new position even when
     * not playing.
     */
    void seek(float seconds, bool update = false);
    /**
     * @brief Returns the playback position.
     * @return Position in seconds.
     */
    [[nodiscard]] float position() const noexcept;
    /**
     * @brief Returns the length of the current clip.
     * @return Length in seconds.
     */
    [[nodiscard]] float length() const noexcept;
    /**
     * @brief Tells whether the last advance finished the clip.
     * @return True when finished.
     */
    [[nodiscard]] bool finished() const noexcept;

  private:
    friend class AnimationWorld;

    /** @brief Clip chained after another. */
    struct NextEntry {
        std::string from;
        std::string to;
    };

    /**
     * @brief Creates the view of a player that lives in a world.
     * @param world Token of the world that owns the player.
     * @param handle Handle of the player in the world.
     */
    AnimationPlayer(std::uint64_t world, AnimationPlayerHandle handle);

    /** @brief How many outputs the latest advance produced. */
    struct OutputCounts {
        std::uint32_t samples{};
        std::uint32_t triggers{};
        std::uint32_t status{};
        std::uint32_t text{};
    };

    /**
     * @brief Reads the player's state and, when they changed, its strings.
     * @return The outputs waiting to be read.
     */
    OutputCounts sync();
    /**
     * @brief Reads the samples, triggers and status changes of the latest
     * advance.
     * @param counts How many of each to read.
     */
    void read_outputs(const OutputCounts& counts);
    /** @brief Reads every string the player holds. */
    void read_text();
    /**
     * @brief Finds a clip slot by name.
     * @param name Clip slot name.
     * @return Pointer to the slot, or null when absent.
     */
    [[nodiscard]] const AnimationClipEntry*
    entry(std::string_view name) const noexcept;

    std::vector<AnimationClipEntry> clips_;
    std::vector<NextEntry> next_;
    std::vector<std::string> queue_;
    std::vector<AnimationSample> samples_;
    std::vector<AnimationTrigger> triggers_;
    std::vector<AnimationStatusChange> status_;
    AnimationSection section_{};
    AnimationRootMotion root_motion_{};
    AnimationRootMotion root_motion_total_{};
    std::string current_;
    std::string assigned_;
    std::string autoplay_;
    std::string root_motion_target_;
    std::vector<std::uint8_t> scratch_;
    std::uint64_t world_{};
    AnimationPlayerHandle handle_{};
    AnimationClipHandle current_clip_{};
    AnimationEasing auto_capture_easing_{};
    float speed_scale_{1.0F};
    float playing_speed_{};
    float default_blend_seconds_{};
    float auto_capture_duration_{};
    float position_{};
    float length_{};
    std::uint32_t text_revision_{};
    bool enabled_{true};
    bool playing_{};
    bool finished_{};
    bool capture_pending_{};
    bool auto_capture_{};
    bool section_wanted_{};
};

/** @brief Owns animation clips and players and advances them. */
class AnimationWorld final {
  public:
    /** @brief Creates an empty world. */
    AnimationWorld();
    /** @brief Destroys the world. */
    ~AnimationWorld();

    /** @brief Moves a world. */
    AnimationWorld(AnimationWorld&&) noexcept;
    /** @brief Move-assigns a world. */
    AnimationWorld& operator=(AnimationWorld&&) noexcept;
    AnimationWorld(const AnimationWorld&) = delete;
    AnimationWorld& operator=(const AnimationWorld&) = delete;

    /**
     * @brief Registers a clip.
     * @param clip Clip to store.
     * @return Handle of the stored clip.
     */
    [[nodiscard]] AnimationClipHandle add_clip(AnimationClipAsset clip);
    /**
     * @brief Tells whether a clip handle is live.
     * @param handle Clip handle.
     * @return True when the clip exists.
     */
    [[nodiscard]] bool has_clip(AnimationClipHandle handle) const noexcept;
    /**
     * @brief Returns a stored clip.
     * @param handle Clip handle.
     * @return The clip asset.
     */
    [[nodiscard]] const AnimationClipAsset&
    clip(AnimationClipHandle handle) const;
    /**
     * @brief Destroys a clip.
     * @param handle Clip handle.
     */
    void destroy_clip(AnimationClipHandle handle);
    /**
     * @brief Returns the live clip handles.
     * @return View of all clip handles.
     */
    [[nodiscard]] std::span<const AnimationClipHandle> clips() const noexcept;
    /**
     * @brief Finds the clip bound to an asset.
     * @param asset Asset identifier.
     * @return Handle, or an invalid handle when unbound.
     */
    [[nodiscard]] AnimationClipHandle
    find_asset_clip(Guid asset) const noexcept;
    /**
     * @brief Binds an asset identifier to a clip handle.
     * @param asset Asset identifier.
     * @param handle Clip handle.
     */
    void bind_asset_clip(Guid asset, AnimationClipHandle handle);

    /**
     * @brief Creates a player.
     * @return Handle of the new player.
     */
    [[nodiscard]] AnimationPlayerHandle create_player();
    /**
     * @brief Tells whether a player handle is live.
     * @param handle Player handle.
     * @return True when the player exists.
     */
    [[nodiscard]] bool has_player(AnimationPlayerHandle handle) const noexcept;
    /**
     * @brief Returns a player for modification.
     * @param handle Player handle.
     * @return The player.
     */
    [[nodiscard]] AnimationPlayer& player(AnimationPlayerHandle handle);
    /**
     * @brief Returns a player for reading.
     * @param handle Player handle.
     * @return The player.
     */
    [[nodiscard]] const AnimationPlayer&
    player(AnimationPlayerHandle handle) const;
    /**
     * @brief Destroys a player.
     * @param handle Player handle.
     */
    void destroy_player(AnimationPlayerHandle handle);
    /**
     * @brief Returns the live player handles.
     * @return View of all player handles.
     */
    [[nodiscard]] std::span<const AnimationPlayerHandle>
    players() const noexcept;

    /**
     * @brief Advances one player and records whether it finished.
     * @param handle Player handle.
     * @param delta_seconds Time step.
     */
    void advance(AnimationPlayerHandle handle, float delta_seconds);
    /**
     * @brief Advances every player and records which finished.
     * @param delta_seconds Time step.
     */
    void advance(float delta_seconds);
    /**
     * @brief Supplies the captured pose a pending capture waits for.
     * @param handle Player handle.
     * @param pose Current pose samples.
     */
    void apply_capture(AnimationPlayerHandle handle,
                       std::span<const AnimationSample> pose);

    /**
     * @brief Returns the samples produced by the last advance.
     * @param handle Player handle.
     * @return View of the samples.
     */
    [[nodiscard]] std::span<const AnimationSample>
    samples(AnimationPlayerHandle handle) const noexcept;
    /**
     * @brief Returns the event triggers fired by the last advance.
     * @param handle Player handle.
     * @return View of the triggers.
     */
    [[nodiscard]] std::span<const AnimationTrigger>
    triggers(AnimationPlayerHandle handle) const noexcept;
    /**
     * @brief Returns the start and finish changes of the last advance.
     * @param handle Player handle.
     * @return View of the status changes.
     */
    [[nodiscard]] std::span<const AnimationStatusChange>
    status_changes(AnimationPlayerHandle handle) const noexcept;
    /**
     * @brief Returns the players that finished in the last advance.
     * @return View of the finished handles.
     */
    [[nodiscard]] std::span<const AnimationPlayerHandle>
    finished() const noexcept;

  private:
    struct Impl;
    std::unique_ptr<Impl> impl_;
};

} // namespace voxel
