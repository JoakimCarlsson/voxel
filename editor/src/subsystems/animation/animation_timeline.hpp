#pragma once

#include "app/subsystem.hpp"

#include <cstddef>
#include <string>
#include <voxel/animation_clip.hpp>

namespace voxel::editor {

class AnimationPanel final : public PanelContribution {
  public:
    [[nodiscard]] std::string id() const override;
    [[nodiscard]] std::string title() const override;
    [[nodiscard]] bool* visible() noexcept override;
    void draw(EditorContext& context) override;

  private:
    void load(EditorContext& context, const std::string& relative);
    void save(EditorContext& context);
    void draw_transport(EditorContext& context);
    void draw_tracks(EditorContext& context);
    void draw_keys(AnimationTrack& track, std::size_t index);
    void key_from_selection(EditorContext& context, AnimationTrack& track);
    void apply_pose(EditorContext& context, const AnimationTrack& track) const;

    bool visible_{};
    bool dirty_{};
    float playhead_{};
    std::size_t selected_track_{};
    std::string relative_;
    std::string error_;
    AnimationClipAsset clip_;
};

void open_animation_clip(const std::string& relative);
[[nodiscard]] const std::string& requested_animation_clip() noexcept;

} // namespace voxel::editor
