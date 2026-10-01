#pragma once

#include <cstdint>
#include <vector>
#include <voxel/ui_control.hpp>

namespace voxel::ui {

/** @brief Control whose layout is decided by sorting its children. */
class Container : public Control {
  public:
    /** @brief Creates a container that lets mouse events pass through. */
    Container();

    /**
     * @brief Appends Container to the theme type list, followed by its base
     * types.
     */
    void collect_theme_types(std::vector<std::string_view>& out) const override;
    /** @brief Arranges children through sort_children. */
    void layout_children() override;

    /**
     * @brief Places a child in a slot, honoring its fill and shrink flags and
     * minimum size.
     * @param child Child to place.
     * @param rect Slot rectangle.
     */
    void fit_child_in_rect(Control& child, const Rect2& rect) const;

  protected:
    /** @brief Returns the visible children that are not top level. */
    [[nodiscard]] std::vector<Control*> sortable_children() const;

    /** @brief Arranges the visible children; implemented by each container. */
    virtual void sort_children() = 0;
};

/** @brief Stacks children along one axis with separation and expansion. */
class BoxContainer : public Container {
  public:
    /**
     * @brief Creates a box container.
     * @param vertical Stack vertically when true.
     */
    explicit BoxContainer(bool vertical = true);

    /**
     * @brief Appends BoxContainer to the theme type list, followed by its base
     * types.
     */
    void collect_theme_types(std::vector<std::string_view>& out) const override;
    /**
     * @brief Returns the smallest size BoxContainer needs to show its content.
     */
    [[nodiscard]] Vec2 get_minimum_size() const override;

    /** @brief Sets the stacking axis. */
    void set_vertical(bool vertical);
    /** @brief Reports whether children stack vertically. */
    [[nodiscard]] bool vertical() const noexcept;

  protected:
    /** @brief Arranges the visible children of BoxContainer within its rect. */
    void sort_children() override;

  private:
    bool vertical_{};
};

/** @brief A box container that stacks children vertically. */
class VBoxContainer final : public BoxContainer {
  public:
    /** @brief Creates a vertical box container. */
    VBoxContainer();
    /**
     * @brief Appends VBoxContainer to the theme type list, followed by its base
     * types.
     */
    void collect_theme_types(std::vector<std::string_view>& out) const override;
};

/** @brief A box container that stacks children horizontally. */
class HBoxContainer final : public BoxContainer {
  public:
    /** @brief Creates a horizontal box container. */
    HBoxContainer();
    /**
     * @brief Appends HBoxContainer to the theme type list, followed by its base
     * types.
     */
    void collect_theme_types(std::vector<std::string_view>& out) const override;
};

/** @brief Insets its children by theme margins. */
class MarginContainer final : public Container {
  public:
    /** @brief Creates a margin container. */
    MarginContainer();

    /**
     * @brief Appends MarginContainer to the theme type list, followed by its
     * base types.
     */
    void collect_theme_types(std::vector<std::string_view>& out) const override;
    /**
     * @brief Returns the smallest size MarginContainer needs to show its
     * content.
     */
    [[nodiscard]] Vec2 get_minimum_size() const override;

  protected:
    /**
     * @brief Arranges the visible children of MarginContainer within its rect.
     */
    void sort_children() override;

  private:
    /** @brief Returns the margin_* theme constants as margins. */
    [[nodiscard]] Margins margins() const;
};

/** @brief Centers its children at their minimum size. */
class CenterContainer final : public Container {
  public:
    /** @brief Creates a center container. */
    CenterContainer();

    /**
     * @brief Appends CenterContainer to the theme type list, followed by its
     * base types.
     */
    void collect_theme_types(std::vector<std::string_view>& out) const override;
    /**
     * @brief Returns the smallest size CenterContainer needs to show its
     * content.
     */
    [[nodiscard]] Vec2 get_minimum_size() const override;

  protected:
    /**
     * @brief Arranges the visible children of CenterContainer within its rect.
     */
    void sort_children() override;
};

/**
 * @brief Draws a panel background and insets children by its content margins.
 */
class PanelContainer final : public Container {
  public:
    /** @brief Creates a panel container. */
    PanelContainer();

    /**
     * @brief Appends PanelContainer to the theme type list, followed by its
     * base types.
     */
    void collect_theme_types(std::vector<std::string_view>& out) const override;
    /**
     * @brief Returns the smallest size PanelContainer needs to show its
     * content.
     */
    [[nodiscard]] Vec2 get_minimum_size() const override;
    /**
     * @brief Draws PanelContainer at the canvas offset.
     * @param canvas Target canvas.
     */
    void draw(Canvas& canvas) const override;

  protected:
    /**
     * @brief Arranges the visible children of PanelContainer within its rect.
     */
    void sort_children() override;
};

/** @brief Measured column widths and row heights of a grid. */
struct GridMetrics {
    std::vector<float> columns;
    std::vector<float> rows;
};

/** @brief Places children in a fixed number of columns. */
class GridContainer final : public Container {
  public:
    /** @brief Creates a one-column grid container. */
    GridContainer();

    /**
     * @brief Appends GridContainer to the theme type list, followed by its base
     * types.
     */
    void collect_theme_types(std::vector<std::string_view>& out) const override;
    /**
     * @brief Returns the smallest size GridContainer needs to show its content.
     */
    [[nodiscard]] Vec2 get_minimum_size() const override;

    /** @brief Sets the column count, at least one. */
    void set_columns(std::uint32_t columns);
    /** @brief Returns the column count. */
    [[nodiscard]] std::uint32_t columns() const noexcept;

  protected:
    /**
     * @brief Arranges the visible children of GridContainer within its rect.
     */
    void sort_children() override;

  private:
    /**
     * @brief Measures column widths and row heights from the children minimum
     * sizes.
     */
    [[nodiscard]] GridMetrics measure() const;

    std::uint32_t columns_{1};
};

} // namespace voxel::ui
