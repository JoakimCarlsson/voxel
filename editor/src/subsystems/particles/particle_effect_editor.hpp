#pragma once

#include "app/subsystem.hpp"

#include <string>
#include <voxel/guid.hpp>
#include <voxel/particle_effect.hpp>

namespace voxel::editor {

class ParticleEffectPanel final : public PanelContribution {
  public:
    [[nodiscard]] std::string id() const override;
    [[nodiscard]] std::string title() const override;
    [[nodiscard]] bool* visible() noexcept override;
    void draw(EditorContext& context) override;

  private:
    void load(EditorContext& context, const std::string& relative);
    void save(EditorContext& context);
    void publish(EditorContext& context);
    void draw_sections(EditorContext& context);

    bool visible_{};
    bool dirty_{};
    std::string relative_;
    std::string error_;
    ParticleEffectAsset asset_;
};

void open_particle_effect(const std::string& relative);
void restart_particle_previews(EditorContext& context, Guid effect);

} // namespace voxel::editor
