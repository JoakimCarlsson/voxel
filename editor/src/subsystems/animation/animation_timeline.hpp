#pragma once

#include "app/subsystem.hpp"

#include <cstddef>
#include <string>
#include <vector>
#include <voxel/animation_clip.hpp>
#include <voxel/guid.hpp>

namespace voxel::editor {

struct TimelineLane {
    float left{};
    float right{};
    float seconds_at_left{};
    float pixels_per_second{};

    [[nodiscard]] float x_of(float seconds) const noexcept;
    [[nodiscard]] float seconds_at(float x) const noexcept;
};

struct SnapGrid {
    float step_seconds{};
    float duration_seconds{};
    bool snap{true};
};

struct PlaybackState {
    bool playing{};
    float direction{1.0F};
};

struct KeySlot {
    std::size_t track{};
    float time{};
};

[[nodiscard]] float snap_seconds(float seconds, SnapGrid grid) noexcept;
[[nodiscard]] float advance_playhead(float position, float delta_seconds,
                                     const AnimationClipAsset& clip,
                                     PlaybackState& playback) noexcept;

class AnimationPanel final : public PanelContribution {
  public:
    [[nodiscard]] std::string id() const override;
    [[nodiscard]] std::string title() const override;
    [[nodiscard]] bool* visible() noexcept override;
    void draw(EditorContext& context) override;

  private:
    struct KeyRef {
        std::size_t track{};
        std::size_t key{};
        bool valid{};
    };

    void load(EditorContext& context, const std::string& relative);
    void save(EditorContext& context);
    void poll_save(EditorContext& context);

    void draw_toolbar(EditorContext& context);
    void draw_timeline(EditorContext& context);
    void draw_ruler(const TimelineLane& lane, float height);
    void draw_track(EditorContext& context, std::size_t index,
                    const TimelineLane& lane, float height);
    void draw_track_header(EditorContext& context, std::size_t index);
    void draw_selected_key(EditorContext& context);
    void draw_markers(const TimelineLane& lane, float top, float height);
    void draw_marker_list();
    void draw_playhead(const TimelineLane& lane, float top, float bottom) const;

    void advance(float delta_seconds);
    void insert_key(EditorContext& context, KeySlot slot);
    void erase_selected();
    [[nodiscard]] float snapped(float seconds) const noexcept;

    void apply_preview(EditorContext& context);
    void restore_preview(EditorContext& context);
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

void open_animation_clip(const std::string& relative);
[[nodiscard]] const std::string& requested_animation_clip() noexcept;

} // namespace voxel::editor
