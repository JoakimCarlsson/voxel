#pragma once

#include <cstdint>
#include <filesystem>
#include <string>
#include <string_view>
#include <unordered_map>
#include <vector>
#include <voxel/image.hpp>
#include <voxel/math.hpp>

namespace voxel::ui {

/** One rasterised glyph: atlas UV rectangle, pixel offset from the pen
 * baseline, pixel size and horizontal advance. */
struct Glyph {
    Rect2 uv{};
    Vec2 offset{};
    Vec2 size{};
    float advance{};
};

/** Vertical metrics of a font at one pixel size: ascent, positive descent and
 * line height. */
struct FontFace {
    float ascent{};
    float descent{};
    float line_height{};
};

/** A growing RGBA glyph atlas that rasterises glyphs on demand from a TrueType
 * font. */
class FontAtlas final {
  public:
    /** @brief Creates an empty atlas holding only the white pixel block used
     * for solid fills. */
    FontAtlas();

    FontAtlas(const FontAtlas&) = delete;
    FontAtlas& operator=(const FontAtlas&) = delete;

    /**
     * @brief Reads a font file and loads it.
     * @return False when the file cannot be read or parsed.
     */
    [[nodiscard]] bool load(const std::filesystem::path& path);
    /**
     * @brief Loads a font from memory, resetting cached glyphs.
     * @return False when @p bytes is empty or not a valid font.
     */
    [[nodiscard]] bool load(std::vector<std::uint8_t> bytes);
    /** @brief Reports whether a font has been loaded. */
    [[nodiscard]] bool loaded() const noexcept;

    /**
     * @brief Returns the glyph for @p code at @p size pixels, rasterising it
     * into the atlas on first use.
     * @return Null when no font is loaded, @p size is not positive or the atlas
     * is full.
     */
    [[nodiscard]] const Glyph* glyph(char32_t code, float size);
    /** @brief Returns the vertical metrics at @p size pixels, or an estimate
     * when no font is loaded. */
    [[nodiscard]] FontFace face(float size) const;
    /** @brief Measures the width of @p text, including kerning, and the line
     * height at @p size pixels. */
    [[nodiscard]] Vec2 measure(std::string_view text, float size);

    /** @brief Returns the atlas pixels. */
    [[nodiscard]] const Image& image() const noexcept;
    /** @brief Returns the UV rectangle of the opaque white block used for solid
     * fills. */
    [[nodiscard]] Rect2 white_pixel() const noexcept;
    /** @brief Reports whether the pixels changed since the last clear_dirty. */
    [[nodiscard]] bool dirty() const noexcept;
    /** @brief Marks the current pixels as uploaded. */
    void clear_dirty() noexcept;

  private:
    /** Cache key of a glyph: code point and size in quarter pixels. */
    struct Key {
        char32_t code{};
        std::uint32_t size{};

        [[nodiscard]] bool operator==(const Key&) const noexcept = default;
    };

    /** Hash functor for Key. */
    struct KeyHash {
        /** @brief Hashes a glyph cache key. */
        [[nodiscard]] std::size_t operator()(const Key& key) const noexcept {
            return (static_cast<std::size_t>(key.code) << 12U) ^ key.size;
        }
    };

    /** Width and height in atlas pixels. */
    struct Extent {
        std::uint32_t width{};
        std::uint32_t height{};
    };

    /** Top-left position in atlas pixels. */
    struct Placement {
        std::uint32_t x{};
        std::uint32_t y{};
    };

    /**
     * @brief Finds room for @p wanted in the shelf packer, growing the atlas
     * when needed.
     * @param at Receives the top-left of the reserved area.
     * @return False when the atlas is at its maximum size and full.
     */
    [[nodiscard]] bool reserve(Extent wanted, Placement& at);
    /** @brief Returns the stb scale that gives a pixel height of @p size, or
     * zero when no font is loaded. */
    [[nodiscard]] float scale_for(float size) const;
    /** @brief Writes 8-bit coverage @p pixels into the atlas at @p at as white
     * with alpha. */
    void blit(const std::uint8_t* pixels, Extent size, Placement at);

    std::vector<std::uint8_t> font_;
    Image image_;
    std::unordered_map<Key, Glyph, KeyHash> glyphs_;
    std::uint32_t pen_x_{};
    std::uint32_t pen_y_{};
    std::uint32_t row_height_{};
    bool dirty_{true};
    bool loaded_{};
    float ascent_{};
    float descent_{};
    float line_gap_{};
};

/** @brief Decodes UTF-8 to code points, skipping invalid lead bytes and
 * stopping at a truncated sequence. */
[[nodiscard]] std::u32string decode_utf8(std::string_view text);
/** @brief Returns the first common system font that exists, or an empty path.
 */
[[nodiscard]] std::filesystem::path find_system_font();

} // namespace voxel::ui
