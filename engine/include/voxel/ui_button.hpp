#pragma once

#include <cstdint>
#include <functional>
#include <string>
#include <voxel/ui_control.hpp>
#include <voxel/ui_widgets.hpp>

namespace voxel::ui {

/** @brief The visual state of a button. */
enum class ButtonState : std::uint8_t { Normal, Hover, Pressed, Disabled };

/**
 * @brief Shared behavior of buttons: hover, press, toggle and disabled states.
 */
class BaseButton : public Control {
  public:
    /** @brief Creates a focusable button. */
    BaseButton();

    /**
     * @brief Appends BaseButton to the theme type list, followed by its base
     * types.
     */
    void collect_theme_types(std::vector<std::string_view>& out) const override;
    /**
     * @brief Handles an input event for BaseButton.
     * @param event Event with positions local to this control.
     * @return True when the event was consumed.
     */
    bool gui_input(const Event& event) override;
    /** @brief Clears the held state when the pointer leaves BaseButton. */
    void mouse_exited() override;
    /** @brief Clears the held state when BaseButton loses focus. */
    void focus_exited() override;

    /** @brief Enables or disables the button. */
    void set_disabled(bool disabled);
    /** @brief Reports whether the button is disabled. */
    [[nodiscard]] bool disabled() const noexcept;
    /** @brief Makes the button keep a pressed state across clicks. */
    void set_toggle_mode(bool toggle);
    /** @brief Reports whether the button toggles. */
    [[nodiscard]] bool toggle_mode() const noexcept;
    /** @brief Sets the toggled state and fires on_toggled. */
    void set_pressed(bool pressed);
    /** @brief Reports whether a toggle button is on. */
    [[nodiscard]] bool pressed() const noexcept;
    /** @brief Reports whether the button is currently held down. */
    [[nodiscard]] bool held() const noexcept;
    /**
     * @brief Returns the visual state from disabled, held, toggled and hover.
     */
    [[nodiscard]] ButtonState state() const noexcept;

    std::function<void()> on_pressed;
    std::function<void(bool)> on_toggled;

  protected:
    /** @brief Called when a click completes, before the callbacks. */
    virtual void button_pressed();

  private:
    /**
     * @brief Toggles when in toggle mode and fires on_toggled and on_pressed.
     */
    void emit();

    bool disabled_{};
    bool toggle_mode_{};
    bool pressed_{};
    bool held_{};
};

/** @brief A push button with text and an optional icon. */
class Button final : public BaseButton {
  public:
    /** @brief Creates a button with no text. */
    Button();
    /** @brief Creates a button with a label. */
    explicit Button(std::string text);

    /**
     * @brief Appends Button to the theme type list, followed by its base types.
     */
    void collect_theme_types(std::vector<std::string_view>& out) const override;
    /** @brief Returns the smallest size Button needs to show its content. */
    [[nodiscard]] Vec2 get_minimum_size() const override;
    /**
     * @brief Draws Button at the canvas offset.
     * @param canvas Target canvas.
     */
    void draw(Canvas& canvas) const override;

    /** @brief Sets the label and updates the minimum size. */
    void set_text(std::string text);
    /** @brief Returns the label. */
    [[nodiscard]] const std::string& text() const noexcept;
    /**
     * @brief Sets an icon texture drawn beside the label.
     * @param icon Texture handle.
     * @param size Drawn size in pixels.
     */
    void set_icon(TextureId icon, Vec2 size);
    /** @brief Sets how the content is aligned in the button. */
    void set_horizontal_alignment(HorizontalAlignment alignment);

  private:
    /** @brief Returns the style box name for the current state. */
    [[nodiscard]] std::string_view style_name() const;
    /** @brief Returns the font color name for the current state. */
    [[nodiscard]] std::string_view color_name() const;

    std::string text_;
    TextureId icon_{no_texture};
    Vec2 icon_size_{};
    HorizontalAlignment horizontal_{HorizontalAlignment::Center};
};

/** @brief A toggle button with a check mark and text. */
class CheckBox final : public BaseButton {
  public:
    /** @brief Creates a toggling check box with no text. */
    CheckBox();
    /** @brief Creates a toggling check box with a label. */
    explicit CheckBox(std::string text);

    /**
     * @brief Appends CheckBox to the theme type list, followed by its base
     * types.
     */
    void collect_theme_types(std::vector<std::string_view>& out) const override;
    /** @brief Returns the smallest size CheckBox needs to show its content. */
    [[nodiscard]] Vec2 get_minimum_size() const override;
    /**
     * @brief Draws CheckBox at the canvas offset.
     * @param canvas Target canvas.
     */
    void draw(Canvas& canvas) const override;

    /** @brief Sets the label and updates the minimum size. */
    void set_text(std::string text);
    /** @brief Returns the label. */
    [[nodiscard]] const std::string& text() const noexcept;

  private:
    std::string text_;
};

} // namespace voxel::ui
