#pragma once

#include <cstdint>
#include <functional>
#include <memory>
#include <string>
#include <string_view>
#include <unordered_map>
#include <voxel/ui_canvas.hpp>

namespace voxel::ui {

/** @brief Transparent string hash that allows string_view lookups. */
struct StringHash {
    using is_transparent = void;

    /** @brief Hashes a string view. */
    [[nodiscard]] std::size_t
    operator()(std::string_view value) const noexcept {
        return std::hash<std::string_view>{}(value);
    }
};

/**
 * @brief String-keyed hash map that accepts string_view lookups without
 * allocating.
 */
template <typename T>
using StringMap =
    std::unordered_map<std::string, T, StringHash, std::equal_to<>>;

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
    /**
     * @brief Draws the style into a rectangle.
     * @param canvas Target canvas.
     * @param rect Area to draw, grown by the expand margins.
     * @param modulate Color multiplied with the style colors.
     */
    void draw(Canvas& canvas, const Rect2& rect, Color4 modulate) const;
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

/**
 * @brief Style boxes, colors, constants and font sizes grouped by type with
 * type inheritance.
 */
class Theme {
  public:
    /** @brief Sets a style box for a type and name. */
    void set_stylebox(ThemeKey key, StyleBox value);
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
     * @return The entry, or nullptr when absent.
     */
    [[nodiscard]] const StyleBox* stylebox(ThemeKey key) const;
    /**
     * @brief Looks up a color.
     * @return The entry, or nullptr when absent.
     */
    [[nodiscard]] const Color4* color(ThemeKey key) const;
    /**
     * @brief Looks up a constant.
     * @return The entry, or nullptr when absent.
     */
    [[nodiscard]] const float* constant(ThemeKey key) const;
    /**
     * @brief Looks up a font size.
     * @return The entry, or nullptr when absent.
     */
    [[nodiscard]] const float* font_size(ThemeKey key) const;
    /**
     * @brief Returns the base type of a type, or an empty view when it has
     * none.
     */
    [[nodiscard]] std::string_view type_base(std::string_view type) const;

    /** @brief Reports whether the theme has entries for a type. */
    [[nodiscard]] bool has_type(std::string_view type) const;
    /** @brief Removes every type. */
    void clear();

  private:
    struct TypeEntry {
        std::string base;
        StringMap<StyleBox> styleboxes;
        StringMap<Color4> colors;
        StringMap<float> constants;
        StringMap<float> font_sizes;
    };

    /** @brief Returns the entry for a type, or nullptr. */
    [[nodiscard]] const TypeEntry* find(std::string_view type) const;
    /** @brief Returns the entry for a type, creating it when absent. */
    [[nodiscard]] TypeEntry& entry(std::string_view type);

    StringMap<TypeEntry> types_;
};

/** @brief Creates the built-in dark theme. */
[[nodiscard]] std::shared_ptr<Theme> default_theme();

} // namespace voxel::ui
