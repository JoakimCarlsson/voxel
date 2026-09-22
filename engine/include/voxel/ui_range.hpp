#pragma once

#include <cstdint>
#include <functional>
#include <voxel/ui_control.hpp>

namespace voxel::ui {

class Range : public Control {
  public:
    Range();

    void collect_theme_types(std::vector<std::string_view>& out) const override;

    void set_minimum(double value);
    void set_maximum(double value);
    void set_step(double value);
    void set_page(double value);
    void set_value(double value);
    void set_ratio(double ratio);

    [[nodiscard]] double minimum() const noexcept;
    [[nodiscard]] double maximum() const noexcept;
    [[nodiscard]] double step() const noexcept;
    [[nodiscard]] double page() const noexcept;
    [[nodiscard]] double value() const noexcept;
    [[nodiscard]] double ratio() const noexcept;

    std::function<void(double)> on_value_changed;

  protected:
    virtual void value_changed(double value);

  private:
    [[nodiscard]] double clamp_value(double value) const;

    double minimum_{0.0};
    double maximum_{100.0};
    double step_{0.01};
    double page_{0.0};
    double value_{0.0};
};

enum class FillMode : std::uint8_t {
    BeginToEnd,
    EndToBegin,
    TopToBottom,
    BottomToTop
};

class ProgressBar final : public Range {
  public:
    ProgressBar();

    void collect_theme_types(std::vector<std::string_view>& out) const override;
    [[nodiscard]] Vec2 get_minimum_size() const override;
    void draw(Canvas& canvas) const override;

    void set_fill_mode(FillMode mode);
    [[nodiscard]] FillMode fill_mode() const noexcept;
    void set_show_percentage(bool show);
    [[nodiscard]] bool show_percentage() const noexcept;

  private:
    FillMode fill_{FillMode::BeginToEnd};
    bool show_percentage_{true};
};

class Slider final : public Range {
  public:
    explicit Slider(bool vertical = false);

    void collect_theme_types(std::vector<std::string_view>& out) const override;
    [[nodiscard]] Vec2 get_minimum_size() const override;
    void draw(Canvas& canvas) const override;
    bool gui_input(const Event& event) override;

    void set_vertical(bool vertical);
    [[nodiscard]] bool vertical() const noexcept;

  private:
    [[nodiscard]] float grabber_size() const;
    [[nodiscard]] Rect2 grabber_rect() const;
    void set_from_position(Vec2 local);

    bool vertical_{};
    bool grabbing_{};
};

class ScrollBar final : public Range {
  public:
    explicit ScrollBar(bool vertical = true);

    void collect_theme_types(std::vector<std::string_view>& out) const override;
    [[nodiscard]] Vec2 get_minimum_size() const override;
    void draw(Canvas& canvas) const override;
    bool gui_input(const Event& event) override;

    [[nodiscard]] bool vertical() const noexcept;

  private:
    [[nodiscard]] Rect2 grabber_rect() const;
    void set_from_position(Vec2 local);

    bool vertical_{};
    bool grabbing_{};
    float grab_offset_{};
};

} // namespace voxel::ui
