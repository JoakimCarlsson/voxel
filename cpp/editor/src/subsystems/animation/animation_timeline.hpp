#pragma once

#include "app/subsystem.hpp"

#include <cstddef>
#include <string>
#include <vector>
#include <voxel/animation_clip.hpp>
#include <voxel/guid.hpp>

namespace voxel::editor {

/** Maps seconds to screen x for the visible span of the timeline. */
struct TimelineLane {
    float left{};
    float right{};
    float seconds_at_left{};
    float pixels_per_second{};

    /**
     * @brief Converts a time to a screen x coordinate.
     * @param seconds Time in seconds.
     * @return The x coordinate in pixels.
     */
    [[nodiscard]] float x_of(float seconds) const noexcept;
    /**
     * @brief Converts a screen x coordinate to a time.
     * @param x Coordinate in pixels.
     * @return The time in seconds; the time at the left edge when the scale is
     * not positive.
     */
    [[nodiscard]] float seconds_at(float x) const noexcept;
};

/** The step and bounds that times snap to when snapping is on. */
struct SnapGrid {
    float step_seconds{};
    float duration_seconds{};
    bool snap{true};
};

/** Whether the playhead is advancing and in which direction (1 forwards, -1
 * backwards). */
struct PlaybackState {
    bool playing{};
    float direction{1.0F};
};

/** A track index and the time at which a key is inserted. */
struct KeySlot {
    std::size_t track{};
    float time{};
};

/**
 * @brief Clamps a time to the clip and, when enabled, rounds it to the step.
 * @param seconds Time to adjust.
 * @param grid Step, duration and snap switch.
 * @return The adjusted time within 0 and the duration.
 */
[[nodiscard]] float snap_seconds(float seconds, SnapGrid grid) noexcept;
/**
 * @brief Moves the playhead according to the clip's loop mode.
 * @param position Current time.
 * @param delta_seconds Elapsed time.
 * @param clip Clip supplying duration and loop mode.
 * @param playback Playing flag and direction; stops at the end of a non-looping
 * clip and reverses at the ends when ping-ponging.
 * @return The new position within 0 and the duration.
 */
[[nodiscard]] float advance_playhead(float position, float delta_seconds,
                                     const AnimationClipAsset& clip,
                                     PlaybackState& playback) noexcept;

/** Panel for editing an `.anim` clip: a timeline of tracks and keys, key and
 * marker editors, with the pose previewed on the scene. */
class AnimationPanel final : public PanelContribution {
  public:
    /** @brief Returns the panel identifier, `animation`. */
    [[nodiscard]] std::string id() const override;
    /** @brief Returns the panel title. */
    [[nodiscard]] std::string title() const override;
    /** @brief Returns the visibility flag, also remembering it so
     * `open_animation_clip` can show the panel. */
    [[nodiscard]] bool* visible() noexcept override;
    /**
     * @brief Loads a requested clip, advances playback, draws every section and
     * applies the preview pose.
     * @param context Editor state.
     */
    void draw(EditorContext& context) override;

  private:
    /** A key addressed by track and key index; `valid` is false when none is
     * chosen. */
    struct KeyRef {
        std::size_t track{};
        std::size_t key{};
        bool valid{};
    };

    /**
     * @brief Loads a clip from the project, resetting playback and selection
     * and recording the error on failure.
     * @param context Editor state providing the asset root.
     * @param relative Project-relative path of the clip.
     */
    void load(EditorContext& context, const std::string& relative);
    /**
     * @brief Saves the clip, rescans assets and logs the outcome.
     * @param context Editor state.
     */
    void save(EditorContext& context);
    /**
     * @brief Saves a dirty clip on Ctrl+S while the panel is focused, taking
     * the shortcut from the document save action.
     * @param context Editor state.
     */
    void poll_save(EditorContext& context);

