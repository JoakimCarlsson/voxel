#pragma once

#include <cstdint>
#include <functional>
#include <string>
#include <vector>
#include <voxel/ui_container.hpp>

namespace voxel::ui {

/** @brief Shows one child at a time, chosen from a bar of titled tabs. */
class TabContainer final : public Container {
  public:
    /** @brief Creates a tab container that captures mouse events. */
    TabContainer();

    /**
     * @brief Appends TabContainer to the theme type list, followed by its base
     * types.
     */
    void collect_theme_types(std::vector<std::string_view>& out) const override;
    /**
     * @brief Returns the smallest size TabContainer needs to show its content.
     */
    [[nodiscard]] Vec2 get_minimum_size() const override;
    /**
     * @brief Draws the body panel, the tabs and their titles.
     * @param canvas Target canvas.
     */
    void draw(Canvas& canvas) const override;
    /**
     * @brief Selects the tab under a left press.
     * @param event Event with positions local to this control.
     * @return True when a tab was hit.
     */
    bool gui_input(const Event& event) override;

    /**
     * @brief Sets the title of the tab at an index, growing the title list as
     * needed.
     */
    void set_tab_title(std::size_t index, std::string title);
    /** @brief Returns the title of a tab, empty when none was set. */
    [[nodiscard]] const std::string& tab_title(std::size_t index) const;
    /**
     * @brief Selects a tab, clamped to the tab count, and fires on_tab_changed
     * on change.
     */
    void set_current_tab(std::size_t index);
    /** @brief Returns the selected tab index. */
    [[nodiscard]] std::size_t current_tab() const noexcept;
    /** @brief Returns the number of non-top-level children. */
    [[nodiscard]] std::size_t tab_count() const noexcept;

    std::function<void(std::size_t)> on_tab_changed;

  protected:
    /** @brief Arranges the visible children of TabContainer within its rect. */
    void sort_children() override;

  private:
    /** @brief Returns the height of the tab bar. */
    [[nodiscard]] float tab_bar_height() const;
    /** @brief Returns the tab rectangles in container space. */
    [[nodiscard]] std::vector<Rect2> tab_rects() const;
    /** @brief Shows only the selected tab child. */
    void sync_visibility();

    std::vector<std::string> titles_;
    std::size_t current_{};
};

} // namespace voxel::ui
