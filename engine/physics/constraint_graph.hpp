#pragma once

#include <array>
#include <cstddef>
#include <cstdint>
#include <span>
#include <vector>

namespace voxel {

inline constexpr std::uint32_t graph_color_count = 24;
inline constexpr std::uint32_t overflow_color = graph_color_count - 1;
inline constexpr std::uint32_t dynamic_color_count = graph_color_count - 4;

/** Body indices of a contact as seen by the constraint graph. */
struct GraphBodies {
    std::uint32_t a{};
    std::uint32_t b{};
    bool b_is_static{};
};

/** Where a contact sits in the graph: its colour and position within that
 * colour. */
struct GraphSlot {
    std::uint32_t color{};
    std::uint32_t local{};
};

/** Graph colouring of contacts so that contacts of one colour share no dynamic
 * body and can be solved in parallel. */
class ConstraintGraph final {
  public:
    /**
     * @brief Grows the per-colour body bitsets to cover a body count.
     * @param body_count Number of body indices that may be used.
     */
    void reserve_bodies(std::size_t body_count);

    /**
     * @brief Places a contact in the first colour free of its bodies, or the
     * overflow colour.
     * @param contact Contact index.
     * @param bodies Bodies of the contact.
     * @return The colour and local index assigned.
     */
    [[nodiscard]] GraphSlot add(std::uint32_t contact,
                                const GraphBodies& bodies);
    /**
     * @brief Removes a contact, swapping the last contact of its colour into
     * the gap.
     * @param slot Slot returned by add.
     * @param bodies Bodies of the contact.
     * @return Index of the contact that moved into the slot, or null_link when
     * none moved.
     */
    [[nodiscard]] std::uint32_t remove(const GraphSlot& slot,
                                       const GraphBodies& bodies);

    /**
     * @brief Lists the contacts of a colour.
     * @param color Colour index.
     * @return Contact indices in local order.
     */
    [[nodiscard]] std::span<const std::uint32_t>
    contacts(std::uint32_t color) const noexcept {
        return colors_[color].contacts;
    }
    /**
     * @brief Counts the contacts in the graph.
     * @return Total contacts in all colours.
     */
    [[nodiscard]] std::size_t size() const noexcept {
        return size_;
    }
    /**
     * @brief Finds the highest colour in use below the overflow colour.
     * @return One past that colour, or zero when none is used.
     */
    [[nodiscard]] std::uint32_t used_colors() const noexcept;

  private:
    /** A colour: the bitset of bodies it occupies and its contacts. */
    struct Color {
        std::vector<std::uint64_t> bodies;
        std::vector<std::uint32_t> contacts;
    };

    /**
     * @brief Tests whether a body is unused in a colour.
     * @param color Colour to test.
     * @param body Body index.
     * @return True when the body is free.
     */
    [[nodiscard]] bool is_free(const Color& color,
                               std::uint32_t body) const noexcept;
    /**
     * @brief Marks a body as used in a colour.
     * @param color Colour to update.
     * @param body Body index.
     */
    static void take(Color& color, std::uint32_t body) noexcept;
    /**
     * @brief Marks a body as free in a colour.
     * @param color Colour to update.
     * @param body Body index.
     */
    static void release(Color& color, std::uint32_t body) noexcept;

    std::array<Color, graph_color_count> colors_;
    std::size_t words_{};
    std::size_t size_{};
};

} // namespace voxel