    /**
     * @brief Draws transport buttons, time, snap, step, zoom, save and revert
     * controls and the clip name, duration and loop settings.
     * @param context Editor state.
     */
    void draw_toolbar(EditorContext& context);
    /**
     * @brief Draws the add-track menu, ruler, track rows, markers and playhead,
     * handling zoom, scroll and key deletion.
     * @param context Editor state.
     */
    void draw_timeline(EditorContext& context);
    /**
     * @brief Draws the time ruler and scrubs the playhead while it is dragged.
     * @param lane Visible time span.
     * @param height Ruler height in pixels.
     */
    void draw_ruler(const TimelineLane& lane, float height);
    /**
     * @brief Draws one track lane with its keys, handling key selection,
     * insertion, dragging and the context menu.
     * @param context Editor state.
     * @param index Track index; ignored when out of range.
     * @param lane Visible time span.
     * @param height Row height in pixels.
     */
    void draw_track(EditorContext& context, std::size_t index,
                    const TimelineLane& lane, float height);
    /**
     * @brief Draws a track's enable box, key button, label and context menu for
     * interpolation, target and removal.
     * @param context Editor state.
     * @param index Track index.
     */
    void draw_track_header(EditorContext& context, std::size_t index);
    /**
     * @brief Draws the editor of the selected key's time, value and easing, and
     * its delete and key-from-selection buttons.
     * @param context Editor state.
     */
    void draw_selected_key(EditorContext& context);
    /**
     * @brief Draws the clip's named markers as vertical lines over the lanes.
     * @param lane Visible time span.
     * @param top Top of the lines.
     * @param height Length of the lines.
     */
    void draw_markers(const TimelineLane& lane, float top, float height);
    /** @brief Draws the marker name input, the add-at-playhead button and the
     * list of markers with go, delete and time controls. */
    void draw_marker_list();
    /**
     * @brief Draws the playhead line and head when it lies inside the lane.
     * @param lane Visible time span.
     * @param top Top of the line.
     * @param bottom Bottom of the line.
     */
    void draw_playhead(const TimelineLane& lane, float top, float bottom) const;

    /**
     * @brief Advances the playhead by playback time.
     * @param delta_seconds Elapsed time.
     */
    void advance(float delta_seconds);
    /**
     * @brief Inserts or replaces a key on a track and selects it.
     * @param context Editor state; the key value comes from the selected entity
     * when there is one, otherwise from sampling the track.
     * @param slot Track index and time, snapped to the grid.
     */
    void insert_key(EditorContext& context, KeySlot slot);
    /** @brief Removes the selected key and clears the selection. */
    void erase_selected();
    /**
     * @brief Snaps a time using the clip's step and the snap setting.
     * @param seconds Time to adjust.
     * @return The adjusted time.
     */
    [[nodiscard]] float snapped(float seconds) const noexcept;

    /**
     * @brief Poses the preview scene at the playhead by sampling the clip's
     * enabled tracks onto their targets.
     * @param context Editor state.
     */
    void apply_preview(EditorContext& context);
    /**
     * @brief Resets every node posed by the preview back to its authored state.
     * @param context Editor state.
     */
    void restore_preview(EditorContext& context);
    /**
     * @brief Finds the entity whose animation player uses this clip, preferring
     * the selected one.
     * @param context Editor state.
     * @return The player entity, the selection when none matches, or an empty
     * identifier.
     */
    [[nodiscard]] Guid player_node(EditorContext& context) const;

    bool visible_{};
    bool dirty_{};
    bool snap_{true};
    float playhead_{};
    PlaybackState playback_{};
    float zoom_{1.0F};
    float scroll_seconds_{};
    KeyRef selected_{};
    KeyRef dragging_{};
    std::string relative_;
    std::string marker_name_;
    std::string error_;
    std::vector<Guid> posed_;
    AnimationClipAsset clip_;
};

/**
 * @brief Requests that the panel open a clip on its next draw and makes the
 * panel visible.
 * @param relative Project-relative path of the clip.
 */
void open_animation_clip(const std::string& relative);
/** @brief Returns the pending clip request, empty once the panel has taken it.
 */
[[nodiscard]] const std::string& requested_animation_clip() noexcept;

} // namespace voxel::editor
