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

struct Glyph {
    Rect2 uv{};
    Vec2 offset{};
    Vec2 size{};
    float advance{};
};

struct FontFace {
    float ascent{};
    float descent{};
    float line_height{};
};

class FontAtlas final {
  public:
    FontAtlas();

    FontAtlas(const FontAtlas&) = delete;
    FontAtlas& operator=(const FontAtlas&) = delete;

    [[nodiscard]] bool load(const std::filesystem::path& path);
    [[nodiscard]] bool load(std::vector<std::uint8_t> bytes);
    [[nodiscard]] bool loaded() const noexcept;

    [[nodiscard]] const Glyph* glyph(char32_t code, float size);
    [[nodiscard]] FontFace face(float size) const;
    [[nodiscard]] Vec2 measure(std::string_view text, float size);

    [[nodiscard]] const Image& image() const noexcept;
    [[nodiscard]] Rect2 white_pixel() const noexcept;
    [[nodiscard]] bool dirty() const noexcept;
    void clear_dirty() noexcept;

  private:
    struct Key {
        char32_t code{};
        std::uint32_t size{};

        [[nodiscard]] bool operator==(const Key&) const noexcept = default;
    };

    struct KeyHash {
        [[nodiscard]] std::size_t operator()(const Key& key) const noexcept {
            return (static_cast<std::size_t>(key.code) << 12U) ^ key.size;
        }
    };

    struct Extent {
        std::uint32_t width{};
        std::uint32_t height{};
    };

    struct Placement {
        std::uint32_t x{};
        std::uint32_t y{};
    };

    [[nodiscard]] bool reserve(Extent wanted, Placement& at);
    [[nodiscard]] float scale_for(float size) const;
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

[[nodiscard]] std::u32string decode_utf8(std::string_view text);
[[nodiscard]] std::filesystem::path find_system_font();

} // namespace voxel::ui
