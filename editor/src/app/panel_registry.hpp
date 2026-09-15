#pragma once

#include <functional>
#include <span>
#include <string>
#include <vector>

namespace voxel::editor {

struct EditorContext;

struct Panel {
    std::string id;
    std::string title;
    bool* visible{};
    std::function<void(EditorContext&)> draw;
};

class PanelRegistry final {
  public:
    void add(std::string id, std::string title, bool* visible,
             std::function<void(EditorContext&)> draw);
    void draw_all(EditorContext& context) const;

    [[nodiscard]] std::span<const Panel> panels() const noexcept;

  private:
    std::vector<Panel> panels_;
};

} // namespace voxel::editor
