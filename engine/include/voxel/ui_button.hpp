#pragma once

#include <cstdint>
#include <functional>
#include <string>
#include <voxel/ui_control.hpp>
#include <voxel/ui_widgets.hpp>

namespace voxel::ui {

enum class ButtonState : std::uint8_t { Normal, Hover, Pressed, Disabled };

class BaseButton : public Control {
  public:
    BaseButton();

    void collect_theme_types(std::vector<std::string_view>& out) const override;
    bool gui_input(const Event& event) override;
    void mouse_exited() override;
    void focus_exited() override;

    void set_disabled(bool disabled);
    [[nodiscard]] bool disabled() const noexcept;
    void set_toggle_mode(bool toggle);
    [[nodiscard]] bool toggle_mode() const noexcept;
    void set_pressed(bool pressed);
    [[nodiscard]] bool pressed() const noexcept;
    [[nodiscard]] bool held() const noexcept;
    [[nodiscard]] ButtonState state() const noexcept;

    std::function<void()> on_pressed;
    std::function<void(bool)> on_toggled;

  protected:
    virtual void button_pressed();

  private:
    void emit();

    bool disabled_{};
    bool toggle_mode_{};
    bool pressed_{};
    bool held_{};
};

class Button final : public BaseButton {
  public:
    Button();
    explicit Button(std::string text);

    void collect_theme_types(std::vector<std::string_view>& out) const override;
    [[nodiscard]] Vec2 get_minimum_size() const override;
    void draw(Canvas& canvas) const override;

    void set_text(std::string text);
    [[nodiscard]] const std::string& text() const noexcept;
    void set_icon(TextureId icon, Vec2 size);
    void set_horizontal_alignment(HorizontalAlignment alignment);

  private:
    [[nodiscard]] std::string_view style_name() const;
    [[nodiscard]] std::string_view color_name() const;

    std::string text_;
    TextureId icon_{no_texture};
    Vec2 icon_size_{};
    HorizontalAlignment horizontal_{HorizontalAlignment::Center};
};

class CheckBox final : public BaseButton {
  public:
    CheckBox();
    explicit CheckBox(std::string text);

    void collect_theme_types(std::vector<std::string_view>& out) const override;
    [[nodiscard]] Vec2 get_minimum_size() const override;
    void draw(Canvas& canvas) const override;

    void set_text(std::string text);
    [[nodiscard]] const std::string& text() const noexcept;

  private:
    std::string text_;
};

} // namespace voxel::ui
