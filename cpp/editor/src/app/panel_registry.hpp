#pragma once

#include <functional>
#include <span>
#include <string>
#include <vector>

namespace voxel::editor {

struct EditorContext;

/** @brief A dockable editor window: its identity, title, visibility flag and
 * draw callback. */
struct Panel {
    std::string id;
    std::string title;
    bool* visible{};
    std::function<void(EditorContext&)> draw;
};

/** @brief The ordered list of editor panels drawn every frame. */
class PanelRegistry final {
  public:
    /**
     * @brief Registers a panel.
     * @param id Stable identifier.
     * @param title Window title.
     * @param visible Visibility flag owned by the caller, or null for always
     * visible.
     * @param draw Callback that draws the panel contents.
     */
    void add(std::string id, std::string title, bool* visible,
             std::function<void(EditorContext&)> draw);
    /**
     * @brief Draws every visible panel in its own window.
     * @param context Editor state handed to each panel.
     */
    void draw_all(EditorContext& context) const;

    /** @brief Returns the registered panels in registration order. */
    [[nodiscard]] std::span<const Panel> panels() const noexcept;

  private:
    std::vector<Panel> panels_;
};

} // namespace voxel::editor
