#pragma once

#include <cstdint>
#include <functional>
#include <memory>
#include <string>
#include <string_view>
#include <unordered_map>
#include <voxel/ui_canvas.hpp>

namespace voxel::ui {

struct StringHash {
    using is_transparent = void;

    [[nodiscard]] std::size_t
    operator()(std::string_view value) const noexcept {
        return std::hash<std::string_view>{}(value);
    }
};

template <typename T>
using StringMap =
    std::unordered_map<std::string, T, StringHash, std::equal_to<>>;

struct Margins {
    float left{};
    float top{};
    float right{};
    float bottom{};

    [[nodiscard]] constexpr bool
    operator==(const Margins&) const noexcept = default;

    [[nodiscard]] constexpr Vec2 size() const noexcept {
        return {left + right, top + bottom};
    }
};

struct ThemeKey {
    std::string_view type;
    std::string_view name;
};

enum class StyleBoxKind : std::uint8_t { Empty, Flat, Texture, Line };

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

    [[nodiscard]] Vec2 minimum_size() const noexcept;
    [[nodiscard]] Rect2 content_rect(const Rect2& rect) const noexcept;
    void draw(Canvas& canvas, const Rect2& rect, Color4 modulate) const;
};

[[nodiscard]] StyleBox flat_style(Color4 color, float corner_radius = 0.0F,
                                  Margins content = {});
[[nodiscard]] StyleBox empty_style(Margins content = {});

class Theme {
  public:
    void set_stylebox(ThemeKey key, StyleBox value);
    void set_color(ThemeKey key, Color4 value);
    void set_constant(ThemeKey key, float value);
    void set_font_size(ThemeKey key, float value);
    void set_type_base(ThemeKey inheritance);

    [[nodiscard]] const StyleBox* stylebox(ThemeKey key) const;
    [[nodiscard]] const Color4* color(ThemeKey key) const;
    [[nodiscard]] const float* constant(ThemeKey key) const;
    [[nodiscard]] const float* font_size(ThemeKey key) const;
    [[nodiscard]] std::string_view type_base(std::string_view type) const;

    [[nodiscard]] bool has_type(std::string_view type) const;
    void clear();

  private:
    struct TypeEntry {
        std::string base;
        StringMap<StyleBox> styleboxes;
        StringMap<Color4> colors;
        StringMap<float> constants;
        StringMap<float> font_sizes;
    };

    [[nodiscard]] const TypeEntry* find(std::string_view type) const;
    [[nodiscard]] TypeEntry& entry(std::string_view type);

    StringMap<TypeEntry> types_;
};

[[nodiscard]] std::shared_ptr<Theme> default_theme();

} // namespace voxel::ui
