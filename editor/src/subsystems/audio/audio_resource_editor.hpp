#pragma once

#include "app/subsystem.hpp"

#include <string>
#include <voxel/audio_resource.hpp>

namespace voxel::editor {

class AudioResourcePanel final : public PanelContribution {
  public:
    [[nodiscard]] std::string id() const override;
    [[nodiscard]] std::string title() const override;
    [[nodiscard]] bool* visible() noexcept override;
    void draw(EditorContext& context) override;

  private:
    void load(EditorContext& context, const std::string& relative);
    void save(EditorContext& context);

    bool visible_{};
    bool dirty_{};
    std::string relative_;
    std::string error_;
    AudioResourceAsset asset_;
};

void open_audio_resource(const std::string& relative);
[[nodiscard]] const std::string& requested_audio_resource() noexcept;

} // namespace voxel::editor
