#pragma once

#include <voxel/ui_container.hpp>
#include <voxel/ui_range.hpp>

namespace voxel::ui {

/**
 * @brief Clips one content child and scrolls it with bars and the mouse wheel.
 */
class ScrollContainer final : public Container {
  public:
    /**
     * @brief Creates a container that owns a horizontal and a vertical scroll
     * bar.
     */
    ScrollContainer();

    /**
     * @brief Appends ScrollContainer to the theme type list, followed by its
     * base types.
     */
    void collect_theme_types(std::vector<std::string_view>& out) const override;
    /**
     * @brief Returns the content minimum size on each axis where scrolling is
     * disabled, otherwise zero.
     */
    [[nodiscard]] Vec2 get_minimum_size() const override;
    /**
     * @brief Draws nothing; the children draw themselves.
     * @param canvas Target canvas.
     */
    void draw(Canvas& canvas) const override;
    /**
     * @brief Scrolls the bars from mouse wheel events.
     * @param event Event with positions local to this control.
     * @return True when a bar scrolled.
     */
    bool gui_input(const Event& event) override;

    /** @brief Enables or disables horizontal scrolling. */
    void set_horizontal_scroll_enabled(bool enabled);
    /** @brief Enables or disables vertical scrolling. */
    void set_vertical_scroll_enabled(bool enabled);
    /** @brief Reports whether horizontal scrolling is enabled. */
    [[nodiscard]] bool horizontal_scroll_enabled() const noexcept;
    /** @brief Reports whether vertical scrolling is enabled. */
    [[nodiscard]] bool vertical_scroll_enabled() const noexcept;
    /** @brief Sets the scroll offset in pixels. */
    void set_scroll(Vec2 scroll);
    /** @brief Returns the scroll offset in pixels. */
    [[nodiscard]] Vec2 scroll() const noexcept;

    /** @brief Returns the horizontal scroll bar. */
    [[nodiscard]] ScrollBar& horizontal_bar() noexcept;
    /** @brief Returns the vertical scroll bar. */
    [[nodiscard]] ScrollBar& vertical_bar() noexcept;

  protected:
    /** @brief Sizes the content, shows the bars it needs and positions both. */
    void sort_children() override;

  private:
    /**
     * @brief Returns the first visible child other than the scroll bars, or
     * nullptr.
     */
    [[nodiscard]] Control* content() const;

    ScrollBar* horizontal_{};
    ScrollBar* vertical_{};
    bool horizontal_enabled_{true};
    bool vertical_enabled_{true};
};

} // namespace voxel::ui
