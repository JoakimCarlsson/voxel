#include "ui/font/font_atlas.hpp"

#include "ui/font/stb_impl.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstring>
#include <fstream>

namespace voxel::ui {
namespace {

constexpr std::uint32_t initial_extent = 512;
constexpr std::uint32_t maximum_extent = 4096;
constexpr std::uint32_t padding = 1;
constexpr std::uint32_t white_extent = 4;

/**
 * @brief Returns the cached stb font info for @p font, initialising it when the
 * data changed.
 * @return Null when @p font is empty or invalid.
 */
[[nodiscard]] const stbtt_fontinfo*
info_of(const std::vector<std::uint8_t>& font) {
    static thread_local stbtt_fontinfo cached{};
    static thread_local const std::uint8_t* source = nullptr;
    if (font.empty()) {
        return nullptr;
    }
    if (source != font.data()) {
        if (stbtt_InitFont(&cached, font.data(),
                           stbtt_GetFontOffsetForIndex(font.data(), 0)) == 0) {
            source = nullptr;
            return nullptr;
        }
        source = font.data();
    }
    return &cached;
}

} // namespace

std::u32string decode_utf8(std::string_view text) {
    std::u32string out;
    out.reserve(text.size());
    std::size_t index = 0;
    while (index < text.size()) {
        const auto lead = static_cast<unsigned char>(text[index]);
        std::size_t extra = 0;
        char32_t code = lead;
        if ((lead & 0x80U) == 0) {
            extra = 0;
        } else if ((lead & 0xE0U) == 0xC0U) {
            extra = 1;
            code = lead & 0x1FU;
        } else if ((lead & 0xF0U) == 0xE0U) {
            extra = 2;
            code = lead & 0x0FU;
        } else if ((lead & 0xF8U) == 0xF0U) {
            extra = 3;
            code = lead & 0x07U;
        } else {
            ++index;
            continue;
        }
        if (index + extra >= text.size()) {
            break;
        }
        for (std::size_t step = 1; step <= extra; ++step) {
            code = (code << 6U) |
                   (static_cast<unsigned char>(text[index + step]) & 0x3FU);
        }
        out.push_back(code);
        index += extra + 1;
    }
    return out;
}

std::filesystem::path find_system_font() {
    static const std::array<const char*, 8> candidates{
        "/usr/share/fonts/noto/NotoSans-Regular.ttf",
        "/usr/share/fonts/TTF/DejaVuSans.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/liberation/LiberationSans-Regular.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
        "C:/Windows/Fonts/segoeui.ttf",
        "C:/Windows/Fonts/arial.ttf",
        "/System/Library/Fonts/SFNS.ttf"};
    std::error_code missing;
    for (const char* candidate : candidates) {
        const std::filesystem::path path{candidate};
        if (std::filesystem::exists(path, missing)) {
            return path;
        }
    }
    return {};
}

FontAtlas::FontAtlas() {
    image_.width = initial_extent;
    image_.height = initial_extent;
    image_.pixels.assign(image_.expected_bytes(), 0);
    Placement at{};
    static_cast<void>(reserve(Extent{white_extent, white_extent}, at));
    const std::uint32_t x = at.x;
    const std::uint32_t y = at.y;
    for (std::uint32_t row = 0; row < white_extent; ++row) {
        for (std::uint32_t column = 0; column < white_extent; ++column) {
            const std::size_t at =
                (static_cast<std::size_t>(y + row) * image_.width + x +
                 column) *
                4;
            image_.pixels[at] = 255;
            image_.pixels[at + 1] = 255;
            image_.pixels[at + 2] = 255;
            image_.pixels[at + 3] = 255;
        }
    }
}

bool FontAtlas::load(const std::filesystem::path& path) {
    std::ifstream stream{path, std::ios::binary};
    if (!stream) {
        return false;
    }
    std::vector<std::uint8_t> bytes{std::istreambuf_iterator<char>{stream},
                                    std::istreambuf_iterator<char>{}};
    return load(std::move(bytes));
}

bool FontAtlas::load(std::vector<std::uint8_t> bytes) {
    if (bytes.empty()) {
        return false;
    }
    font_ = std::move(bytes);
    const stbtt_fontinfo* info = info_of(font_);
    if (info == nullptr) {
        font_.clear();
        loaded_ = false;
        return false;
    }
    int ascent = 0;
    int descent = 0;
    int line_gap = 0;
    stbtt_GetFontVMetrics(info, &ascent, &descent, &line_gap);
    ascent_ = static_cast<float>(ascent);
    descent_ = static_cast<float>(descent);
    line_gap_ = static_cast<float>(line_gap);
    glyphs_.clear();
    loaded_ = true;
    return true;
}

bool FontAtlas::loaded() const noexcept {
    return loaded_;
}

float FontAtlas::scale_for(float size) const {
    const stbtt_fontinfo* info = info_of(font_);
    if (info == nullptr) {
        return 0.0F;
    }
    return stbtt_ScaleForPixelHeight(info, size);
}

FontFace FontAtlas::face(float size) const {
    if (!loaded_) {
        return FontFace{size * 0.8F, size * 0.2F, size * 1.25F};
    }
    const float scale = scale_for(size);
    return FontFace{ascent_ * scale, -descent_ * scale,
                    (ascent_ - descent_ + line_gap_) * scale};
}

bool FontAtlas::reserve(Extent wanted, Placement& at) {
    const std::uint32_t width = wanted.width;
    const std::uint32_t height = wanted.height;
    std::uint32_t& x = at.x;
    std::uint32_t& y = at.y;
    while (true) {
        if (pen_x_ + width + padding <= image_.width) {
            x = pen_x_;
            y = pen_y_;
            pen_x_ += width + padding;
            row_height_ = std::max(row_height_, height + padding);
            return true;
        }
        if (pen_y_ + row_height_ + height + padding <= image_.height) {
            pen_x_ = 0;
            pen_y_ += row_height_;
            row_height_ = 0;
            continue;
        }
        if (image_.width >= maximum_extent) {
            return false;
        }
        const std::uint32_t extent = image_.width * 2;
        Image grown;
        grown.width = extent;
        grown.height = extent;
        grown.pixels.assign(grown.expected_bytes(), 0);
        for (std::uint32_t row = 0; row < image_.height; ++row) {
            std::memcpy(grown.pixels.data() +
                            static_cast<std::size_t>(row) * extent * 4,
                        image_.pixels.data() +
                            static_cast<std::size_t>(row) * image_.width * 4,
                        static_cast<std::size_t>(image_.width) * 4);
        }
        const float ratio =
            static_cast<float>(image_.width) / static_cast<float>(extent);
        for (auto& entry : glyphs_) {
            entry.second.uv.position = entry.second.uv.position * ratio;
            entry.second.uv.size = entry.second.uv.size * ratio;
        }
        image_ = std::move(grown);
        dirty_ = true;
    }
}

void FontAtlas::blit(const std::uint8_t* pixels, Extent size, Placement at) {
    const std::uint32_t width = size.width;
    const std::uint32_t height = size.height;
    const std::uint32_t x = at.x;
    const std::uint32_t y = at.y;
    for (std::uint32_t row = 0; row < height; ++row) {
        for (std::uint32_t column = 0; column < width; ++column) {
            const std::size_t at =
                (static_cast<std::size_t>(y + row) * image_.width + x +
                 column) *
                4;
            const std::uint8_t coverage =
                pixels[static_cast<std::size_t>(row) * width + column];
            image_.pixels[at] = 255;
            image_.pixels[at + 1] = 255;
            image_.pixels[at + 2] = 255;
            image_.pixels[at + 3] = coverage;
        }
    }
    dirty_ = true;
}

const Glyph* FontAtlas::glyph(char32_t code, float size) {
    if (!loaded_ || size <= 0.0F) {
        return nullptr;
    }
    const Key key{code, static_cast<std::uint32_t>(std::lround(size * 4.0F))};
    if (const auto found = glyphs_.find(key); found != glyphs_.end()) {
        return &found->second;
    }
    const stbtt_fontinfo* info = info_of(font_);
    if (info == nullptr) {
        return nullptr;
    }
    const float scale = scale_for(size);
    int advance = 0;
    int bearing = 0;
    stbtt_GetCodepointHMetrics(info, static_cast<int>(code), &advance,
                               &bearing);

    int width = 0;
    int height = 0;
    int offset_x = 0;
    int offset_y = 0;
    unsigned char* pixels =
        stbtt_GetCodepointBitmap(info, scale, scale, static_cast<int>(code),
                                 &width, &height, &offset_x, &offset_y);

    Glyph made;
    made.advance = static_cast<float>(advance) * scale;
    made.offset =
        Vec2{static_cast<float>(offset_x), static_cast<float>(offset_y)};
    made.size = Vec2{static_cast<float>(width), static_cast<float>(height)};

    if (pixels != nullptr && width > 0 && height > 0) {
        const Extent size{static_cast<std::uint32_t>(width),
                          static_cast<std::uint32_t>(height)};
        Placement at{};
        if (!reserve(size, at)) {
            stbtt_FreeBitmap(pixels, nullptr);
            return nullptr;
        }
        blit(pixels, size, at);
        const std::uint32_t x = at.x;
        const std::uint32_t y = at.y;
        const auto extent = static_cast<float>(image_.width);
        made.uv = Rect2{
            {static_cast<float>(x) / extent, static_cast<float>(y) / extent},
            {static_cast<float>(width) / extent,
             static_cast<float>(height) / extent}};
    }
    if (pixels != nullptr) {
        stbtt_FreeBitmap(pixels, nullptr);
    }
    return &glyphs_.emplace(key, made).first->second;
}

Vec2 FontAtlas::measure(std::string_view text, float size) {
    const FontFace metrics = face(size);
    if (!loaded_) {
        return {static_cast<float>(text.size()) * size * 0.5F,
                metrics.line_height};
    }
    const std::u32string codes = decode_utf8(text);
    const stbtt_fontinfo* info = info_of(font_);
    const float scale = scale_for(size);
    float width = 0.0F;
    for (std::size_t index = 0; index < codes.size(); ++index) {
        const Glyph* entry = glyph(codes[index], size);
        if (entry == nullptr) {
            continue;
        }
        width += entry->advance;
        if (info != nullptr && index + 1 < codes.size()) {
            width += static_cast<float>(stbtt_GetCodepointKernAdvance(
                         info, static_cast<int>(codes[index]),
                         static_cast<int>(codes[index + 1]))) *
                     scale;
        }
    }
    return {width, metrics.line_height};
}

const Image& FontAtlas::image() const noexcept {
    return image_;
}

Rect2 FontAtlas::white_pixel() const noexcept {
    const auto extent = static_cast<float>(image_.width);
    return Rect2{{1.0F / extent, 1.0F / extent},
                 {1.0F / extent, 1.0F / extent}};
}

bool FontAtlas::dirty() const noexcept {
    return dirty_;
}

void FontAtlas::clear_dirty() noexcept {
    dirty_ = false;
}

} // namespace voxel::ui
