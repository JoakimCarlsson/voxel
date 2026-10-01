#pragma once

#include <cstdint>
#include <functional>
#include <voxel/ui_control.hpp>

namespace voxel::ui {

/**
 * @brief Base of controls holding a value within a stepped minimum and maximum.
 */
class Range : public Control {
  public:
    /** @brief Creates a range from 0 to 100 with step 0.01. */
    Range();

    /**
     * @brief Appends Range to the theme type list, followed by its base types.
     */
    void collect_theme_types(std::vector<std::string_view>& out) const override;

    /**
     * @brief Sets the minimum, raising the maximum if needed, and re-clamps the
     * value.
     */
    void set_minimum(double value);
    /**
     * @brief Sets the maximum, not below the minimum, and re-clamps the value.
     */
    void set_maximum(double value);
    /** @brief Sets the value granularity; zero disables snapping. */
    void set_step(double value);
    /**
     * @brief Sets the page size that the value may not reach the maximum by.
     */
    void set_page(double value);
    /**
     * @brief Clamps and snaps the value, then calls value_changed and
     * on_value_changed when it changes.
     */
    void set_value(double value);
    /**
     * @brief Sets the value from a fraction of the usable span.
     * @param ratio Fraction in [0, 1].
     */
    void set_ratio(double ratio);

    /** @brief Returns the minimum. */
    [[nodiscard]] double minimum() const noexcept;
    /** @brief Returns the maximum. */
    [[nodiscard]] double maximum() const noexcept;
    /** @brief Returns the step. */
    [[nodiscard]] double step() const noexcept;
    /** @brief Returns the page size. */
    [[nodiscard]] double page() const noexcept;
    /** @brief Returns the value. */
    [[nodiscard]] double value() const noexcept;
    /**
     * @brief Returns the value as a fraction of the usable span, zero when the
     * span is empty.
     */
    [[nodiscard]] double ratio() const noexcept;

    std::function<void(double)> on_value_changed;

  protected:
    /** @brief Called after the value changes. */
    virtual void value_changed(double value);

  private:
    /** @brief Clamps a value to the usable span and snaps it to the step. */
    [[nodiscard]] double clamp_value(double value) const;

    double minimum_{0.0};
    double maximum_{100.0};
    double step_{0.01};
    double page_{0.0};
    double value_{0.0};
};

/** @brief Direction in which a progress bar fills. */
enum class FillMode : std::uint8_t {
    BeginToEnd,
    EndToBegin,
    TopToBottom,
    BottomToTop
};

/** @brief A bar filled in proportion to its value. */
class ProgressBar final : public Range {
  public:
    /** @brief Creates a mouse-ignoring progress bar with step 1. */
    ProgressBar();

    /**
     * @brief Appends ProgressBar to the theme type list, followed by its base
     * types.
     */
    void collect_theme_types(std::vector<std::string_view>& out) const override;
    /**
     * @brief Returns the smallest size ProgressBar needs to show its content.
     */
    [[nodiscard]] Vec2 get_minimum_size() const override;
    /**
     * @brief Draws ProgressBar at the canvas offset.
     * @param canvas Target canvas.
     */
    void draw(Canvas& canvas) const override;

    /** @brief Sets the fill direction. */
    void set_fill_mode(FillMode mode);
    /** @brief Returns the fill direction. */
    [[nodiscard]] FillMode fill_mode() const noexcept;
    /** @brief Shows or hides the percentage text. */
    void set_show_percentage(bool show);
    /** @brief Reports whether the percentage is shown. */
    [[nodiscard]] bool show_percentage() const noexcept;

  private:
    FillMode fill_{FillMode::BeginToEnd};
    bool show_percentage_{true};
};

/** @brief A draggable value control along one axis. */
class Slider final : public Range {
  public:
    /**
     * @brief Creates a slider.
     * @param vertical Orient along the vertical axis when true.
     */
    explicit Slider(bool vertical = false);

    /**
     * @brief Appends Slider to the theme type list, followed by its base types.
     */
    void collect_theme_types(std::vector<std::string_view>& out) const override;
    /** @brief Returns the smallest size Slider needs to show its content. */
    [[nodiscard]] Vec2 get_minimum_size() const override;
    /**
     * @brief Draws Slider at the canvas offset.
     * @param canvas Target canvas.
     */
    void draw(Canvas& canvas) const override;
    /**
     * @brief Handles an input event for Slider.
     * @param event Event with positions local to this control.
     * @return True when the event was consumed.
     */
    bool gui_input(const Event& event) override;

    /** @brief Sets the orientation. */
    void set_vertical(bool vertical);
    /** @brief Reports whether the slider is vertical. */
    [[nodiscard]] bool vertical() const noexcept;

  private:
    /** @brief Returns the grabber extent along the slider axis. */
    [[nodiscard]] float grabber_size() const;
    /** @brief Returns the grabber rectangle for the current value. */
    [[nodiscard]] Rect2 grabber_rect() const;
    /** @brief Sets the value from a local pointer position. */
    void set_from_position(Vec2 local);

    bool vertical_{};
    bool grabbing_{};
};

/** @brief A scroll bar with a draggable grabber. */
class ScrollBar final : public Range {
  public:
    /**
     * @brief Creates a scroll bar.
     * @param vertical Orient along the vertical axis when true.
     */
    explicit ScrollBar(bool vertical = true);

    /**
     * @brief Appends ScrollBar to the theme type list, followed by its base
     * types.
     */
    void collect_theme_types(std::vector<std::string_view>& out) const override;
    /** @brief Returns the smallest size ScrollBar needs to show its content. */
    [[nodiscard]] Vec2 get_minimum_size() const override;
    /**
     * @brief Draws ScrollBar at the canvas offset.
     * @param canvas Target canvas.
     */
    void draw(Canvas& canvas) const override;
    /**
     * @brief Handles an input event for ScrollBar.
     * @param event Event with positions local to this control.
     * @return True when the event was consumed.
     */
    bool gui_input(const Event& event) override;

    /** @brief Reports whether the scroll bar is vertical. */
    [[nodiscard]] bool vertical() const noexcept;

  private:
    /** @brief Returns the grabber rectangle for the current value and page. */
    [[nodiscard]] Rect2 grabber_rect() const;
    /**
     * @brief Sets the value from a local pointer position and the grab offset.
     */
    void set_from_position(Vec2 local);

    bool vertical_{};
    bool grabbing_{};
    float grab_offset_{};
};

} // namespace voxel::ui
