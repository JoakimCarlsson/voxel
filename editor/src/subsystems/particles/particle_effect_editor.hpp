#pragma once

#include "app/subsystem.hpp"

#include <string>
#include <voxel/guid.hpp>
#include <voxel/particle_effect.hpp>

namespace voxel::editor {

/** Panel editing a `.particles` effect, publishing every change to the live
 * viewport previews. */
class ParticleEffectPanel final : public PanelContribution {
  public:
    /** @brief Returns the panel identifier, `particle_effect`. */
    [[nodiscard]] std::string id() const override;
    /** @brief Returns the panel title. */
    [[nodiscard]] std::string title() const override;
    /** @brief Returns the visibility flag, also remembering it so
     * `open_particle_effect` can show the panel. */
    [[nodiscard]] bool* visible() noexcept override;
    /**
     * @brief Loads a requested effect, draws the toolbar, problems and
     * sections, and publishes and saves on edit.
     * @param context Editor state.
     */
    void draw(EditorContext& context) override;

  private:
    /**
     * @brief Loads an effect from the project, recording the error on failure.
     * @param context Editor state providing the asset root.
     * @param relative Project-relative path.
     */
    void load(EditorContext& context, const std::string& relative);
    /**
     * @brief Saves the effect, rescans assets, logs the outcome and republishes
     * it.
     * @param context Editor state.
     */
    void save(EditorContext& context);
    /**
     * @brief Registers the edited effect with the asset library and reloads it
     * into the scene's particle world.
     * @param context Editor state.
     */
    void publish(EditorContext& context);
    /**
     * @brief Draws the collapsible property sections of the effect;
     * simulation-only sections are hidden for field effects.
     * @param context Editor state.
     */
    void draw_sections(EditorContext& context);

    bool visible_{};
    bool dirty_{};
    std::string relative_;
    std::string error_;
    ParticleEffectAsset asset_;
};

/**
 * @brief Requests that the panel open an effect on its next draw, showing and
 * focusing the panel.
 * @param relative Project-relative path of the effect; empty does nothing
 * further.
 */
void open_particle_effect(const std::string& relative);
/**
 * @brief Restarts every preview emitter that plays an effect.
 * @param context Editor state providing the scene.
 * @param effect Identifier of the effect asset.
 */
void restart_particle_previews(EditorContext& context, Guid effect);

} // namespace voxel::editor
