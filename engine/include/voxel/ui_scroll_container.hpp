#pragma once

#include <voxel/ui_container.hpp>
#include <voxel/ui_range.hpp>

namespace voxel::ui {

class ScrollContainer final : public Container {
  public:
    ScrollContainer();

    void collect_theme_types(std::vector<std::string_view>& out) const override;
    [[nodiscard]] Vec2 get_minimum_size() const override;
    void draw(Canvas& canvas) const override;
    bool gui_input(const Event& event) override;

    void set_horizontal_scroll_enabled(bool enabled);
    void set_vertical_scroll_enabled(bool enabled);
    [[nodiscard]] bool horizontal_scroll_enabled() const noexcept;
    [[nodiscard]] bool vertical_scroll_enabled() const noexcept;
    void set_scroll(Vec2 scroll);
    [[nodiscard]] Vec2 scroll() const noexcept;

    [[nodiscard]] ScrollBar& horizontal_bar() noexcept;
    [[nodiscard]] ScrollBar& vertical_bar() noexcept;

  protected:
    void sort_children() override;

  private:
    [[nodiscard]] Control* content() const;

    ScrollBar* horizontal_{};
    ScrollBar* vertical_{};
    bool horizontal_enabled_{true};
    bool vertical_enabled_{true};
};

} // namespace voxel::ui
