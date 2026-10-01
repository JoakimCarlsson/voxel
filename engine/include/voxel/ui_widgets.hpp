#pragma once

#include <cstdint>
#include <string>
#include <voxel/ui_control.hpp>

namespace voxel::ui {

/** @brief Horizontal placement within a rectangle. */
enum class HorizontalAlignment : std::uint8_t { Left, Center, Right };

/** @brief Vertical placement within a rectangle. */
enum class VerticalAlignment : std::uint8_t { Top, Center, Bottom };

/** @brief Control that draws a panel background. */
class Panel final : public Control {
  public:
    /** @brief Creates a panel. */
    Panel();

    /**
     * @brief Appends Panel to the theme type list, followed by its base types.
     */
    void collect_theme_types(std::vector<std::string_view>& out) const override;
    /**
     * @brief Draws Panel at the canvas offset.
     * @param canvas Target canvas.
     */
    void draw(Canvas& canvas) const override;
};

/** @brief Control that draws text, split into lines at newlines. */
class Label final : public Control {
  public:
    /** @brief Creates an empty label that ignores mouse events. */
    Label();
    /** @brief Creates a label with text that ignores mouse events. */
    explicit Label(std::string text);

    /**
     * @brief Appends Label to the theme type list, followed by its base types.
     */
    void collect_theme_types(std::vector<std::string_view>& out) const override;
    /** @brief Returns the smallest size Label needs to show its content. */
    [[nodiscard]] Vec2 get_minimum_size() const override;
    /**
     * @brief Draws Label at the canvas offset.
     * @param canvas Target canvas.
     */
    void draw(Canvas& canvas) const override;

    /** @brief Sets the text and updates the minimum size. */
    void set_text(std::string text);
    /** @brief Returns the text. */
    [[nodiscard]] const std::string& text() const noexcept;
    /** @brief Sets the horizontal text alignment. */
    void set_horizontal_alignment(HorizontalAlignment alignment);
    /** @brief Sets the vertical text alignment. */
    void set_vertical_alignment(VerticalAlignment alignment);
    /** @brief Returns the horizontal text alignment. */
    [[nodiscard]] HorizontalAlignment horizontal_alignment() const noexcept;
    /** @brief Returns the vertical text alignment. */
    [[nodiscard]] VerticalAlignment vertical_alignment() const noexcept;

  private:
    /** @brief Splits the text at newlines. */
    [[nodiscard]] std::vector<std::string_view> lines() const;

    std::string text_;
    HorizontalAlignment horizontal_{HorizontalAlignment::Left};
    VerticalAlignment vertical_{VerticalAlignment::Top};
};

/** @brief How a texture is fitted into its rectangle. */
enum class StretchMode : std::uint8_t {
    Scale,
    Keep,
    KeepCentered,
    KeepAspect,
    KeepAspectCentered,
    Tile
};

/** @brief Control that draws a texture. */
class TextureRect final : public Control {
  public:
    /** @brief Creates a texture rect that lets mouse events pass through. */
    TextureRect();

    /**
     * @brief Appends TextureRect to the theme type list, followed by its base
     * types.
     */
    void collect_theme_types(std::vector<std::string_view>& out) const override;
    /**
     * @brief Returns the smallest size TextureRect needs to show its content.
     */
    [[nodiscard]] Vec2 get_minimum_size() const override;
    /**
     * @brief Draws TextureRect at the canvas offset.
     * @param canvas Target canvas.
     */
    void draw(Canvas& canvas) const override;

    /**
     * @brief Sets the texture.
     * @param texture Texture handle.
     * @param size Native size in pixels.
     */
    void set_texture(TextureId texture, Vec2 size);
    /** @brief Returns the texture handle. */
    [[nodiscard]] TextureId texture() const noexcept;
    /** @brief Returns the native texture size. */
    [[nodiscard]] Vec2 texture_size() const noexcept;
    /** @brief Sets how the texture is fitted. */
    void set_stretch_mode(StretchMode mode);
    /** @brief Returns the stretch mode. */
    [[nodiscard]] StretchMode stretch_mode() const noexcept;
    /** @brief Mirrors the texture horizontally. */
    void set_flip_h(bool flip);
    /** @brief Mirrors the texture vertically. */
    void set_flip_v(bool flip);

  private:
    /** @brief Returns the destination rectangle for the stretch mode. */
    [[nodiscard]] Rect2 draw_rect() const;

    TextureId texture_{no_texture};
    Vec2 texture_size_{};
    StretchMode stretch_{StretchMode::Scale};
    bool flip_h_{};
    bool flip_v_{};
};

} // namespace voxel::ui
