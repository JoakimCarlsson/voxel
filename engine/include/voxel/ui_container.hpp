#pragma once

#include <cstdint>
#include <vector>
#include <voxel/ui_control.hpp>

namespace voxel::ui {

class Container : public Control {
  public:
    Container();

    void collect_theme_types(std::vector<std::string_view>& out) const override;
    void layout_children() override;

    void fit_child_in_rect(Control& child, const Rect2& rect) const;

  protected:
    [[nodiscard]] std::vector<Control*> sortable_children() const;

    virtual void sort_children() = 0;
};

class BoxContainer : public Container {
  public:
    explicit BoxContainer(bool vertical = true);

    void collect_theme_types(std::vector<std::string_view>& out) const override;
    [[nodiscard]] Vec2 get_minimum_size() const override;

    void set_vertical(bool vertical);
    [[nodiscard]] bool vertical() const noexcept;

  protected:
    void sort_children() override;

  private:
    bool vertical_{};
};

class VBoxContainer final : public BoxContainer {
  public:
    VBoxContainer();
    void collect_theme_types(std::vector<std::string_view>& out) const override;
};

class HBoxContainer final : public BoxContainer {
  public:
    HBoxContainer();
    void collect_theme_types(std::vector<std::string_view>& out) const override;
};

class MarginContainer final : public Container {
  public:
    MarginContainer();

    void collect_theme_types(std::vector<std::string_view>& out) const override;
    [[nodiscard]] Vec2 get_minimum_size() const override;

  protected:
    void sort_children() override;

  private:
    [[nodiscard]] Margins margins() const;
};

class CenterContainer final : public Container {
  public:
    CenterContainer();

    void collect_theme_types(std::vector<std::string_view>& out) const override;
    [[nodiscard]] Vec2 get_minimum_size() const override;

  protected:
    void sort_children() override;
};

class PanelContainer final : public Container {
  public:
    PanelContainer();

    void collect_theme_types(std::vector<std::string_view>& out) const override;
    [[nodiscard]] Vec2 get_minimum_size() const override;
    void draw(Canvas& canvas) const override;

  protected:
    void sort_children() override;
};

struct GridMetrics {
    std::vector<float> columns;
    std::vector<float> rows;
};

class GridContainer final : public Container {
  public:
    GridContainer();

    void collect_theme_types(std::vector<std::string_view>& out) const override;
    [[nodiscard]] Vec2 get_minimum_size() const override;

    void set_columns(std::uint32_t columns);
    [[nodiscard]] std::uint32_t columns() const noexcept;

  protected:
    void sort_children() override;

  private:
    [[nodiscard]] GridMetrics measure() const;

    std::uint32_t columns_{1};
};

} // namespace voxel::ui
