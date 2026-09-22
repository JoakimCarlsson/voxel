#pragma once

#include <cstdint>
#include <functional>
#include <string>
#include <vector>
#include <voxel/ui_container.hpp>

namespace voxel::ui {

class TabContainer final : public Container {
  public:
    TabContainer();

    void collect_theme_types(std::vector<std::string_view>& out) const override;
    [[nodiscard]] Vec2 get_minimum_size() const override;
    void draw(Canvas& canvas) const override;
    bool gui_input(const Event& event) override;

    void set_tab_title(std::size_t index, std::string title);
    [[nodiscard]] const std::string& tab_title(std::size_t index) const;
    void set_current_tab(std::size_t index);
    [[nodiscard]] std::size_t current_tab() const noexcept;
    [[nodiscard]] std::size_t tab_count() const noexcept;

    std::function<void(std::size_t)> on_tab_changed;

  protected:
    void sort_children() override;

  private:
    [[nodiscard]] float tab_bar_height() const;
    [[nodiscard]] std::vector<Rect2> tab_rects() const;
    void sync_visibility();

    std::vector<std::string> titles_;
    std::size_t current_{};
};

} // namespace voxel::ui
