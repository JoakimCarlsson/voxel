#pragma once

#include <cstdint>
#include <string>
#include <voxel/ui_control.hpp>

namespace voxel::ui {

enum class HorizontalAlignment : std::uint8_t { Left, Center, Right };

enum class VerticalAlignment : std::uint8_t { Top, Center, Bottom };

class Panel final : public Control {
  public:
    Panel();

    void collect_theme_types(std::vector<std::string_view>& out) const override;
    void draw(Canvas& canvas) const override;
};

class Label final : public Control {
  public:
    Label();
    explicit Label(std::string text);

    void collect_theme_types(std::vector<std::string_view>& out) const override;
    [[nodiscard]] Vec2 get_minimum_size() const override;
    void draw(Canvas& canvas) const override;

    void set_text(std::string text);
    [[nodiscard]] const std::string& text() const noexcept;
    void set_horizontal_alignment(HorizontalAlignment alignment);
    void set_vertical_alignment(VerticalAlignment alignment);
    [[nodiscard]] HorizontalAlignment horizontal_alignment() const noexcept;
    [[nodiscard]] VerticalAlignment vertical_alignment() const noexcept;

  private:
    [[nodiscard]] std::vector<std::string_view> lines() const;

    std::string text_;
    HorizontalAlignment horizontal_{HorizontalAlignment::Left};
    VerticalAlignment vertical_{VerticalAlignment::Top};
};

enum class StretchMode : std::uint8_t {
    Scale,
    Keep,
    KeepCentered,
    KeepAspect,
    KeepAspectCentered,
    Tile
};

class TextureRect final : public Control {
  public:
    TextureRect();

    void collect_theme_types(std::vector<std::string_view>& out) const override;
    [[nodiscard]] Vec2 get_minimum_size() const override;
    void draw(Canvas& canvas) const override;

    void set_texture(TextureId texture, Vec2 size);
    [[nodiscard]] TextureId texture() const noexcept;
    [[nodiscard]] Vec2 texture_size() const noexcept;
    void set_stretch_mode(StretchMode mode);
    [[nodiscard]] StretchMode stretch_mode() const noexcept;
    void set_flip_h(bool flip);
    void set_flip_v(bool flip);

  private:
    [[nodiscard]] Rect2 draw_rect() const;

    TextureId texture_{no_texture};
    Vec2 texture_size_{};
    StretchMode stretch_{StretchMode::Scale};
    bool flip_h_{};
    bool flip_v_{};
};

} // namespace voxel::ui
