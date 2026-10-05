#pragma once

#include <cstdint>
#include <memory>
#include <optional>
#include <string>
#include <string_view>
#include <voxel/ui_types.hpp>

namespace voxel::ui {

/** @brief Per-side distances. */
struct Margins {
    float left{};
    float top{};
    float right{};
    float bottom{};

    /** @brief Compares all four sides. */
    [[nodiscard]] constexpr bool
    operator==(const Margins&) const noexcept = default;

    /** @brief Returns the summed horizontal and vertical margins. */
    [[nodiscard]] constexpr Vec2 size() const noexcept {
        return {left + right, top + bottom};
    }
};

/** @brief A theme type name and item name pair. */
struct ThemeKey {
    std::string_view type;
    std::string_view name;
};

/** @brief How a style box draws. */
enum class StyleBoxKind : std::uint8_t { Empty, Flat, Texture, Line };

/** @brief A drawable background with content margins. */
struct StyleBox {
    StyleBoxKind kind{StyleBoxKind::Empty};
    Color4 color{};
    Color4 border_color{};
    float border_width{};
    float corner_radius{};
    Margins content_margins{};
    Margins expand_margins{};
    TextureId texture{no_texture};
    Rect2 texture_region{};
    Margins texture_margins{};
    bool vertical{};
    float thickness{1.0F};
    float grow_begin{};
    float grow_end{};

    /**
     * @brief Returns the smallest size that fits the content margins and the
     * style.
     */
    [[nodiscard]] Vec2 minimum_size() const noexcept;
    /**
     * @brief Returns a rectangle shrunk by the content margins.
     * @param rect Outer rectangle.
     */
    [[nodiscard]] Rect2 content_rect(const Rect2& rect) const noexcept;
};

/**
 * @brief Creates a flat style box.
 * @param color Fill color.
 * @param corner_radius Corner rounding in pixels.
 * @param content Content margins.
 */
[[nodiscard]] StyleBox flat_style(Color4 color, float corner_radius = 0.0F,
                                  Margins content = {});
/**
 * @brief Creates a style box that draws nothing.
 * @param content Content margins.
 */
[[nodiscard]] StyleBox empty_style(Margins content = {});

/** @brief Selects the built-in dark theme when constructing a Theme. */
struct BuiltinTheme {};

/**
 * @brief Style boxes, colors, constants and font sizes grouped by type with
 * type inheritance. The items live in the Rust control tree, so lookups
 * answer by value.
 */
class Theme {
  public:
    /** @brief Creates a theme with no types. */
    Theme();
    /** @brief Creates the built-in dark theme. */
    explicit Theme(BuiltinTheme builtin);
    /** @brief Releases the theme on the Rust side. */
    ~Theme();

    /** @brief Themes are not copyable. */
    Theme(const Theme&) = delete;
    /** @brief Themes are not copyable. */
    Theme& operator=(const Theme&) = delete;

    /** @brief Sets a style box for a type and name. */
    void set_stylebox(ThemeKey key, const StyleBox& value);
    /** @brief Sets a color for a type and name. */
    void set_color(ThemeKey key, Color4 value);
    /** @brief Sets a constant for a type and name. */
    void set_constant(ThemeKey key, float value);
    /** @brief Sets a font size for a type and name. */
    void set_font_size(ThemeKey key, float value);
    /**
     * @brief Sets the base type that a type inherits from.
     * @param inheritance The type in `type` and its base in `name`.
     */
    void set_type_base(ThemeKey inheritance);

    /**
     * @brief Looks up a style box.
     * @return The entry, or an empty optional when absent.
     */
    [[nodiscard]] std::optional<StyleBox> stylebox(ThemeKey key) const;
    /**
     * @brief Looks up a color.
     * @return The entry, or an empty optional when absent.
     */
    [[nodiscard]] std::optional<Color4> color(ThemeKey key) const;
    /**
     * @brief Looks up a constant.
     * @return The entry, or an empty optional when absent.
     */
    [[nodiscard]] std::optional<float> constant(ThemeKey key) const;
    /**
     * @brief Looks up a font size.
     * @return The entry, or an empty optional when absent.
     */
    [[nodiscard]] std::optional<float> font_size(ThemeKey key) const;
    /** @brief Returns the base type of a type, or an empty string when it has
     * none. */
    [[nodiscard]] std::string type_base(std::string_view type) const;

    /** @brief Reports whether the theme has entries for a type. */
    [[nodiscard]] bool has_type(std::string_view type) const;
    /** @brief Removes every type. */
    void clear();

  private:
    friend class Node;
    friend class Ui;

    std::uint64_t id_{};
};

/** @brief Creates the built-in dark theme. */
[[nodiscard]] std::shared_ptr<Theme> default_theme();

} // namespace voxel::ui
