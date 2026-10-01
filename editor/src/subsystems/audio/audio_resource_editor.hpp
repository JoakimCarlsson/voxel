#pragma once

#include "app/subsystem.hpp"

#include <string>
#include <voxel/audio_resource.hpp>

namespace voxel::editor {

/** Panel editing the entries, gain, pitch and selection mode of an `.audio`
 * resource. */
class AudioResourcePanel final : public PanelContribution {
  public:
    /** @brief Returns the panel identifier, `audio_resource`. */
    [[nodiscard]] std::string id() const override;
    /** @brief Returns the panel title. */
    [[nodiscard]] std::string title() const override;
    /** @brief Returns the flag controlling whether the panel is shown. */
    [[nodiscard]] bool* visible() noexcept override;
    /**
     * @brief Draws the panel, first loading any resource requested through
     * `open_audio_resource`.
     * @param context Editor state.
     */
    void draw(EditorContext& context) override;

  private:
    /**
     * @brief Loads a resource from the project, recording the error on failure.
     * @param context Editor state providing the asset root.
     * @param relative Project-relative path.
     */
    void load(EditorContext& context, const std::string& relative);
    /**
     * @brief Saves the edited resource, rescans assets and logs the outcome.
     * @param context Editor state.
     */
    void save(EditorContext& context);

    bool visible_{};
    bool dirty_{};
    std::string relative_;
    std::string error_;
    AudioResourceAsset asset_;
};

/**
 * @brief Requests that the panel open a resource on its next draw.
 * @param relative Project-relative path of the `.audio` resource.
 */
void open_audio_resource(const std::string& relative);
/** @brief Returns the pending resource request, empty once the panel has taken
 * it. */
[[nodiscard]] const std::string& requested_audio_resource() noexcept;

} // namespace voxel::editor
